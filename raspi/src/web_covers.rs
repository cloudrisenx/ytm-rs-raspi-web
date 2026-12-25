//! Where the picture of each song, album, playlist and artist is, as YouTube Music said it. Kept
//! in web_covers.json: a page left open over a restart asks for its covers without its lists.

use std::collections::HashMap;
use std::path::Path;
use std::time::{Duration, Instant};

use super::web_api::{read, write};

/// The most kept, about 1 MB of memory: the oldest go first.
const MOST: usize = 4000;
/// Written this often at most (SD card), and as the player ends.
const EVERY: Duration = Duration::from_secs(300);

/// A place in the order they were heard of, and the address.
type Known = (u64, String);

pub struct Covers {
    urls: HashMap<String, Known>,
    turn: u64,
    changed: bool,
    saved_at: Instant,
    /// Those asked for and not known since the log last said so.
    missed: usize,
    told_at: Option<Instant>,
}

impl Covers {
    pub fn load(dir: &Path) -> Self {
        let urls: HashMap<String, Known> = read(&dir.join("web_covers.json")).unwrap_or_default();
        let turn = urls.values().map(|(turn, _)| *turn).max().unwrap_or(0);
        Self { urls, turn, changed: false, saved_at: Instant::now(), missed: 0, told_at: None }
    }

    pub fn note(&mut self, id: &str, url: &str) {
        self.turn += 1;
        if let Some((turn, old)) = self.urls.get_mut(id) {
            *turn = self.turn;
            if old != url {
                url.clone_into(old);
                self.changed = true;
            }
            return;
        }
        self.urls.insert(id.to_owned(), (self.turn, url.to_owned()));
        self.changed = true;
        if self.urls.len() > MOST + MOST / 10 {
            let mut turns: Vec<u64> = self.urls.values().map(|(turn, _)| *turn).collect();
            turns.sort_unstable();
            let oldest = turns[turns.len() - MOST];
            self.urls.retain(|_, (turn, _)| *turn >= oldest);
        }
    }

    /// For one that may have a better picture of its own already.
    pub fn note_first(&mut self, id: &str, url: &str) {
        if !self.urls.contains_key(id) {
            self.note(id, url);
        }
    }

    pub fn get(&self, id: &str) -> Option<&str> {
        self.urls.get(id).map(|(_, url)| url.as_str())
    }

    pub fn forget(&mut self, id: &str) {
        self.changed |= self.urls.remove(id).is_some();
    }

    /// Once a minute at most: a page asks for dozens at once.
    pub fn miss(&mut self, id: &str) {
        self.missed += 1;
        if self.told_at.is_none_or(|t| t.elapsed() >= Duration::from_secs(60)) {
            log::info!("cover: no address known for {} asked for, the last {:?}", self.missed, id.chars().take(60).collect::<String>());
            (self.missed, self.told_at) = (0, Some(Instant::now()));
        }
    }

    pub fn save(&mut self, dir: &Path, now: bool) {
        if self.changed && (now || self.saved_at.elapsed() >= EVERY) {
            (self.changed, self.saved_at) = (false, Instant::now());
            // The account's own photo is asked for anew at each sign-in.
            let kept: HashMap<&String, &Known> = self.urls.iter().filter(|(id, _)| *id != "account").collect();
            write(&dir.join("web_covers.json"), &kept);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn covers_last_over_a_restart_and_stay_few() {
        let dir = std::env::temp_dir().join(format!("aeri-covers-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut covers = Covers::load(&dir);
        covers.note("album", "https://a/1");
        covers.note("account", "https://a/me");
        covers.note_first("album", "https://a/song");
        covers.save(&dir, false);
        assert!(Covers::load(&dir).get("album").is_none(), "not for each cover");
        covers.save(&dir, true);
        let mut covers = Covers::load(&dir);
        assert_eq!((covers.get("album"), covers.get("account")), (Some("https://a/1"), None));
        for i in 0..MOST * 2 {
            covers.note(&i.to_string(), "https://a/2");
            // Still shown: it isn't among the oldest.
            covers.note("album", "https://a/1");
        }
        assert!(covers.urls.len() <= MOST + MOST / 10);
        assert!(covers.get("album").is_some() && covers.get("0").is_none() && covers.get(&(MOST * 2 - 1).to_string()).is_some());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
