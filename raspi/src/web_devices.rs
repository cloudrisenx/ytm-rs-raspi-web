//! Where the sound goes (the Pi's own outputs, AirPlay and Chromecast speakers) and
//! remote control for programs like a Stream Deck (src/remote.rs).

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::play_queue::Repeat;
use super::web_api::{read, write};
use super::Player;
use crate::audio::{AudioCmd, OutputDevice, RemoteState};
use crate::backend::{LinkTo, LinkUse, Req};
use crate::destination::{self, Destination};
use crate::link::Link;
use crate::model::Track;
use crate::remote::{Cmd, Remote, RepeatMode, Snapshot};

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    /// Look for speakers on the network.
    search: bool,
    /// `Destination::key` of the output picked.
    output: String,
    remote: bool,
}

pub struct State {
    saved: Saved,
    remote: Remote,
    /// Each song's rating as last heard: liked, disliked or neither (`None`).
    pub liked: HashMap<String, Option<bool>>,
    /// The song whose rating was last asked for.
    asked: String,
    wake: std::sync::Arc<dyn Fn() + Send + Sync>,
    hdmi: Hdmi,
    /// Whether HDMI takes sound this moment, from `watch_hdmi`.
    seen: Arc<AtomicBool>,
    /// HDMI didn't open: the song goes on by itself when it does, if that is soon.
    waiting: Option<Instant>,
}

impl State {
    pub fn load(dir: &Path, wake: std::sync::Arc<dyn Fn() + Send + Sync>) -> Self {
        let mut saved: Saved = read(&dir.join("web_devices.json")).unwrap_or_default();
        // Picked before the Pi's HDMI was listed by the name that plays.
        if saved.output == "alsa:hw:CARD=vc4hdmi,DEV=0" {
            saved.output = PI_HDMI.to_owned();
        }
        let seen = watch_hdmi();
        let hdmi = Hdmi { ready: seen.load(Ordering::Relaxed), away: None };
        Self { saved, remote: Remote::new(), liked: HashMap::new(), asked: String::new(), wake, hdmi, seen, waiting: None }
    }

    /// `Destination::key` of the output picked.
    pub fn output(&self) -> &str {
        &self.saved.output
    }

    /// Asks for the rating of the playing song again.
    pub fn forget_rating(&mut self, id: &str) {
        self.liked.remove(id);
        self.asked.clear();
    }

    /// Not waiting for HDMI any more: something else was asked for.
    pub fn stop_waiting(&mut self) {
        self.waiting = None;
    }

    /// HDMI is picked, but there is no screen on it to play the sound.
    pub fn unplugged(&self) -> bool {
        is_hdmi(&self.saved.output) && !self.hdmi.ready
    }
}

/// The Pi's own HDMI: its direct device takes only S/PDIF frames, which ALSA makes here.
const PI_HDMI: &str = "alsa:sysdefault:CARD=vc4hdmi";

fn is_hdmi(output: &str) -> bool {
    output.starts_with("alsa:") && output.to_ascii_lowercase().contains("hdmi")
}

const DRM: &str = "/sys/class/drm";

/// Whether a screen on HDMI is plugged in and has told the Pi about itself (its EDID). Without that
/// ALSA can't open the HDMI output, or plays on unheard with no error. Right after plugging in it is
/// there without an EDID for a moment.
fn hdmi_ready(drm: &Path) -> bool {
    let Ok(connectors) = std::fs::read_dir(drm) else { return false };
    connectors.flatten().filter(|c| c.file_name().to_string_lossy().contains("HDMI")).map(|c| c.path()).any(|c| {
        std::fs::read_to_string(c.join("status")).is_ok_and(|s| s.trim() != "disconnected") && std::fs::read(c.join("edid")).is_ok_and(|edid| !edid.is_empty())
    })
}

/// Looks at HDMI twice a second on a thread of its own: while the kernel asks a TV what it is, which
/// takes seconds with one that doesn't answer, reading the EDID waits too.
fn watch_hdmi() -> Arc<AtomicBool> {
    let look = || hdmi_ready(Path::new(DRM));
    let seen = Arc::new(AtomicBool::new(look()));
    let out = seen.clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_millis(500));
        out.store(look(), Ordering::Relaxed);
    });
    seen
}

