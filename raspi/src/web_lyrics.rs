//! Lyrics for the dashboard: which source, its timing, romanization and translation
//! (the app's own choices, ui/lyric_prefs.rs).

use std::collections::HashMap;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tiny_http::Request;

use super::web_api::{read, write};
use super::{Player, Waiting, reply};
use crate::backend::Req;
use crate::lyrics::{self, Line, Lyrics, LyricsSet, Provider, Sync, SyncKind};
use crate::translate::Extras;

/// The furthest a song's lyrics are shifted, in seconds.
const MAX_SHIFT: f64 = 60.0;

#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    roman: bool,
    trans: bool,
    target: String,
    /// videoId → the source picked for it.
    pins: HashMap<String, Provider>,
    /// "videoId|source" → seconds; positive shows the lyrics later.
    offsets: HashMap<String, f64>,
    /// The sources in the listener's order, and whether each is on. Empty: the usual one.
    order: Vec<(Provider, bool)>,
    /// Seconds added to every song's lyrics.
    offset: f64,
    /// Text size, as a multiple of the page's own.
    scale: f64,
}

impl Default for Prefs {
    fn default() -> Self {
        Self { roman: false, trans: false, target: "en".into(), pins: HashMap::new(), offsets: HashMap::new(), order: Vec::new(), offset: 0.0, scale: 1.0 }
    }
}

#[derive(Default)]
pub struct State {
    prefs: Prefs,
    /// The last song's lyrics, so a change of source asks YouTube nothing.
    current: Option<(String, LyricsSet)>,
    /// Video ID, source and language the extras were made for.
    extras: Option<((String, String, String), Extras)>,
    asked: Option<(String, String, String, bool)>,
    generation: u64,
    /// Grows whenever what the page shows of the lyrics changed.
    pub rev: u64,
}

impl State {
    pub fn load(dir: &Path) -> Self {
        let state = Self { prefs: read(&dir.join("web_lyrics.json")).unwrap_or_default(), ..Default::default() };
        state.netease();
        state
    }

    /// The saved order, then the sources it doesn't list. NetEase starts off, as in the app.
    fn order(&self) -> Vec<(Provider, bool)> {
        let mut order = self.prefs.order.clone();
        for p in Provider::ALL {
            if !order.iter().any(|(q, _)| *q == p) {
                order.push((p, !p.is_netease()));
            }
        }
        order
    }

    fn netease(&self) {
        lyrics::set_netease_enabled(self.order().iter().any(|(p, on)| *on && p.is_netease()));
    }

    fn chosen<'a>(&self, id: &str, set: &'a LyricsSet) -> Option<&'a Lyrics> {
        lyrics::choose(&self.order(), &self.prefs.pins, id, set).and_then(|p| set.get(p))
    }
}

fn prefs_offset(prefs: &mut Prefs, seconds: f64) {
    // To a tenth, so it comes back to zero exactly.
    prefs.offset = (seconds.clamp(-MAX_SHIFT, MAX_SHIFT) * 10.0).round() / 10.0;
}

/// The lines the page shows: the pauses nobody sings over are left out.
fn sung(l: &Lyrics) -> impl Iterator<Item = &Line> {
    l.lines.iter().filter(|line| !line.instrumental)
}

/// A translation that came with the lyrics, in `target`.
fn shipped<'a>(line: &'a Line, target: &str) -> Option<&'a str> {
    let base = |code: &str| code.split(['-', '_']).next().unwrap_or_default().to_ascii_lowercase();
    line.translations.iter().find(|(language, _)| base(language) == base(target)).map(|(_, text)| text.as_str())
}

/// As sync_label in src/ui/nowplaying.rs: several sources share a name.
fn synced(source: Provider) -> &'static str {
    match source.sync() {
        SyncKind::Syllable => crate::tr!("player-sync-syllable"),
        SyncKind::Word => crate::tr!("player-sync-word"),
        SyncKind::Line => crate::tr!("player-sync-line"),
        SyncKind::Unsynced => crate::tr!("player-sync-none"),
    }
}

impl Player {
    pub(super) fn lyrics_scale(&self) -> f64 {
        self.lyrics.prefs.scale.clamp(0.6, 1.8)
    }

    /// The source order, global offset and text size, for Settings.
    pub(super) fn lyrics_prefs(&self) -> Value {
        let order: Vec<Value> = self.lyrics.order().into_iter().map(|(p, on)| json!({ "key": p.key(), "name": p.name(), "on": on, "sync": synced(p) })).collect();
        json!({ "order": order, "offset": self.lyrics.prefs.offset, "scale": self.lyrics_scale() })
    }

