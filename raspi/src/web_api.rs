//! The web page's shapes (songs, items, lyrics) and what's kept between runs:
//! web_settings.json and web_state.json in the data directory.

use std::collections::HashMap;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::model::{Card, Target, Track};

fn artists(track: &Track) -> String {
    track.artists.iter().map(|a| a.name.as_str()).collect::<Vec<_>>().join(", ")
}

pub fn song(track: &Track) -> Value {
    json!({
        "id": track.id,
        "title": track.title,
        "artists": artists(track),
        "duration": track.duration,
        "artist_id": track.artists.iter().find_map(|a| a.id.as_deref()),
        "album_id": track.album.as_ref().and_then(|a| a.id.as_deref()),
        "album": track.album.as_ref().map(|a| a.name.as_str()),
        "plays": track.plays,
        "explicit": track.explicit,
    })
}

pub fn song_item(track: &Track) -> Value {
    let mut item = song(track);
    item["kind"] = json!("song");
    item["subtitle"] = json!(artists(track));
    item
}

pub fn card_item(card: &Card) -> Value {
    let (kind, id) = match &card.target {
        Target::Song(track) => ("song", &track.id),
        Target::Album(id) => ("album", id),
        Target::Playlist(id) => ("playlist", id),
        Target::Artist(id) => ("artist", id),
    };
    json!({ "kind": kind, "id": id, "title": card.title, "subtitle": card.subtitle })
}

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub autoplay: bool,
    pub lyrics: bool,
    pub sponsorblock: bool,
    pub normalize: bool,
    pub equalizer: bool,
    /// The equalizer's ten bands, in dB.
    pub eq: crate::audio::eq::Gains,
    pub no_clip: bool,
    pub mono: bool,
    /// -100 (left) to 100 (right).
    pub balance: i8,
    /// 0 (off) to 3, strongest.
    pub crossfeed: u8,
    pub speed: f32,
    pub keep_pitch: bool,
    /// Semitones.
    pub pitch: i32,
    /// 0 (off) to 100.
    pub reverb: u8,
    pub room: u8,
    pub skip_silence: bool,
    pub pause_fade: bool,
}

impl Default for Settings {
    fn default() -> Self {
        // A light bass lift: half the app's "Bass boost".
        let eq = [3.0, 2.5, 2.0, 1.0, 0.25, 0.0, 0.0, 0.0, 0.0, 0.0];
        Self { autoplay: true, lyrics: true, sponsorblock: false, normalize: false, equalizer: false, eq, no_clip: true, mono: false, balance: 0, crossfeed: 0, speed: 1.0, keep_pitch: true, pitch: 0, reverb: 0, room: 0, skip_silence: false, pause_fade: true }
    }
}

impl Settings {
    pub fn load(dir: &Path) -> Self {
        read(&dir.join("web_settings.json")).unwrap_or_default()
    }

    pub fn save(&self, dir: &Path) {
        write(&dir.join("web_settings.json"), self);
    }

    /// With the values `changes` gives known keys; one of the wrong type or out of its
    /// type's range is ignored.
    pub fn merged(self, changes: &Value) -> Self {
        let mut merged = self;
        for (key, value) in changes.as_object().into_iter().flatten() {
            let mut all = json!(merged);
            if all.get(key).is_some() {
                all[key.as_str()] = value.clone();
                merged = serde_json::from_value(all).unwrap_or(merged);
            }
        }
        merged
    }
}

#[derive(Deserialize)]
pub struct Saved {
    pub queue: Vec<Track>,
    pub at: usize,
    pub volume: f32,
}

pub fn load_state(dir: &Path) -> Option<Saved> {
    read(&dir.join("web_state.json"))
}

pub fn save_state(dir: &Path, queue: &[Track], at: usize, volume: f32) {
    write(&dir.join("web_state.json"), &json!({ "queue": queue, "at": at, "volume": volume }));
}

pub(super) fn read<T: serde::de::DeserializeOwned>(path: &Path) -> Option<T> {
    serde_json::from_slice(&std::fs::read(path).ok()?).map_err(|e| log::warn!("{}: {e}", path.display())).ok()
}

/// Beside it first, then renamed over: a power cut leaves the old file, not half of one.
pub(super) fn write(path: &Path, value: &impl Serialize) {
    let tmp = path.with_extension("tmp");
    let result = serde_json::to_vec(value).map_err(std::io::Error::from).and_then(|bytes| std::fs::write(&tmp, bytes)).and_then(|()| std::fs::rename(&tmp, path));
    if let Err(e) = result {
        log::warn!("{}: {e}", path.display());
    }
}
