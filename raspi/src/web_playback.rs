//! Playback features of the dashboard, as the app's ui/playback.rs does them: gapless and
//! crossfade, resume, the queue from other devices, shuffle, volume, songs for music
//! videos and the sleep timer.

use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tiny_http::{Method, Request};

use super::web_api::{read, write};
use super::{Player, reply};
use crate::audio::tempo::Speed;
use crate::audio::{AudioCmd, CrossfadeStyle};
use crate::backend::{Req, Resp};
use crate::model::Track;
use crate::unix_secs;

const CROSSFADE_MAX: u32 = 12;
const STEPS: [u32; 5] = [1, 2, 3, 5, 10];

#[derive(Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    gapless: bool,
    crossfade: bool,
    crossfade_secs: u32,
    crossfade_style: String,
    crossfade_skips: bool,
    resume_on_start: bool,
    pick_up_queue: bool,
    smart_shuffle: bool,
    /// One song is mixed in after this many of the queue's.
    smart_shuffle_every: u32,
    /// `balanced` keeps an artist's songs apart, `random` doesn't look.
    shuffle_mode: String,
    shuffle_unplayed_albums: bool,
    log_volume: bool,
    volume_step: u32,
    high_quality: bool,
    play_songs: bool,
}

impl Default for Saved {
    fn default() -> Self {
        // The app's defaults, but high quality: preparing it is slow on a Pi 2.
        Self {
            gapless: true,
            crossfade: false,
            crossfade_secs: 5,
            crossfade_style: CrossfadeStyle::Linear.key().to_owned(),
            crossfade_skips: false,
            resume_on_start: false,
            pick_up_queue: true,
            smart_shuffle: false,
            smart_shuffle_every: 3,
            shuffle_mode: "balanced".to_owned(),
            shuffle_unplayed_albums: false,
            log_volume: true,
            volume_step: 5,
            high_quality: false,
            play_songs: true,
        }
    }
}

impl Saved {
    /// With the values `changes` gives known keys; one of the wrong type is ignored.
    fn merged(&self, changes: &Value) -> Self {
        let mut all = json!(self);
        for (key, value) in changes.as_object().into_iter().flatten() {
            let Some(old) = all.get(key).cloned() else { continue };
            all[key.as_str()] = value.clone();
            if Self::deserialize(&all).is_err() {
                all[key.as_str()] = old;
            }
        }
        let mut new = Self::deserialize(&all).unwrap_or_default();
        new.crossfade_secs = new.crossfade_secs.clamp(1, CROSSFADE_MAX);
        new.smart_shuffle_every = new.smart_shuffle_every.clamp(1, 10);
        if !["balanced", "random"].contains(&new.shuffle_mode.as_str()) {
            new.shuffle_mode = "balanced".to_owned();
        }
        if !STEPS.contains(&new.volume_step) {
            new.volume_step = 5;
        }
        new
    }
}

/// Where the queue's song was left.
#[derive(Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Point {
    id: String,
    ms: u64,
    /// When something last played here, in unix seconds.
    listened_at: u64,
}

#[derive(Clone, Copy)]
enum Sleep {
    At(Instant),
    SongEnd,
}

/// The next song, staged in the audio engine for a gapless handoff.
struct Staged {
    after: u64,
    generation: u64,
    id: String,
    /// Asked for as the song version of a music video.
    want_song: bool,
    song: Option<Track>,
    /// Its own, which may change until it plays.
    speed: Arc<Speed>,
}

#[derive(Default)]
pub struct State {
    saved: Saved,
    point: Point,
    point_saved: Option<Instant>,
    /// Play starts the restored song here.
    pub(super) resume_at: Option<Duration>,
    /// The next start crossfades from what plays.
    handoff: bool,
    /// The highest generation given out: a staged song holds one above the playing one.
    last_generation: u64,
    staged: Option<Staged>,
    /// The play (generation, listed id) that plays a song version instead.
    playing_as: Option<(u64, String, Track)>,
    /// The id last fetched ahead.
    prefetched: String,
    sleep: Option<Sleep>,
    smart_seed: String,
    /// Songs Smart shuffle mixed in.
    mixed: HashSet<String>,
    /// Songs heard, for "shuffle only unplayed album tracks".
    played: HashSet<String>,
    checked: Option<Instant>,
    /// The play and song last noted for the Cached tab.
    kept_named: (u64, String),
    /// The song last picked up from another device, and how many were.
    picked_up: (u64, String),
}