/// The sound cards as last listed.
struct Cards {
    last: Mutex<Vec<OutputDevice>>,
    listing: AtomicBool,
}

static CARDS: Cards = Cards { last: Mutex::new(Vec::new()), listing: AtomicBool::new(false) };

impl Cards {
    /// ALSA's list, one asking at a time; the last one when it takes longer than `patience`.
    fn get(&'static self, patience: Duration, list: impl FnOnce() -> Vec<OutputDevice> + Send + 'static) -> Vec<OutputDevice> {
        if !self.listing.swap(true, Ordering::AcqRel) {
            std::thread::spawn(move || {
                let cards = list();
                *self.last.lock().unwrap() = cards;
                self.listing.store(false, Ordering::Release);
            });
        }
        let asked = Instant::now();
        while self.listing.load(Ordering::Acquire) && asked.elapsed() < patience {
            std::thread::sleep(Duration::from_millis(20));
        }
        self.last.lock().unwrap().clone()
    }
}

/// Whether `key` can be from the list of outputs. ALSA takes much more for a name, such as one that
/// writes to a file or runs a program, and the network speaker's settings hold it too.
fn is_output(key: &str) -> bool {
    let Some(pcm) = key.strip_prefix("alsa:") else { return key.is_empty() || Destination::parse(key).is_remote() };
    let card = |rest: &str| rest.starts_with("CARD=") && rest.bytes().all(|b| b.is_ascii_alphanumeric() || b"_-=,".contains(&b));
    match pcm.split_once(':') {
        Some((kind, rest)) => ["sysdefault", "front", "hdmi", "iec958", "plughw", "hw"].contains(&kind) && card(rest),
        None => ["pipewire", "pulse"].contains(&pcm),
    }
}

/// How long HDMI has to be away: a TV changing its input lets go of it for a few seconds.
const AWAY: Duration = Duration::from_secs(6);

/// Whether HDMI takes sound, as far as the listener is concerned.
struct Hdmi {
    ready: bool,
    away: Option<Instant>,
}

impl Hdmi {
    /// True when it changed.
    fn look(&mut self, ready: bool, now: Instant) -> bool {
        if ready || !self.ready {
            self.away = None;
            return std::mem::replace(&mut self.ready, ready) != ready;
        }
        let gone = now.duration_since(*self.away.get_or_insert(now)) >= AWAY;
        self.ready = !gone;
        gone
    }
}

pub(super) const UNPLUGGED: &str = "HDMI is unplugged. Plug it in, or pick another output.";

impl Player {
    /// Applies what was saved.
    pub(super) fn devices_start(&mut self) {
        let saved = &self.devices.saved;
        destination::set_allowed(saved.search);
        if saved.search {
            destination::discover();
        }
        let to = Destination::parse(&saved.output);
        if to != Destination::default() && (saved.search || !to.is_remote()) {
            self.aim(to);
        }
        self.remote_switch();
    }

    /// An HDMI without a screen waits for one (`devices_tick`).
    fn aim(&self, to: Destination) {
        if !self.devices.unplugged() {
            self.audio.send(AudioCmd::SetDestination(to));
        }
    }

    /// Follows the HDMI plug: ALSA says nothing when it is pulled, and the song would run on unheard.
    pub(super) fn devices_tick(&mut self) {
        let ready = self.devices.seen.load(Ordering::Relaxed);
        if self.devices.hdmi.look(ready, Instant::now()) {
            log::info!("HDMI: {}", if ready { "ready" } else { "unplugged" });
            if ready && is_hdmi(&self.devices.saved.output) {
                self.aim(Destination::parse(&self.devices.saved.output));
                if self.jam.guest() {
                    self.sync();
                }
            }
        }
        let waited = self.devices.waiting.filter(|_| self.devices.unplugged() || ready || !is_hdmi(&self.devices.saved.output));
        if self.devices.unplugged() && self.queue.current().is_some() && (!self.paused || waited.is_some()) {
            self.devices.waiting = None;
            if self.jam.guest() {
                self.stop_at(self.audio.status.position());
            } else if !self.paused {
                self.pause();
            }
            self.dirty = true;
            self.tell(UNPLUGGED.to_owned());
        } else if waited.is_some_and(|t| t.elapsed() >= Duration::from_secs(1)) {
            self.devices.waiting = None;
            self.resume();
        }
    }

