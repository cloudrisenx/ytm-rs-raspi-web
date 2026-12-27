//! The web page's shapes (songs, items, lyrics) and what's kept between runs:
//! web_settings.json and web_state.json in the data directory.

use std::collections::HashSet;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::model::{Card, Target, Track};

fn artists(track: &Track) -> String {
    track.artists.iter().map(|a| a.name.as_str()).collect::<Vec<_>>().join(", ")
}

pub fn song(track: &Track) -> Value {
    let mut row = json!({
        "id": track.id,
        "title": track.title,
        "artists": artists(track),
        "duration": track.duration,
        "artist_id": track.artists.iter().find_map(|a| a.id.as_deref()),
        "album_id": track.album.as_ref().and_then(|a| a.id.as_deref()),
        "album": track.album.as_ref().map(|a| a.name.as_str()),
        "plays": track.plays,
        "explicit": track.explicit,
    });
    // Only a song that can be saved, signed in.
    if let Some(saved) = crate::ytm::in_library(&track.id) {
        row["saved"] = json!(saved);
    }
    if crate::ytm::upload_entity(&track.id).is_some() {
        row["upload"] = json!(true);
    }
    // For Hide artist, when it isn't by one artist alone.
    let ids: Vec<&str> = track.artists.iter().filter_map(|a| a.id.as_deref()).collect();
    if ids.len() > 1 {
        row["artist_ids"] = json!(ids);
    }
    row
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
    // A song has its artists and album too, for its menu.
    let mut item = if let Target::Song(track) = &card.target { song(track) } else { json!({}) };
    (item["kind"], item["id"], item["title"], item["subtitle"]) = (json!(kind), json!(id), json!(card.title), json!(card.subtitle));
    item
}

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub autoplay: bool,
    pub lyrics: bool,
    /// "Add to queue" plays the songs added by hand in the order they were added.
    pub queue_in_order: bool,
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
    /// The bass boost, 0 (off) to 100.
    pub bass: u8,
    pub room: u8,
    pub skip_silence: bool,
    pub pause_fade: bool,
}

impl Default for Settings {
    fn default() -> Self {
        // A light bass lift: half the app's "Bass boost".
        let eq = [3.0, 2.5, 2.0, 1.0, 0.25, 0.0, 0.0, 0.0, 0.0, 0.0];
        Self { autoplay: true, lyrics: true, queue_in_order: false, sponsorblock: false, normalize: false, equalizer: false, eq, no_clip: true, mono: false, balance: 0, crossfeed: 0, speed: 1.0, keep_pitch: true, pitch: 0, reverb: 0, room: 0, bass: 0, skip_silence: false, pause_fade: true }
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
    /// Songs of a hidden artist played from their own page or album: they aren't skipped.
    #[serde(default)]
    pub asked: HashSet<String>,
    /// The playlist the queue is, and its songs.
    #[serde(default)]
    pub list: Option<(String, HashSet<String>)>,
}

pub fn load_state(dir: &Path) -> Option<Saved> {
    read(&dir.join("web_state.json"))
}

pub fn save_state(dir: &Path, queue: &[Track], at: usize, volume: f32, asked: &HashSet<String>, list: Option<&(String, HashSet<String>)>) {
    write(&dir.join("web_state.json"), &json!({ "queue": queue, "at": at, "volume": volume, "asked": asked, "list": list }));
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