impl State {
    pub fn load(dir: &Path) -> Self {
        Self {
            saved: read(&dir.join("web_playback.json")).unwrap_or_default(),
            point: read(&dir.join("web_position.json")).unwrap_or_default(),
            ..Self::default()
        }
    }
}

fn random() -> usize {
    let mut bytes = [0; 4];
    let _ = getrandom::fill(&mut bytes);
    u32::from_le_bytes(bytes) as usize
}

impl Player {
    fn jammed(&self) -> bool {
        self.jam.guest() || self.jam.is_host()
    }

    /// Hands the settings to the audio engine and backend. Before the saved volume is put
    /// back: switching the curve moves the volume.
    pub(super) fn playback_apply(&mut self) {
        let s = &self.playback.saved;
        self.audio.set_log_volume(s.log_volume);
        self.audio.set_crossfade_style(CrossfadeStyle::from_key(&s.crossfade_style));
        self.audio.set_crossfade(if s.crossfade { s.crossfade_secs } else { 0 });
        self.audio.set_gapless(s.gapless);
        self.backend.set_high_quality(s.high_quality);
        if !s.gapless || s.crossfade {
            self.clear_staged();
        }
    }

    /// Once the last run's queue is back: its place, and playing on if that's switched on.
    pub(super) fn playback_restore(&mut self) {
        let Some(track) = self.queue.current() else { return };
        let ms = self.playback.point.ms;
        let length = u64::from(track.duration.unwrap_or(0)) * 1000;
        if track.id == self.playback.point.id && ms > 0 && (length == 0 || ms + 5000 < length) {
            self.audio.status.position_ms.store(ms, Ordering::Relaxed);
            self.playback.resume_at = Some(Duration::from_millis(ms));
        }
        if self.playback.saved.resume_on_start {
            self.resume();
        }
    }

    /// The queue's song is about to start at `at`: takes its generation, and says how to
    /// stop what plays and which version to ask for.
    pub(super) fn playback_starting(&mut self, track: &Track, at: Duration) -> (AudioCmd, Option<Track>, Option<Box<Track>>) {
        self.clear_staged();
        self.playback.resume_at = None;
        self.generation = self.next_generation();
        let halt = if self.playback.handoff && at.is_zero() { AudioCmd::Handoff } else { AudioCmd::Stop };
        // Picking up mid-song (a seek, a broken stream) goes on with the version playing.
        let carried = self.playback.playing_as.take().filter(|(_, listed, _)| !at.is_zero() && *listed == track.id && !self.jammed());
        if let Some((_, listed, song)) = carried {
            self.playback.playing_as = Some((self.generation, listed, song.clone()));
            return (halt, None, Some(Box::new(song)));
        }
        let song_of = (at.is_zero() && self.wants_song(track)).then(|| track.clone());
        (halt, song_of, None)
    }

    /// With played songs kept on disk, the one playing is noted by name, for the Cached tab: once a play.
    fn name_kept_song(&mut self) {
        if !self.keeps_songs() || !self.audio.status.started(self.generation) {
            return;
        }
        let Some(track) = self.playing_track().cloned() else { return };
        let key = (self.generation, track.id.clone());
        if self.playback.kept_named != key {
            self.playback.kept_named = key;
            self.backend.name_kept_song(track);
        }
    }

    /// What is heard: the queue's song, or the song version playing in a music video's place.
    pub(super) fn playing_track(&self) -> Option<&Track> {
        let version = self.playback.playing_as.as_ref().filter(|(generation, ..)| *generation == self.generation).map(|(.., song)| song);
        version.or_else(|| self.queue.current())
    }