    /// The output didn't open, with the song at `at`. An HDMI that was just pulled is waited for, the
    /// song keeping its place; one that is there gets one more try. False: it is another failure.
    pub(super) fn devices_wait(&mut self, at: Duration) -> bool {
        let ready = self.devices.seen.load(Ordering::Relaxed);
        if !is_hdmi(&self.devices.saved.output) || self.ended || (ready && self.reopened) {
            return false;
        }
        let playing = !self.paused;
        self.stop_at(at);
        // A guest is brought back by the host's next word.
        if !self.jam.guest() {
            self.reopened = ready;
            self.playback.resume_at = Some(at);
            self.devices.waiting = playing.then(Instant::now);
        }
        true
    }

    pub(super) fn devices_state(&self, state: &mut Value) {
        // So that an open list of outputs is asked for again.
        state["hdmi"] = json!(self.devices.hdmi.ready);
    }

    fn remote_switch(&mut self) {
        if self.devices.saved.remote {
            let wake = self.devices.wake.clone();
            self.devices.remote.start(move || wake());
        } else {
            self.devices.remote.stop();
        }
    }

    /// Asks YouTube Music once how the playing song is rated.
    pub(super) fn ask_rating(&mut self) {
        let Some(track) = self.queue.current().cloned() else { return };
        let id = &super::rate_id(&track.id);
        // A file of My files is searched for on YouTube Music once, to be liked there.
        if track.id.starts_with("local-") && *id == track.id {
            return self.match_local(&track);
        }
        if *id != self.devices.asked && !self.devices.liked.contains_key(id) && self.backend.signed_in_now() {
            self.devices.asked = id.clone();
            self.backend.request(Req::SongRating { video_id: id.clone(), round: 0 });
        }
    }

    pub(super) fn ratings(&self) -> Value {
        self.devices.liked.iter().map(|(id, rating)| (id.clone(), json!(word(*rating)))).collect::<serde_json::Map<_, _>>().into()
    }

