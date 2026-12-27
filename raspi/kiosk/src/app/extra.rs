//! What the web page asks for one at a time (raspi/src/web_extra.rs): radio mixes, a song's likes,
//! upload date and waveform, Not interested, and Shuffle on Listen again.

use super::*;

/// Bars of a song not measured yet are asked for again this often, this many times.
const TRIES: u32 = 10;

/// The day `days` after January 1, 1970, as "March 5, 2024".
fn date(days: i64) -> String {
    const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    // Howard Hinnant's civil_from_days: years that start in March put the leap day last.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let of_era = z.rem_euclid(146_097);
    let year_of_era = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_from_march = (5 * of_year + 2) / 153;
    let day = of_year - (153 * month_from_march + 2) / 5 + 1;
    let month = if month_from_march < 10 { month_from_march + 3 } else { month_from_march - 9 };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!("{} {day}, {year}", MONTHS[month as usize - 1])
}

/// Each in another place, by `seed`: nothing here needs better chance than that.
fn shuffled(mut ids: Vec<String>, mut seed: u64) -> Vec<String> {
    for i in (1..ids.len()).rev() {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        ids.swap(i, (seed % (i as u64 + 1)) as usize);
    }
    ids
}

impl App {
    /// The radio's other mixes, as a menu.
    pub fn mixes(&mut self, x: f32, y: f32) {
        let lines: Vec<_> = self.chips.as_array().into_iter().flatten().map(|c| {
            let mix = c["mix"].as_str().unwrap_or_default().to_owned();
            let on = c["selected"] == true;
            let act = if on { Act::Nothing } else { Act::Post(Post { path: "radio/chip".into(), body: json!({ "mix": mix }), ..Default::default() }) };
            (on, "", c["title"].as_str().unwrap_or_default().to_owned(), act)
        }).collect();
        if !lines.is_empty() {
            self.open_menu("Radio", "", lines, x, y);
        }
    }

    /// The playing song has changed: its likes, and its bars.
    pub(super) fn new_song(&mut self) {
        self.ui.set_likes(SharedString::new());
        self.ui.set_wave(ModelRc::default());
        let id = self.current.id.to_string();
        if id.is_empty() {
            return;
        }
        if !id.starts_with("local-") {
            let path = format!("likes?id={}", enc(&id));
            self.away(move |api| api.ask(&path, None), move |a, answer| {
                let likes = answer.ok().and_then(|d| d["likes"].as_f64());
                if let Some(likes) = likes.filter(|_| a.current.id == id.as_str()) {
                    a.ui.set_likes(pages::compact(likes).into());
                }
            });
        }
        self.wave_later();
    }

    /// Not before the song has had time to arrive.
    pub(super) fn wave_later(&mut self) {
        let id = self.current.id.to_string();
        if !self.live.wave || id.is_empty() {
            self.waves.stop();
            return self.ui.set_wave(ModelRc::default());
        }
        let mut tries = 0;
        self.waves.start(TimerMode::Repeated, Duration::from_secs(5), move || {
            tries += 1;
            let (id, last) = (id.clone(), tries >= TRIES);
            with(move |a| {
                if last {
                    a.waves.stop();
                }
                a.away(|api| api.ask("wave", None), move |a, answer| {
                    let Ok(data) = answer else { return };
                    let bars: Vec<f32> = data["bars"].as_array().into_iter().flatten().filter_map(|b| b.as_f64().map(|b| b as f32)).collect();
                    if !bars.is_empty() && a.current.id == id.as_str() && a.live.wave {
                        a.waves.stop();
                        a.ui.set_wave(ModelRc::from(Rc::new(VecModel::from(bars))));
                    }
                });
            });
        });
    }

    /// Under a song's credits: the day it was uploaded, when YouTube says.
    pub(super) fn upload_date(&mut self, id: &str) {
        let load = self.load.load(Ordering::Relaxed);
        let path = format!("uploaded?id={}", enc(id));
        self.away(move |api| api.ask(&path, None), move |a, answer| {
            let Some(day) = answer.ok().and_then(|d| d["day"].as_i64()) else { return };
            if a.load.load(Ordering::Relaxed) != load {
                return;
            }
            a.page.blocks.push(Block::Label("Uploaded".into()));
            a.page.blocks.push(Block::Note(date(day)));
            a.layout();
        });
    }

    pub(super) fn not_interested(&mut self, id: String, kind: String) {
        self.say("Saving…");
        let body = json!({ "id": id, "kind": kind });
        self.away(move |api| api.ask("not_interested", Some(&body)), move |a, answer| match answer {
            Ok(_) => {
                a.say("You won’t be recommended this again.");
                a.kept.remove("home");
                if a.place().kind == "home" {
                    for block in &mut a.page.blocks {
                        if let Block::Shelf { cells, .. } = block {
                            cells.retain(|c| !(c.unwanted && c.id == id.as_str()));
                        }
                    }
                    a.layout();
                }
            }
            Err(why) => a.say(&why.text()),
        });
    }

    /// Listen again, in another order.
    pub(super) fn shuffle_again(&mut self) {
        let songs = self.page.blocks.iter().filter_map(|b| if let Block::Wrap(cells) = b { Some(cells) } else { None }).flatten();
        let ids: Vec<String> = songs.filter(|c| c.kind == "song").map(|c| c.id.to_string()).collect();
        if ids.is_empty() {
            return self.say("No songs to shuffle here.");
        }
        let seed = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64 | 1);
        self.post("play_list", json!({ "ids": shuffled(ids, seed), "index": 0 }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_day_is_written_as_a_date() {
        assert_eq!(date(0), "January 1, 1970");
        assert_eq!(date(11_016), "February 29, 2000");
        assert_eq!(date(19_787), "March 5, 2024");
    }

    #[test]
    fn shuffling_keeps_every_song() {
        let ids: Vec<String> = (0..20).map(|n| n.to_string()).collect();
        let mut mixed = shuffled(ids.clone(), 12_345);
        assert_ne!(mixed, ids);
        mixed.sort_by_key(|i| i.parse::<u32>().unwrap());
        assert_eq!(mixed, ids);
    }
}