    fn next_generation(&mut self) -> u64 {
        self.playback.last_generation = self.playback.last_generation.max(self.generation) + 1;
        self.playback.last_generation
    }

    fn wants_song(&self, track: &Track) -> bool {
        self.playback.saved.play_songs && track.music_video && !self.jammed()
    }

    /// The version that plays in the listed song's place.
    pub(super) fn song_version_id(&self) -> Option<String> {
        self.playback.playing_as.as_ref().filter(|(generation, ..)| *generation == self.generation).map(|(_, _, song)| song.id.clone())
    }

    /// The playing audio is a song version: segments marked on its video don't apply.
    pub(super) fn playback_song_version(&self) -> bool {
        self.playback.playing_as.as_ref().is_some_and(|(generation, ..)| *generation == self.generation)
    }

    /// Next was pressed: it crossfades when that's switched on.
    pub(super) fn playback_skip(&mut self) {
        self.playback.handoff = self.playback.saved.crossfade_skips && !self.paused;
        self.start_anew();
        self.playback.handoff = false;
    }

    /// Close to the end with crossfade on: the next song starts into this one.
    pub(super) fn playback_ending(&mut self, generation: u64) {
        let more = self.gapless_next().is_some();
        if generation != self.generation || self.jam.guest() || matches!(self.playback.sleep, Some(Sleep::SongEnd)) || !more {
            return;
        }
        self.playback.handoff = true;
        self.advance();
        self.playback.handoff = false;
        self.dirty = true;
    }

    /// The song gapless playback goes on with.
    fn gapless_next(&self) -> Option<&Track> {
        if self.repeats_one() { self.queue.current() } else { self.queue.following(|t| self.skips(t)).map(|at| &self.queue.items[at]) }
    }

    pub(super) fn playback_prepare_next(&mut self, after: u64) {
        let s = &self.playback.saved;
        if after != self.generation || !s.gapless || s.crossfade || self.jam.guest() || !self.audio.status.started(after) {
            return;
        }
        let Some(track) = self.gapless_next().cloned() else { return };
        let want_song = self.wants_song(&track);
        let generation = self.next_generation();
        self.audio.status.staged_gen.store(generation, Ordering::Release);
        let speed = Arc::<Speed>::default();
        self.sound_ahead(std::slice::from_ref(&track.id), &speed);
        self.playback.staged = Some(Staged { after, generation, id: track.id.clone(), want_song, song: None, speed: speed.clone() });
        let fallback_duration_ms = track.duration.map_or(0, |d| u64::from(d) * 1000);
        let ask = self.asked(&track);
        self.backend.request(Req::StageNext { video_id: track.id.clone(), after, generation, song_of: want_song.then_some(track), fallback_duration_ms, ask, speed });
    }

    fn clear_staged(&mut self) {
        if self.playback.staged.take().is_some() {
            self.audio.status.staged_gen.store(0, Ordering::Release);
            self.audio.send(AudioCmd::ClearNext);
        }
    }

    /// Drops the staged song when something else comes next now.
    fn sync_staged(&mut self) {
        let Some(staged) = &self.playback.staged else { return };
        let fits = staged.after == self.generation && !self.jam.guest() && self.gapless_next().is_some_and(|t| t.id == staged.id && self.wants_song(t) == staged.want_song);
        if fits {
            let ids: Vec<String> = [&staged.id].into_iter().chain(staged.song.as_ref().map(|s| &s.id)).cloned().collect();
            self.sound_ahead(&ids, &staged.speed);
        } else {
            self.clear_staged();
        }
    }