    pub(super) fn rating(&self) -> Option<&'static str> {
        let rating = self.queue.current().and_then(|t| self.devices.liked.get(&super::rate_id(&t.id)))?;
        Some(word(*rating))
    }

    /// To be run away from the player's own loop: ALSA can take seconds to list its outputs.
    pub(super) fn outputs(&self) -> impl FnOnce() -> Value + Send + 'static + use<> {
        let (search, output, remote) = (self.devices.saved.search, self.devices.saved.output.clone(), self.devices.saved.remote);
        let (hdmi, unplugged, speakers) = (self.devices.hdmi.ready, self.devices.unplugged(), self.audio.remote_state());
        move || {
            let picked = Destination::parse(&output);
            let mut list = vec![json!({ "key": "", "name": "Default output", "kind": "local" })];
            let card = match picked {
                Destination::Local(card) => card,
                Destination::Remote { .. } => None,
            };
            for card in CARDS.get(Duration::from_secs(2), move || crate::audio::output_devices(card.as_deref())) {
                // Without a screen that says it takes sound, HDMI only fails: leave it out.
                if !is_hdmi(&card.id) || hdmi {
                    // The direct device skips ALSA's plug layer: the bit-perfect one. A picked
                    // hw device replaces its sysdefault above, so list both from the card name.
                    let name = short(card.name.trim_end_matches(" (direct)"));
                    let direct = card.id.strip_prefix("alsa:hw:CARD=").and_then(|r| r.strip_suffix(",DEV=0"));
                    if let Some(rest) = direct.or_else(|| card.id.strip_prefix("alsa:sysdefault:CARD=")) {
                        // A USB card behind ALSA's mixer (dmix) fails to open on some DACs and leaves the
                        // player stuck: only the built-in jack keeps both, a USB card is listed direct.
                        if rest == "vc4hdmi" {
                            list.push(json!({ "key": PI_HDMI, "name": "HDMI", "kind": "local" }));
                        } else if rest == "Headphones" {
                            list.push(json!({ "key": format!("alsa:sysdefault:CARD={rest}"), "name": name, "kind": "local" }));
                            list.push(json!({ "key": format!("alsa:hw:CARD={rest},DEV=0"), "name": format!("{name} (direct)"), "kind": "local" }));
                        } else {
                            list.push(json!({ "key": format!("alsa:hw:CARD={rest},DEV=0"), "name": name, "kind": "local" }));
                        }
                    } else {
                        list.push(json!({ "key": card.id, "name": card.name, "kind": "local" }));
                    }
                }
            }
            if search {
                for speaker in destination::receivers() {
                    let to = Destination::speaker(&speaker);
                    list.push(json!({ "key": to.key(), "name": speaker.name, "kind": speaker.best().label() }));
                }
            }
            let (state, error) = match speakers {
                _ if unplugged => ("unplugged", Some(UNPLUGGED.to_owned())),
                RemoteState::Idle => ("", None),
                RemoteState::Connecting => ("connecting", None),
                RemoteState::Playing => ("playing", None),
                RemoteState::Failed(why) => ("failed", Some(why)),
            };
            json!({ "search": search, "current": output, "state": state, "error": error, "list": list, "remote": remote })
        }
    }

    /// `search` (bool), `output` (a key from the list) or `remote` (bool). False: that isn't an output.
    pub(super) fn outputs_post(&mut self, body: &Value) -> bool {
        if body["output"].as_str().is_some_and(|key| !is_output(key)) {
            return false;
        }
        if let Some(on) = body["search"].as_bool() {
            self.devices.saved.search = on;
            destination::set_allowed(on);
            if on {
                destination::discover();
            } else {
                destination::stop_looking();
                if Destination::parse(&self.devices.saved.output).is_remote() {
                    self.devices.saved.output.clear();
                    self.audio.send(AudioCmd::SetDestination(Destination::default()));
                }
            }
        }
        if let Some(key) = body["output"].as_str() {
            let to = Destination::parse(key);
            self.devices.saved.output = to.key();
            self.aim(to);
        }
        if let Some(on) = body["remote"].as_bool() {
            self.devices.saved.remote = on;
            self.remote_switch();
        }
        write(&self.dir.join("web_devices.json"), &self.devices.saved);
        true
    }

    /// Does what remote clients asked, and tells them what plays now.
    pub(super) fn remote_tick(&mut self) {
        if !self.devices.remote.is_running() {
            return;
        }
        for (cmd, back) in self.devices.remote.drain() {
            // shortcut: a Stream Deck can't list or fill playlists here; the dashboard does that.
            const NO_LISTS: Option<&str> = Some("playlist access is disabled");
            match &cmd {
                Cmd::GetPlaylists => back.send(crate::remote::playlists_json(&[], NO_LISTS)),
                Cmd::AddToPlaylist { playlist_id, video_id } => {
                    back.send(crate::remote::playlist_result_json(crate::remote::PlaylistStatus::Error, playlist_id, video_id.as_deref().unwrap_or_default(), NO_LISTS));
                }
                _ => self.remote_cmd(cmd),
            }
        }
        let current = (!self.queue.items.is_empty()).then_some(self.queue.at);
        let up_next = self.devices.remote.up_next(self.queue.items.iter(), current);
        let track = self.queue.current();
        let rating = track.and_then(|t| self.devices.liked.get(&super::rate_id(&t.id)).copied()).flatten();
        self.devices.remote.publish(Snapshot {
            id: track.map(|t| t.id.clone()),
            index: current,
            title: track.map(|t| t.title.clone()).unwrap_or_default(),
            artist: track.map(Track::artist_line).unwrap_or_default(),
            album: track.and_then(|t| t.album.as_ref().map(|a| a.name.clone())),
            cover_url: track.and_then(crate::backend::art_url),
            playing: !self.paused && track.is_some(),
            liked: rating == Some(true),
            disliked: rating == Some(false),
            repeat: match self.queue.repeat {
                Repeat::Off => RepeatMode::Off,
                Repeat::All => RepeatMode::All,
                Repeat::One => RepeatMode::One,
            },
            // Shuffling here reorders what's to come once; there is no mode to show.
            shuffle: false,
            volume: (self.audio.volume() * 100.0).round() / 100.0,
            position: self.position().as_secs(),
            duration: self.audio.status.duration().map_or(0, |d| d.as_secs()),
            up_next,
        });
    }

    fn remote_cmd(&mut self, cmd: Cmd) {
        self.dirty = true;
        let guest = self.jam.guest();
        // A jam guest's buttons ask the host, as the page's do.
        let ask = |player: &mut Self, path: &str, body: Value| {
            if let Err(why) = player.guest_request(path, &body) {
                log::info!("remote: {why}");
            }
        };
        // Only the song still at that place, when the client named one.
        let there = |player: &Self, index: usize, id: &Option<String>| player.queue.items.get(index).is_some_and(|t| id.as_ref().is_none_or(|id| *id == t.id));
        match cmd {
            Cmd::VolumeUp => self.audio.set_volume((self.audio.volume() + self.volume_step()).min(1.0)),
            Cmd::VolumeDown => self.audio.set_volume((self.audio.volume() - self.volume_step()).max(0.0)),
            Cmd::SetVolume(v) => self.audio.set_volume(v.clamp(0.0, 1.0)),
            Cmd::Toggle if guest => ask(self, if self.paused { "/api/resume" } else { "/api/pause" }, json!({})),
            Cmd::Toggle if self.paused => self.resume(),
            Cmd::Toggle => self.pause(),
            Cmd::Next if guest => ask(self, "/api/next", json!({})),
            Cmd::Next => self.skip(),
            Cmd::Prev if guest => ask(self, "/api/prev", json!({})),
            Cmd::Prev => self.previous(),
            Cmd::Seek(at) if guest => ask(self, "/api/seek", json!({ "position": at.as_secs_f64() })),
            Cmd::Seek(at) => {
                let length = Duration::from_millis(self.audio.status.duration_ms.load(std::sync::atomic::Ordering::Relaxed));
                self.seek(at.min(length.saturating_sub(Duration::from_secs(1))).as_secs_f64());
            }
            Cmd::Like(want) => self.remote_rate(want, true),
            Cmd::Dislike(want) => self.remote_rate(want, false),
            Cmd::Shuffle if !guest => self.shuffle(),
            Cmd::Repeat(mode) if !guest => {
                self.queue.repeat = match mode {
                    Some(RepeatMode::Off) => Repeat::Off,
                    Some(RepeatMode::All) => Repeat::All,
                    Some(RepeatMode::One) => Repeat::One,
                    None => match self.queue.repeat {
                        Repeat::Off => Repeat::All,
                        Repeat::All => Repeat::One,
                        Repeat::One => Repeat::Off,
                    },
                };
            }
            Cmd::Jump { index, id } if !guest && there(self, index, &id) => {
                self.queue.jump(index);
                self.start_anew();
            }
            Cmd::Remove { index, id } if !guest && index != self.queue.at && there(self, index, &id) => {
                self.queue.remove(index);
            }
            Cmd::Move { from, to, id } if !guest && there(self, from, &id) => {
                self.queue.shift(from, to);
            }
            Cmd::Enqueue { id, next } => {
                let link = Link::Song { id, list: None, start: None };
                self.backend.request(Req::Link { link, to: if next { LinkUse::PlayNext } else { LinkUse::Queue } });
            }
            _ => log::info!("remote: not done in this state"),
        }
    }

    fn remote_rate(&mut self, want: Option<bool>, like: bool) {
        let Some(id) = self.queue.current().map(|t| super::rate_id(&t.id)) else { return };
        if !self.backend.signed_in_now() {
            return;
        }
        let on = self.devices.liked.get(&id) == Some(&Some(like));
        let want = want.unwrap_or(!on);
        if want == on {
            return;
        }
        self.devices.liked.insert(id.clone(), want.then_some(like));
        self.backend.request(match (want, like) {
            (true, true) => Req::Like { video_id: id, like: true },
            (true, false) => Req::Dislike { video_id: id, skip_generation: None },
            (false, _) => Req::RemoveRating { video_id: id, was_disliked: !like },
        });
    }

    /// The song a remote client named has been looked up.
    pub(super) fn link_arrived(&mut self, to: LinkUse, found: Result<LinkTo, String>) {
        let track = match found {
            Ok(LinkTo::Song(track)) => track,
            Ok(_) => return,
            Err(e) => return log::warn!("remote: {e}"),
        };
        self.remember(&track);
        if self.jam.guest() {
            if let Err(why) = self.guest_request("/api/queue", &json!({ "id": track.id })) {
                log::info!("remote: {why}");
            }
            return;
        }
        let id = track.id.clone();
        let at = if to == LinkUse::PlayNext { (self.queue.at + 1).min(self.queue.items.len()) } else { self.queue.items.len() };
        self.queue.items.insert(at, track);
        if self.queue.items.len() == 1 {
            self.start_anew();
        }
        self.host_added(&[id]);
        self.dirty = true;
    }
}