    /// `order` (`[{key, on}]`), `offset` (seconds) or `scale`.
    pub(super) fn lyrics_prefs_post(&mut self, body: &Value) {
        let prefs = &mut self.lyrics.prefs;
        if let Some(order) = body["order"].as_array() {
            prefs.order = order.iter().filter_map(|row| Some((Provider::from_key(row["key"].as_str()?)?, row["on"] == true))).collect();
            // A source switched on may not have been asked yet.
            self.lyrics.current = None;
        }
        if let Some(offset) = body["offset"].as_f64() {
            prefs_offset(&mut self.lyrics.prefs, offset);
        }
        if let Some(scale) = body["scale"].as_f64() {
            self.lyrics.prefs.scale = scale.clamp(0.6, 1.8);
        }
        self.lyrics_changed();
    }

    pub(super) fn lyrics_export(&self) -> Value {
        json!(self.lyrics.prefs)
    }

    pub(super) fn lyrics_import(&mut self, saved: &Value) {
        let Ok(mut prefs) = Prefs::deserialize(saved) else { return };
        let offset = prefs.offset;
        prefs_offset(&mut prefs, offset);
        self.lyrics.prefs = prefs;
        self.lyrics.current = None;
        self.lyrics_changed();
    }

    fn lyrics_changed(&mut self) {
        self.lyrics.netease();
        self.lyrics.asked = None;
        self.lyrics.rev += 1;
        write(&self.dir.join("web_lyrics.json"), &self.lyrics.prefs);
        self.ask_extras();
    }

    pub(super) fn lyrics_body(&self, id: &str) -> Value {
        let lyr = &self.lyrics;
        let set = lyr.current.as_ref().filter(|(of, _)| of == id).map(|(_, set)| set);
        let chosen = set.and_then(|set| lyr.chosen(id, set));
        let key = chosen.map_or("", |l| l.provider.key());
        let synced = chosen.is_some_and(|l| l.sync != Sync::None);
        let prefs = &lyr.prefs;
        let extras = lyr.extras.as_ref().filter(|((v, s, t), _)| v == id && s == key && *t == prefs.target).map(|(_, e)| e);
        // The speakers run the output buffer behind the position the page goes by.
        let delay = prefs.offset + self.audio.status.lyric_latency().as_secs_f64();
        let lines: Vec<Value> = chosen
            .into_iter()
            .flat_map(sung)
            .enumerate()
            .map(|(i, line)| {
                let made = |of: &[Option<String>]| of.get(i).cloned().flatten();
                let roman = prefs.roman.then(|| line.romanization.clone().or_else(|| extras.and_then(|e| made(&e.roman)))).flatten();
                let trans = prefs.trans.then(|| shipped(line, &prefs.target).map(str::to_owned).or_else(|| extras.and_then(|e| made(&e.trans)))).flatten();
                let at = |ms: i32| f64::from(ms) / 1000.0 + delay;
                // Word-by-word sources: when each word starts and ends. Background vocals aren't in `text`.
                let words: Vec<Value> = line.parts.iter().filter(|p| synced && !p.bg).map(|p| json!([at(p.start), at(p.start + p.dur), p.text])).collect();
                json!({ "time": synced.then(|| at(line.start)), "text": line.text, "words": words, "roman": roman, "trans": trans })
            })
            .collect();
        let order = lyr.order();
        let sources: Vec<Value> = set
            .into_iter()
            .flat_map(|set| lyrics::available(&order, set).into_iter().filter_map(|p| set.get(p)))
            .map(|l| {
                let timing = match l.sync {
                    Sync::Word => "word by word",
                    Sync::Line => "line by line",
                    Sync::None => "not timed",
                };
                json!({ "key": l.provider.key(), "name": format!("{} ({timing})", l.provider.name()) })
            })
            .collect();
        json!({
            "id": id,
            "synced": synced,
            "lines": lines,
            "source": key,
            "sources": sources,
            "offset": prefs.offsets.get(&format!("{id}|{key}")).copied().unwrap_or(0.0),
            "roman": prefs.roman,
            "trans": prefs.trans,
            "target": prefs.target,
            "languages": crate::locale::LANGUAGES.iter().map(|(code, name, _)| json!([code, name])).collect::<Vec<_>>(),
        })
    }