    /// The staged song plays on already: the queue steps onto it.
    pub(super) fn playback_gapless_advanced(&mut self, generation: u64) {
        self.sync_staged();
        self.dirty = true;
        let staged = self.playback.staged.take().filter(|s| s.generation == generation);
        let Some(staged) = staged.filter(|_| self.repeats_one() || self.queue_next()) else {
            // The engine switched just as the queue changed: start what comes next instead.
            if self.audio.status.wanted_gen.load(Ordering::Relaxed) == generation {
                self.advance();
            }
            return;
        };
        self.generation = generation;
        self.from = Duration::ZERO;
        (self.paused, self.loading, self.ended, self.reopened, self.error) = (false, false, false, false, None);
        if matches!(self.radio, Some((_, true))) {
            self.radio = None;
        }
        let video_id = staged.song.as_ref().map_or(staged.id.as_str(), |s| s.id.as_str()).to_owned();
        self.playback.playing_as = staged.song.map(|song| (generation, staged.id, song));
        self.sound_start(staged.speed, false);
        self.backend.request(Req::GaplessStarted { video_id, generation });
        self.ask_segments();
    }

    /// The song ran out: true when the sleep timer waited for that, and the next one
    /// now waits at its start.
    pub(super) fn playback_slept(&mut self) -> bool {
        if !matches!(self.playback.sleep, Some(Sleep::SongEnd)) {
            return false;
        }
        self.set_sleep(None);
        if !self.repeats_one() {
            self.queue_next();
        }
        (self.paused, self.loading, self.ended, self.from) = (true, false, true, Duration::ZERO);
        let seconds = self.queue.current().and_then(|t| t.duration).unwrap_or(0);
        self.audio.status.duration_ms.store(u64::from(seconds) * 1000, Ordering::Relaxed);
        self.audio.status.position_ms.store(0, Ordering::Relaxed);
        true
    }

    fn set_sleep(&mut self, sleep: Option<Sleep>) {
        self.playback.sleep = sleep;
        self.audio.status.stop_at_end.store(matches!(sleep, Some(Sleep::SongEnd)), Ordering::Relaxed);
        self.audio.send(AudioCmd::SleepAt(match sleep {
            Some(Sleep::At(at)) => Some(at),
            _ => None,
        }));
        if matches!(sleep, Some(Sleep::SongEnd)) {
            self.clear_staged();
        }
    }

    /// The Shuffle button: what's to come is mixed, everything but the playing song, or
    /// with that setting on an album, only what wasn't heard.
    pub(super) fn playback_shuffle(&mut self) {
        let Some(current) = self.queue.current().cloned() else { return };
        // No longer in the order Resume goes by.
        self.library.list = None;
        let queue = &mut self.queue;
        queue.items.retain(|t| t.id == current.id || !self.playback.mixed.contains(&t.id));
        self.playback.mixed.clear();
        let at = queue.items.iter().position(|t| t.id == current.id).unwrap_or(0);
        let current = queue.items.remove(at);
        let album = current.album.as_ref().and_then(|a| a.id.as_deref());
        let one_album = album.is_some() && queue.items.iter().all(|t| t.album.as_ref().and_then(|a| a.id.as_deref()) == album);
        let mut heard = Vec::new();
        if self.playback.saved.shuffle_unplayed_albums && one_album {
            (heard, queue.items) = std::mem::take(&mut queue.items).into_iter().partition(|t| self.playback.played.contains(&t.id));
        }
        queue.at = heard.len();
        heard.push(current);
        heard.append(&mut queue.items);
        queue.items = heard;
        if self.playback.saved.shuffle_mode == "random" {
            queue.shuffle_upcoming(random);
        } else {
            let artist = |t: &Track| t.artists.first().map_or_else(|| t.id.clone(), |a| a.name.to_lowercase());
            let to_come = queue.items.split_off(queue.at + 1);
            let last = queue.current().map(artist);
            queue.items.extend(super::play_queue::spread(to_come, last.as_deref(), artist, random));
        }
        self.smart_mix();
    }

    fn smart_mix(&mut self) {
        if !self.playback.saved.smart_shuffle || self.jam.guest() {
            return;
        }
        let Some(track) = self.queue.current().cloned() else { return };
        self.playback.smart_seed = track.id.clone();
        let song_of = self.wants_song(&track).then(|| track.clone());
        self.backend.request(Req::Radio { seed: track.id, song_of, smart: true, mix: None, ask: 0 });
    }

