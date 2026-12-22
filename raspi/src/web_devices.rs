//! Where the sound goes (the Pi's own outputs, AirPlay and Chromecast speakers) and
//! remote control for programs like a Stream Deck (src/remote.rs).

use std::collections::HashMap;
use std::path::Path;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::play_queue::Repeat;
use super::web_api::{read, write};
use super::Player;
use crate::audio::{AudioCmd, RemoteState};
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
}

impl State {
    pub fn load(dir: &Path, wake: std::sync::Arc<dyn Fn() + Send + Sync>) -> Self {
        Self { saved: read(&dir.join("web_devices.json")).unwrap_or_default(), remote: Remote::new(), liked: HashMap::new(), asked: String::new(), wake }
    }
}

fn is_hdmi(output: &str) -> bool {
    output.starts_with("alsa:") && output.to_ascii_lowercase().contains("hdmi")
}

/// Whether a screen on HDMI has told the Pi about itself (its EDID). Without that ALSA
/// can't open the HDMI output.
fn hdmi_screen() -> bool {
    let Ok(connectors) = std::fs::read_dir("/sys/class/drm") else { return false };
    connectors.flatten().filter(|c| c.file_name().to_string_lossy().contains("HDMI")).any(|c| std::fs::read(c.path().join("edid")).is_ok_and(|edid| !edid.is_empty()))
}

impl Player {
    /// Applies what was saved.
    pub(super) fn devices_start(&mut self) {
        let saved = &self.devices.saved;
        destination::set_allowed(saved.search);
        if saved.search {
            destination::discover();
        }
        let to = Destination::parse(&saved.output);
        let silent_hdmi = is_hdmi(&saved.output) && !hdmi_screen();
        if to != Destination::default() && (saved.search || !to.is_remote()) && !silent_hdmi {
            self.audio.send(AudioCmd::SetDestination(to));
        }
        self.remote_switch();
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

    pub(super) fn outputs(&self) -> Value {
        let saved = &self.devices.saved;
        let picked = Destination::parse(&saved.output);
        let mut list = vec![json!({ "key": "", "name": "Default output", "kind": "local" })];
        for card in crate::audio::output_devices(match &picked {
            Destination::Local(card) => card.as_deref(),
            _ => None,
        }) {
            // Without a screen that says it takes sound, HDMI only fails: leave it out.
            if !is_hdmi(&card.id) || hdmi_screen() {
                // The direct device skips ALSA's plug layer: the bit-perfect one. A picked
                // hw device replaces its sysdefault above, so list both from the card name.
                let name = short(card.name.trim_end_matches(" (direct)"));
                let direct = card.id.strip_prefix("alsa:hw:CARD=").and_then(|r| r.strip_suffix(",DEV=0"));
                if let Some(rest) = direct.or_else(|| card.id.strip_prefix("alsa:sysdefault:CARD=")) {
                    // A USB card behind ALSA's mixer (dmix) fails to open on some DACs and leaves the
                    // player stuck: only the built-in jack keeps both, a USB card is listed direct.
                    if rest == "Headphones" {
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
        if saved.search {
            for speaker in destination::receivers() {
                let to = Destination::speaker(&speaker);
                list.push(json!({ "key": to.key(), "name": speaker.name, "kind": speaker.best().label() }));
            }
        }
        let (state, error) = match self.audio.remote_state() {
            RemoteState::Idle => ("", None),
            RemoteState::Connecting => ("connecting", None),
            RemoteState::Playing => ("playing", None),
            RemoteState::Failed(why) => ("failed", Some(why)),
        };
        json!({ "search": saved.search, "current": saved.output, "state": state, "error": error, "list": list, "remote": saved.remote })
    }

    /// `search` (bool), `output` (a key from the list) or `remote` (bool).
    pub(super) fn outputs_post(&mut self, body: &Value) {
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
            self.audio.send(AudioCmd::SetDestination(to));
        }
        if let Some(on) = body["remote"].as_bool() {
            self.devices.saved.remote = on;
            self.remote_switch();
        }
        write(&self.dir.join("web_devices.json"), &self.devices.saved);
    }

    /// Does what remote clients asked, and tells them what plays now.
    pub(super) fn remote_tick(&mut self) {
        if !self.devices.remote.is_running() {
            return;
        }
        for cmd in self.devices.remote.drain() {
            self.remote_cmd(cmd);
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
            position: self.audio.status.position().as_secs(),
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
            Cmd::Move { from, to, id } if !guest && there(self, from, &id) && to < self.queue.items.len() => {
                let playing = self.queue.at;
                let track = self.queue.items.remove(from);
                self.queue.items.insert(to, track);
                self.queue.at = super::play_queue::moved(playing, from, to);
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
        self.host_added(&id);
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
