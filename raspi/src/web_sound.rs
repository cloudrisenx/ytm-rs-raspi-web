//! Songs remembered with a sound of their own: the equalizer, speed, pitch and reverb they were
//! saved with, put in when one plays and taken out again after it (the desktop's ui/song_sound.rs).
//!
//! `Player::settings` always holds what's heard. While a remembered song plays that is its own
//! sound, and changing it changes the song's; the usual one waits aside, and is what gets saved.

use std::path::Path;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::Player;
use super::web_api::{Settings, read, write};
use crate::audio::eq::{self, Gains};
use crate::audio::reverb::RoomSize;
use crate::audio::tempo::Speed;
use crate::tr;

/// How many songs are remembered; the one saved longest ago goes first.
const KEPT: usize = 2000;
const FILE: &str = "web_song_sounds.json";

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Eq {
    on: bool,
    gains: Gains,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tempo {
    speed: f32,
    keep_pitch: bool,
    pitch: i32,
    reverb: u8,
    room: u8,
    #[serde(default)]
    bass: u8,
}

impl Default for Tempo {
    fn default() -> Self {
        Self { speed: 1.0, keep_pitch: true, pitch: 0, reverb: 0, room: 0, bass: 0 }
    }
}

impl Tempo {
    fn put_in(self, speed: &Speed) {
        speed.set(self.speed.clamp(0.5, 2.0));
        speed.set_keep_pitch(self.keep_pitch);
        speed.set_pitch(self.pitch.clamp(-12, 12));
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sound {
    eq: Eq,
    tempo: Tempo,
}

impl Settings {
    fn sound(&self) -> Sound {
        Sound {
            eq: Eq { on: self.equalizer, gains: self.eq },
            tempo: Tempo { speed: self.speed, keep_pitch: self.keep_pitch, pitch: self.pitch, reverb: self.reverb, room: self.room, bass: self.bass },
        }
    }

    fn set_sound(&mut self, Sound { eq, tempo }: Sound) {
        (self.equalizer, self.eq) = (eq.on, eq.gains);
        (self.speed, self.keep_pitch, self.pitch) = (tempo.speed, tempo.keep_pitch, tempo.pitch);
        (self.reverb, self.room, self.bass) = (tempo.reverb, tempo.room, tempo.bass);
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Saved {
    id: String,
    title: String,
    artist: String,
    eq: Eq,
    /// None when it was saved in a jam, where speed and effects are out of use: it plays with
    /// the usual ones.
    tempo: Option<Tempo>,
}

impl Saved {
    fn sound(&self, usual: Sound) -> Sound {
        Sound { eq: self.eq, tempo: self.tempo.unwrap_or(usual.tempo) }
    }

    /// "1.25× · Reverb 40% · Equalizer: Rock", as the desktop's list says it.
    fn about(&self) -> String {
        let t = self.tempo.unwrap_or_default();
        let pitch = if t.pitch > 0 { format!("+{}", t.pitch) } else { format!("\u{2212}{}", -t.pitch) };
        let preset = if self.eq.on { eq::preset_name(&self.eq.gains).unwrap_or(tr!("settings-custom")) } else { tr!("ui-off") };
        [
            ((t.speed - 1.0).abs() > 0.001).then(|| format!("{}×", (t.speed * 100.0).round() / 100.0)),
            (t.pitch != 0).then(|| tr!("player-pitch-semitones", pitch = pitch, count = t.pitch.abs())),
            (t.reverb > 0).then(|| tr!("player-reverb-amount", percent = t.reverb)),
            (t.bass > 0).then(|| format!("Bass {}%", t.bass)),
            Some(tr!("settings-remembered-eq", preset = preset)),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ")
    }
}

#[derive(Default)]
pub struct Sounds {
    /// The one saved longest ago first.
    songs: Vec<Saved>,
    changed: bool,
    /// The song playing, as listed, and the usual sound it came in to.
    song: Option<String>,
    came_in: Sound,
    /// The remembered song whose sound is in, and the usual sound, waiting aside.
    own: Option<(String, Sound)>,
    /// Grows whenever the sound settings changed by themselves.
    rev: u64,
    /// Crossfaded into: until the song starts, the one before still plays with its equalizer.
    waits: bool,
    in_jam: bool,
}

impl Sounds {
    pub fn load(dir: &Path) -> Self {
        Self { songs: read(&dir.join(FILE)).unwrap_or_default(), ..Self::default() }
    }

    pub fn save(&mut self, dir: &Path) {
        if std::mem::take(&mut self.changed) {
            write(&dir.join(FILE), &self.songs);
        }
    }

    fn usual(&self, live: Sound) -> Sound {
        self.own.as_ref().map_or(live, |(_, usual)| *usual)
    }

    /// The first of `ids` that's remembered.
    fn find(&self, ids: &[String]) -> Option<&Saved> {
        ids.iter().find_map(|id| self.songs.iter().find(|s| s.id == *id))
    }

    /// `live` is the sound in now, `ids` the song playing, as listed and as the version standing
    /// in for it. Notes a change to a remembered song's sound; the sound to put in, if another.
    fn sync(&mut self, ids: &[String], live: Sound) -> Option<Sound> {
        // First, as the last change may have come just before the song did.
        self.note(live);
        let next = self.find(ids).cloned();
        let mut now = live;
        if self.own.as_ref().map(|(id, _)| id) != next.as_ref().map(|s| &s.id) {
            now = self.usual(live);
            self.come_in(ids, now);
            let usual = now;
            self.own = next.map(|song| {
                now = song.sound(usual);
                (song.id, usual)
            });
        } else {
            self.come_in(ids, self.usual(live));
        }
        (now != live).then_some(now)
    }

    fn come_in(&mut self, ids: &[String], usual: Sound) {
        if self.song.as_ref() != ids.first() {
            (self.song, self.came_in) = (ids.first().cloned(), usual);
        }
    }

    fn note(&mut self, live: Sound) {
        let Some((id, usual)) = &self.own else { return };
        let Some(song) = self.songs.iter_mut().find(|s| s.id == *id) else { return };
        let tempo = (song.tempo.is_some() || live.tempo != usual.tempo).then_some(live.tempo);
        if (song.eq, song.tempo) != (live.eq, tempo) {
            (song.eq, song.tempo) = (live.eq, tempo);
            self.changed = true;
        }
    }

    /// Remembers the song playing with the sound in now. What it was changed to while this song
    /// played was for this song: the next ones go on as before it.
    fn remember(&mut self, song: Saved, live: Sound) {
        let tempo = if song.tempo.is_some() { self.came_in.tempo } else { live.tempo };
        self.own = Some((song.id.clone(), Sound { tempo, ..self.came_in }));
        self.songs.retain(|s| s.id != song.id);
        self.songs.push(song);
        let over = self.songs.len().saturating_sub(KEPT);
        self.songs.drain(..over);
        self.changed = true;
    }

    fn forget(&mut self, gone: impl Fn(&str) -> bool) {
        let had = self.songs.len();
        self.songs.retain(|s| !gone(&s.id));
        self.changed |= self.songs.len() != had;
    }

    fn list(&self) -> Value {
        json!({ "songs": self.songs.iter().rev().map(|s| json!({ "id": s.id, "title": s.title, "artist": s.artist, "about": s.about() })).collect::<Vec<_>>() })
    }
}

impl Player {
    /// The song playing, as listed and as the version standing in for it.
    fn sound_ids(&self) -> Vec<String> {
        self.queue.current().map(|t| t.id.clone()).into_iter().chain(self.song_version_id()).collect()
    }

    /// The settings without the sound of a remembered song: what gets saved and exported.
    pub(super) fn usual_settings(&self) -> Settings {
        let mut settings = self.settings;
        settings.set_sound(self.sounds.usual(settings.sound()));
        settings
    }

    /// Settings read from a file are the usual ones; the playing song's own come back after.
    pub(super) fn take_settings(&mut self, settings: Settings) {
        (self.settings, self.sounds.own) = (settings, None);
    }

    /// The playing song's own sound goes into the settings, or the usual one comes back.
    fn sound_sync(&mut self) -> bool {
        let sound = self.sounds.sync(&self.sound_ids(), self.settings.sound());
        if let Some(sound) = sound {
            self.settings.set_sound(sound);
            self.sounds.rev += 1;
        }
        sound.is_some()
    }

    /// Normal in a jam, where everyone hears the same song at the same moment.
    fn heard(&self, tempo: Tempo) -> Tempo {
        if self.jam.open() { Tempo::default() } else { tempo }
    }

    /// Hands the sound to the engine; the equalizer and reverb glide there over `over` ms.
    pub(super) fn apply_sound(&self, over: u32, anew: bool) {
        let sound = self.settings.sound();
        let gains = sound.eq.gains.map(|g| g.clamp(-eq::MAX_DB, eq::MAX_DB));
        self.audio.set_eq(sound.eq.on, &gains, self.settings.no_clip, over);
        let tempo = self.heard(sound.tempo);
        self.audio.set_bass(tempo.bass.min(100), over, anew);
        self.audio.set_reverb(tempo.reverb.min(100), RoomSize::ALL[usize::from(tempo.room).min(RoomSize::ALL.len() - 1)], over, anew);
        tempo.put_in(&self.audio.status.speed_arc());
    }

    /// Another song is on its way, with a speed of its own, out of the way of the one before.
    /// `fading`: that one plays on until this one starts.
    pub(super) fn sound_start(&mut self, speed: Arc<Speed>, fading: bool) {
        self.sound_sync();
        self.heard(self.settings.sound().tempo).put_in(&speed);
        self.audio.use_speed(speed);
        self.sounds.waits = fading;
        if !fading {
            self.apply_sound(0, true);
        }
    }

    /// Puts what the next song, `ids`, will be heard at in `speed`.
    pub(super) fn sound_ahead(&self, ids: &[String], speed: &Speed) {
        let usual = self.sounds.usual(self.settings.sound());
        self.heard(self.sounds.find(ids).map_or(usual, |s| s.sound(usual)).tempo).put_in(speed);
    }

    /// Runs after every event, at least twice a second.
    pub(super) fn sound_tick(&mut self) {
        let jam = self.jam.open();
        let changed = self.sound_sync() | (std::mem::replace(&mut self.sounds.in_jam, jam) != jam);
        if self.sounds.waits {
            if !self.loading {
                self.sounds.waits = false;
                self.apply_sound(self.audio.status.fades_in(self.generation), true);
            }
        } else if changed {
            self.apply_sound(0, false);
        }
    }

    /// Adds to what `/api/state` says.
    pub(super) fn sound_state(&self, state: &mut Value) {
        state["song_sound"] = json!({ "on": self.sounds.own.is_some(), "rev": self.sounds.rev });
    }

    pub(super) fn sound_list(&self) -> Value {
        self.sounds.list()
    }

    /// "Remember for this song", for the song playing.
    pub(super) fn sound_remember(&mut self, on: bool) {
        let ids = self.sound_ids();
        if on {
            self.sound_sync();
            let Some(track) = self.queue.current() else { return };
            let live = self.settings.sound();
            let song = Saved { id: track.id.clone(), title: track.title.clone(), artist: track.artist_line(), eq: live.eq, tempo: (!self.jam.open()).then_some(live.tempo) };
            self.sounds.remember(song, live);
        } else {
            // Both, if a video and the song it plays as were each remembered.
            self.sounds.forget(|id| ids.iter().any(|i| i == id));
        }
        self.sound_tick();
        self.usual_settings().save(&self.dir);
    }

    /// `None`: all of them.
    pub(super) fn sound_forget(&mut self, id: Option<&str>) {
        self.sounds.forget(|i| id.is_none_or(|id| i == id));
        self.sound_tick();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(speed: f32) -> Sound {
        Sound { tempo: Tempo { speed, ..Tempo::default() }, ..Sound::default() }
    }

    /// As `Player` drives it: `ids` plays, with `live` in.
    fn play(sounds: &mut Sounds, ids: &[&str], live: &mut Sound) {
        let ids: Vec<String> = ids.iter().map(|id| (*id).to_owned()).collect();
        if let Some(sound) = sounds.sync(&ids, *live) {
            *live = sound;
        }
    }

    fn saved(id: &str, sound: Sound) -> Saved {
        Saved { id: id.into(), title: id.into(), artist: String::new(), eq: sound.eq, tempo: Some(sound.tempo) }
    }

    #[test]
    fn a_remembered_song_has_its_own_sound_and_the_rest_the_usual_one() {
        let (mut sounds, mut live) = (Sounds::default(), at(1.0));
        play(&mut sounds, &["a"], &mut live);
        // Changed while it plays, then remembered: the next song goes on as before it.
        live = at(1.25);
        play(&mut sounds, &["a"], &mut live);
        sounds.remember(saved("a", live), live);
        assert_eq!((live, sounds.usual(live)), (at(1.25), at(1.0)));
        play(&mut sounds, &["b"], &mut live);
        assert_eq!((live, sounds.own.is_some()), (at(1.0), false));
        // Changed while it plays, it keeps that; also as the version of a video.
        play(&mut sounds, &["video", "a"], &mut live);
        assert_eq!(live, at(1.25));
        live = at(1.5);
        play(&mut sounds, &["b"], &mut live);
        assert_eq!(live, at(1.0));
        play(&mut sounds, &["a"], &mut live);
        assert_eq!((live, sounds.usual(live)), (at(1.5), at(1.0)));
        // Forgotten while it plays.
        sounds.forget(|id| id == "a");
        play(&mut sounds, &["a"], &mut live);
        assert_eq!((live, sounds.own.is_some()), (at(1.0), false));
    }

    #[test]
    fn the_songs_saved_longest_ago_go_and_the_rest_are_read_back() {
        let mut sounds = Sounds::default();
        for i in 0..=KEPT {
            sounds.remember(saved(&i.to_string(), at(1.25)), at(1.25));
        }
        assert_eq!((sounds.songs.len(), sounds.songs[0].id.as_str()), (KEPT, "1"));
        let dir = std::env::temp_dir().join(format!("aeri-sounds-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        sounds.save(&dir);
        let read = Sounds::load(&dir);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!((read.songs.len(), read.songs[0].sound(at(1.0))), (KEPT, at(1.25)));
        assert_eq!(read.songs[0].about(), "1.25× · Equalizer: Off");
    }
}