    fn mix_in(&mut self, tracks: Vec<Track>) {
        let mut have: HashSet<String> = self.queue.items.iter().map(|t| t.id.clone()).collect();
        let mut at = self.queue.at + 1;
        for track in tracks.into_iter().filter(|t| have.insert(t.id.clone())) {
            at += self.playback.saved.smart_shuffle_every as usize;
            if at > self.queue.items.len() {
                break;
            }
            self.remember(&track);
            self.playback.mixed.insert(track.id.clone());
            self.queue.items.insert(at, track);
            at += 1;
        }
    }

    /// Asks for the queue YouTube Music keeps across devices, when nothing plays here.
    fn pick_up(&mut self) {
        let idle = (self.paused || self.ended || self.queue.current().is_none()) && !self.loading;
        let due = self.playback.checked.is_none_or(|t| t.elapsed() > Duration::from_secs(60));
        if self.playback.saved.pick_up_queue && idle && due && !self.jammed() && self.backend.signed_in_now() {
            self.playback.checked = Some(Instant::now());
            self.backend.request(Req::ServerQueue);
        }
    }

    /// What another device played after anything here waits at its start, paused.
    fn adopt(&mut self, q: crate::ytm::ServerQueue) {
        let Some(track) = q.tracks.get(q.index).cloned() else { return };
        let idle = (self.paused || self.ended || self.queue.current().is_none()) && !self.loading && !self.jammed();
        // A minute's slack: this player's own plays reach that queue too.
        if !self.playback.saved.pick_up_queue || !idle || q.watched_at <= self.playback.point.listened_at + 60 || self.queue.current().is_some_and(|t| t.id == track.id) {
            return;
        }
        log::info!("picking up {} from another device", track.id);
        self.clear_staged();
        self.audio.send(AudioCmd::Stop);
        for t in &q.tracks {
            self.remember(t);
        }
        self.queue.items = q.tracks;
        self.queue.at = q.index;
        self.note_asked(&[]);
        (self.paused, self.ended, self.from, self.radio) = (true, true, Duration::ZERO, None);
        self.playback.resume_at = None;
        self.playback.playing_as = None;
        self.playback.point.listened_at = q.watched_at;
        self.audio.status.duration_ms.store(track.duration.map_or(0, |d| u64::from(d) * 1000), Ordering::Relaxed);
        self.audio.status.position_ms.store(0, Ordering::Relaxed);
        self.playback.picked_up = (self.playback.picked_up.0 + 1, track.title);
        self.dirty = true;
    }

    /// The volume step, as a part of the slider.
    pub(super) fn volume_step(&self) -> f32 {
        self.playback.saved.volume_step as f32 / 100.0
    }

    fn playback_body(&self) -> Value {
        let mut body = json!(self.playback.saved);
        body["styles"] = json!(CrossfadeStyle::ALL.map(|s| json!({ "key": s.key(), "name": s.label() })));
        body["steps"] = json!(STEPS);
        body
    }

    /// `None`: the request was one of these and is answered, or kept to answer later.
    pub(super) fn playback_get(&mut self, request: Request, path: &str, _query: &str) -> Option<Request> {
        if *request.method() == Method::Get && path == "/api/playback" {
            reply(request, 200, &self.playback_body());
            return None;
        }
        Some(request)
    }

    /// As `playback_get`, for a POST.
    pub(super) fn playback_post(&mut self, request: Request, path: &str, body: &Value) -> Option<Request> {
        match path {
            "/api/playback" => {
                let smart = self.playback.saved.smart_shuffle;
                self.playback.saved = self.playback.saved.merged(body);
                write(&self.dir.join("web_playback.json"), &self.playback.saved);
                self.playback_apply();
                if smart && !self.playback.saved.smart_shuffle {
                    let (at, mixed) = (self.queue.at, std::mem::take(&mut self.playback.mixed));
                    let mut i = 0;
                    self.queue.items.retain(|t| {
                        i += 1;
                        i - 1 <= at || !mixed.contains(&t.id)
                    });
                }
                reply(request, 200, &self.playback_body());
            }
            "/api/playback/pickup" => {
                self.pick_up();
                reply(request, 200, &self.state());
            }
            "/api/playback/sleep" => {
                if self.jammed() {
                    reply(request, 403, &json!({ "error": "The sleep timer is off in a jam." }));
                    return None;
                }
                let sleep = match body["minutes"].as_u64() {
                    Some(minutes @ 1..=1440) => Some(Sleep::At(Instant::now() + Duration::from_secs(minutes * 60))),
                    _ => (body["end"] == true).then_some(Sleep::SongEnd),
                };
                self.set_sleep(sleep);
                reply(request, 200, &self.state());
            }
            _ => return Some(request),
        }
        None
    }