    pub(super) fn lyrics_get(&mut self, request: Request) {
        let Some(track) = self.queue.current().cloned() else {
            return reply(request, 404, &json!({ "error": "Nothing is playing." }));
        };
        if !self.settings.lyrics {
            return reply(request, 200, &json!({ "id": track.id, "synced": false, "lines": [] }));
        }
        // An incomplete set (a source didn't answer) is asked for again.
        if self.lyrics.current.as_ref().is_some_and(|(id, set)| *id == track.id && !set.incomplete) {
            self.ask_extras();
            return reply(request, 200, &self.lyrics_body(&track.id));
        }
        self.wait(Waiting::Lyrics(track.id.clone()), request, Req::Lyrics { track, edit: 0 });
    }

    pub(super) fn lyrics_arrived(&mut self, id: String, set: LyricsSet) {
        self.lyrics.current = Some((id.clone(), set));
        self.ask_extras();
        let body = self.lyrics_body(&id);
        self.answer(&Waiting::Lyrics(id), 200, &body);
    }

    /// Asks for the romanization and translation the shown lines don't come with.
    fn ask_extras(&mut self) {
        let lyr = &self.lyrics;
        let (roman, translate) = (lyr.prefs.roman, lyr.prefs.trans);
        if !(roman || translate) {
            return;
        }
        let Some((id, set)) = &lyr.current else { return };
        let Some(l) = lyr.chosen(id, set) else { return };
        let target = lyr.prefs.target.clone();
        let needed = sung(l).any(|x| {
            !x.text.trim().is_empty()
                && ((roman && x.romanization.is_none() && crate::translate::non_latin(&x.text)) || (translate && shipped(x, &target).is_none()))
        });
        let asked = (id.clone(), l.provider.key().to_owned(), target.clone(), translate);
        if !needed || lyr.asked.as_ref() == Some(&asked) {
            return;
        }
        let req = Req::LyricsExtras {
            video_id: asked.0.clone(),
            source: asked.1.clone(),
            lines: sung(l).map(|x| x.text.clone()).collect(),
            lang: l.language.clone(),
            target,
            fallback_target: None,
            roman,
            translate,
            detect: true,
            generation: lyr.generation + 1,
        };
        self.lyrics.generation += 1;
        self.lyrics.asked = Some(asked);
        self.backend.request(req);
    }

    pub(super) fn extras_arrived(&mut self, id: String, source: String, target: String, extras: Extras, generation: u64) {
        if generation == self.lyrics.generation {
            self.lyrics.extras = Some(((id, source, target), extras));
            self.lyrics.rev += 1;
        }
    }

    /// The page's choice: `source`, `shift` (seconds, added), `reset`, `roman`, `trans` or `target`.
    pub(super) fn lyrics_post(&mut self, body: &Value) -> Result<(), &'static str> {
        let id = self.queue.current().map(|t| t.id.clone()).ok_or("Nothing is playing.")?;
        let key = self.lyrics.current.as_ref().filter(|(of, _)| *of == id).and_then(|(_, set)| self.lyrics.chosen(&id, set)).map(|l| l.provider.key());
        let lyr = &mut self.lyrics;
        if let Some(provider) = body["source"].as_str().and_then(Provider::from_key) {
            lyr.prefs.pins.insert(id.clone(), provider);
        }
        if let Some(key) = key {
            let at = format!("{id}|{key}");
            if let Some(by) = body["shift"].as_f64().filter(|by| by.is_finite()) {
                let now = lyr.prefs.offsets.get(&at).copied().unwrap_or(0.0);
                // To a tenth, so it comes back to zero exactly.
                lyr.prefs.offsets.insert(at.clone(), ((now + by).clamp(-MAX_SHIFT, MAX_SHIFT) * 10.0).round() / 10.0);
            }
            if body["reset"] == true || lyr.prefs.offsets.get(&at) == Some(&0.0) {
                lyr.prefs.offsets.remove(&at);
            }
        }
        if let Some(on) = body["roman"].as_bool() {
            lyr.prefs.roman = on;
        }
        if let Some(on) = body["trans"].as_bool() {
            lyr.prefs.trans = on;
        }
        if let Some(code) = body["target"].as_str().filter(|code| crate::locale::LANGUAGES.iter().any(|(c, ..)| c == code)) {
            lyr.prefs.target = code.to_owned();
        }
        // Asked afresh: a translation that failed is tried again.
        lyr.asked = None;
        lyr.rev += 1;
        write(&self.dir.join("web_lyrics.json"), &lyr.prefs);
        self.ask_extras();
        Ok(())
    }
}