fn word(rating: Option<bool>) -> &'static str {
    match rating {
        Some(true) => "like",
        Some(false) => "dislike",
        None => "none",
    }
}

/// "bcm2835 Headphones, bcm2835 Headphones" is one name said twice.
fn short(name: &str) -> String {
    match name.split_once(", ") {
        Some((a, b)) if a == b => a.to_owned(),
        _ => name.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hdmi_is_ready_with_a_screen_that_says_what_it_is() {
        let drm = std::env::temp_dir().join(format!("aeri-hdmi-{}", std::process::id()));
        let plug = drm.join("card0-HDMI-A-1");
        std::fs::create_dir_all(&plug).unwrap();
        let set = |status: &str, edid: &[u8]| {
            std::fs::write(plug.join("status"), status).unwrap();
            std::fs::write(plug.join("edid"), edid).unwrap();
            hdmi_ready(&drm)
        };
        assert!(!set("disconnected\n", b""));
        assert!(!set("connected\n", b""), "just plugged in");
        assert!(set("connected\n", &[0; 256]));
        assert!(!set("disconnected\n", &[0; 256]));
        std::fs::remove_dir_all(&drm).unwrap();
        assert!(!hdmi_ready(&drm));
    }

    #[test]
    fn a_slow_list_of_cards_gives_way_to_the_last_one() {
        static CARDS: Cards = Cards { last: Mutex::new(Vec::new()), listing: AtomicBool::new(false) };
        let named = |name: &str| vec![OutputDevice { id: String::new(), name: name.into() }];
        assert_eq!(CARDS.get(Duration::from_secs(9), move || named("one"))[0].name, "one");
        let slow = move || {
            std::thread::sleep(Duration::from_millis(400));
            named("two")
        };
        let start = Instant::now();
        assert_eq!(CARDS.get(Duration::from_millis(50), slow)[0].name, "one");
        assert!(start.elapsed() < Duration::from_millis(350));
        // The same listing answers whoever asks meanwhile.
        assert_eq!(CARDS.get(Duration::from_secs(9), || unreachable!())[0].name, "two");
    }

    #[test]
    fn only_names_from_the_list_are_outputs() {
        for key in ["", PI_HDMI, "alsa:hw:CARD=Headphones,DEV=0", "alsa:sysdefault:CARD=XI1", "alsa:front:CARD=PCH,DEV=0", "alsa:pipewire", "remote:airplay:AA:BB"] {
            assert!(is_output(key), "{key}");
        }
        for key in ["alsa:file:/home/pi/x,raw", "alsa:tee:hw,'|reboot',raw", "alsa:hw:CARD=x\"; }; sessioncontrol = {", "alsa:{ type file }", "alsa:default", "hw:0"] {
            assert!(!is_output(key), "{key}");
        }
    }

    #[test]
    fn a_short_drop_of_hdmi_is_let_pass() {
        let start = Instant::now();
        let at = |s: u64| start + Duration::from_secs(s);
        let mut hdmi = Hdmi { ready: true, away: None };
        // The TV changes its input.
        assert!(!hdmi.look(false, at(0)) && !hdmi.look(false, at(4)) && !hdmi.look(true, at(5)));
        assert!(!hdmi.look(false, at(10)) && hdmi.ready);
        // Unplugged: told once.
        assert!(hdmi.look(false, at(16)) && !hdmi.ready && !hdmi.look(false, at(17)));
        // Plugged in again: at once, and told once.
        assert!(hdmi.look(true, at(60)) && hdmi.ready && !hdmi.look(true, at(61)));
        // Started without a screen.
        let mut none = Hdmi { ready: false, away: None };
        assert!(!none.look(false, at(0)) && !none.look(false, at(100)) && none.look(true, at(101)));
    }
}