    /// `None`: the answer was one of these.
    pub(super) fn playback_resp(&mut self, response: Resp) -> Option<Resp> {
        match response {
            Resp::Radio { seed, tracks, smart: true, .. } => {
                if self.playback.saved.smart_shuffle && seed == self.playback.smart_seed && !self.jam.guest() {
                    self.mix_in(tracks);
                    self.dirty = true;
                }
            }
            Resp::ServerQueue(q) => self.adopt(q),
            Resp::PlayingAs { generation, listed, song } => {
                if generation == self.generation {
                    self.playback.playing_as = song.map(|song| (generation, listed, song));
                }
            }
            Resp::StagedSong { generation, song, .. } => {
                if let Some(staged) = self.playback.staged.as_mut().filter(|s| s.generation == generation) {
                    staged.song = Some(song);
                }
            }
            other => return Some(other),
        }
        None
    }

    /// Adds to what `/api/state` says.
    pub(super) fn playback_state(&self, state: &mut Value) {
        state["sleep"] = match self.playback.sleep {
            Some(Sleep::At(at)) => json!({ "seconds": at.saturating_duration_since(Instant::now()).as_secs() }),
            Some(Sleep::SongEnd) => json!({ "end": true }),
            None => Value::Null,
        };
        state["picked_up"] = json!({ "count": self.playback.picked_up.0, "title": self.playback.picked_up.1 });
        state["volume_step"] = json!(self.playback.saved.volume_step);
    }

    /// Runs after every event, at least twice a second.
    pub(super) fn playback_tick(&mut self) {
        match self.playback.sleep {
            Some(_) if self.jammed() => self.set_sleep(None),
            Some(Sleep::At(at)) if at <= Instant::now() => {
                // The audio thread has paused; a song still loading pauses once it starts.
                self.playback.sleep = None;
                self.paused = true;
            }
            _ => {}
        }
        self.sync_staged();
        if self.playback.checked.is_none() {
            self.pick_up();
        }
        let Some(id) = self.queue.current().map(|t| t.id.clone()) else { return };
        if !self.paused && !self.loading && !self.ended {
            self.playback.point.listened_at = unix_secs();
            self.playback.played.insert(id.clone());
            self.name_kept_song();
            // Fetched ahead, so Next and a crossfade don't wait for YouTube.
            let next = self.queue.following(|t| self.skips(t)).map(|at| &self.queue.items[at]).filter(|t| t.id != self.playback.prefetched && self.playback.staged.is_none()).cloned();
            if let Some(next) = next {
                self.playback.prefetched = next.id.clone();
                let song_of = self.wants_song(&next).then(|| next.clone());
                let ask = self.asked(&next);
                self.backend.request(Req::Prefetch { video_id: next.id, song_of, ask, restored: None });
            }
        }
        // shortcut: written every 10 s at most (SD card); a power cut loses that much.
        if !self.loading && self.playback.point_saved.is_none_or(|t| t.elapsed() >= Duration::from_secs(10)) {
            let ms = self.playback.resume_at.unwrap_or_else(|| self.audio.status.position()).as_millis() as u64;
            if id != self.playback.point.id || ms != self.playback.point.ms {
                (self.playback.point.id, self.playback.point.ms) = (id, ms);
                self.playback.point_saved = Some(Instant::now());
                write(&self.dir.join("web_position.json"), &self.playback.point);
            }
        }
    }
}
