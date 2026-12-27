//! Aeri Link on the player without a screen: Aeri on a phone on the same network pairs with a
//! code from the web page, sees what plays, controls it, and moves the music either way. The
//! protocol is the desktop's own (src/aerilink.rs); what ui/aerilink.rs does with it is done
//! here. Off until switched on. Keeping the equalizer, hidden songs and sources the same on
//! both, and controlling the phone from here, are not done: those messages go unanswered.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use serde_json::{Map, Value, json};
use tiny_http::Request;

use super::{Player, Repeat, rate_id, reply};
use crate::aerilink::{Ask, Cmd, CodeNow, Event, Give, Ledger, Link, State as Told};
use crate::audio::AudioCmd;
use crate::backend::Req;
use crate::model::Track;
use crate::remote::RepeatMode;

/// How much of the queue a phone is told: this many songs before the current one, and after.
const BEFORE: usize = 50;
const AFTER: usize = 500;
/// How much of a message the songs in it may take (bytes), as the desktop has it.
const ROOM: usize = crate::aerilink::LARGE - 64 * 1024;
/// This far (ms) from where playing on would have brought it, the position was moved.
const MOVED: u64 = 1000;

pub struct State {
    link: Link,
    on: bool,
    wake: Arc<dyn Fn() + Send + Sync>,
    /// Each connected phone, by its connection, with the number of its last command done.
    phones: Vec<(u64, u64)>,
    /// What the phones were told last: everything but the position, the position, and when.
    told: Option<(Map<String, Value>, u64, Instant)>,
}

impl State {
    pub fn load(dir: &std::path::Path, wake: Arc<dyn Fn() + Send + Sync>) -> Self {
        Self { link: Link::default(), on: dir.join("aeri_link_on").exists(), wake, phones: Vec::new(), told: None }
    }
}

fn repeat_name(repeat: Repeat) -> &'static str {
    match repeat {
        Repeat::Off => "off",
        Repeat::All => "all",
        Repeat::One => "one",
    }
}

fn repeat_from(mode: RepeatMode) -> Repeat {
    match mode {
        RepeatMode::Off => Repeat::Off,
        RepeatMode::All => Repeat::All,
        RepeatMode::One => Repeat::One,
    }
}

/// The songs of `part` as a phone is sent them, up to where they'd be too much for a message.
fn songs<'a>(part: impl Iterator<Item = &'a Track>) -> Vec<Value> {
    let mut room = ROOM;
    part.map_while(|t| {
        let song = serde_json::to_value(t).ok()?;
        room = room.checked_sub(song.to_string().len() + 1)?;
        Some(song)
    })
    .collect()
}

/// The part of a queue of `len` songs a phone is told, around the one at `at`.
fn around(len: usize, at: usize) -> std::ops::Range<usize> {
    at.saturating_sub(BEFORE).min(len)..at.saturating_add(AFTER + 1).min(len)
}

impl Player {
    fn queue_number(&self) -> u64 {
        let mut h = DefaultHasher::new();
        for t in &self.queue.items {
            t.id.hash(&mut h);
        }
        if self.queue.items.len() > BEFORE + AFTER {
            (self.queue.at / 100).hash(&mut h);
        }
        // As many bits as any JSON reader keeps.
        h.finish() >> 11
    }

    /// Runs Aeri Link while it's switched on, does what the phones asked, and tells them what changed.
    pub(super) fn link_tick(&mut self) {
        if !self.remote_link.on {
            if self.remote_link.link.is_running() {
                self.remote_link.link.stop();
                (self.remote_link.phones, self.remote_link.told) = (Vec::new(), None);
            }
            return;
        }
        if !self.remote_link.link.is_running() {
            let mut ledger = Ledger::load(&self.dir);
            // A new one's id is kept from the start: phones know this player by it.
            ledger.save(&self.dir);
            let (wake, status) = (self.remote_link.wake.clone(), self.audio.status.clone());
            let position = move || status.playing.load(Ordering::Relaxed).then(|| status.position().as_millis() as u64);
            self.remote_link.link.start(self.dir.clone(), ledger.id.clone(), move || wake(), position);
        }
        let mut due = false;
        for event in self.remote_link.link.drain() {
            match event {
                Event::Paired { name } => log::info!("link: paired with {name}"),
                Event::NotForgotten { name } => log::warn!("link: {name} couldn't be forgotten for good"),
                Event::Closed { serial } => self.remote_link.phones.retain(|(s, _)| *s != serial),
                Event::Open { serial, .. } if self.remote_link.link.is_open(serial) => {
                    self.remote_link.phones.push((serial, 0));
                    due = true;
                }
                Event::Asked { serial, ask, room: _room } if self.remote_link.link.is_open(serial) => due |= self.link_asked(serial, ask),
                Event::Open { .. } | Event::Asked { .. } => {}
            }
        }
        self.link_tell(due);
    }

    /// Whether the phones are to be told again.
    fn link_asked(&mut self, serial: u64, ask: Ask) -> bool {
        let (n, done) = match ask {
            // The music moved to the phone.
            Ask::Cmd { n, cmd: Cmd::Pause { moved: true } } => {
                self.pause();
                (n, Ok(None))
            }
            Ask::Cmd { n, cmd } => (n, self.link_cmd(cmd).map(|()| None)),
            Ask::Give { n, give } => (n, self.link_take_over(*give).map(|()| None)),
            Ask::Take { n } => (n, self.link_give(n).map(Some)),
            Ask::Bad { n } => (n, Err("bad")),
            Ask::Queue => {
                let part = around(self.queue.items.len(), self.queue.at);
                let message = json!({ "t": "queue", "queue": self.queue_number(), "first": part.start, "items": songs(self.queue.items[part].iter()) });
                self.remote_link.link.send(serial, &message);
                return false;
            }
            _ => return false,
        };
        let answer = match done {
            Ok(Some(give)) => give,
            Ok(None) => json!({ "t": "ok", "n": n }),
            Err(code) => json!({ "t": "no", "n": n, "code": code }),
        };
        self.remote_link.link.send(serial, &answer);
        if let Some((_, done)) = self.remote_link.phones.iter_mut().find(|(s, _)| *s == serial) {
            *done = (*done).max(n);
        }
        self.dirty = true;
        true
    }

    fn link_cmd(&mut self, cmd: Cmd) -> Result<(), &'static str> {
        // In someone else's jam the host says what plays.
        if self.jam.guest() && !matches!(cmd, Cmd::Volume(_) | Cmd::Like(_) | Cmd::Dislike(_)) {
            return Err("jam");
        }
        let there = |player: &Player, index: usize, id: &str| player.queue.items.get(index).is_some_and(|t| t.id == id);
        match cmd {
            Cmd::Play => self.resume(),
            Cmd::Pause { .. } => self.pause(),
            Cmd::Next => self.skip(),
            Cmd::Prev => self.previous(),
            Cmd::Shuffle => self.shuffle(),
            Cmd::Repeat(mode) => self.queue.repeat = repeat_from(mode),
            Cmd::Volume(v) => self.audio.set_volume(v.clamp(0.0, 1.0)),
            Cmd::Seek(at) => {
                if !self.seek(at.as_secs_f64()) {
                    return Err("empty");
                }
            }
            Cmd::Like(on) => self.link_rate(on, true)?,
            Cmd::Dislike(on) => self.link_rate(on, false)?,
            Cmd::Jump { index, id } => {
                if !there(self, index, &id) {
                    return Err("moved");
                }
                if self.queue.at != index && self.queue.jump(index) {
                    self.start_anew();
                }
            }
            Cmd::Remove { index, id } => {
                if !there(self, index, &id) || self.queue.at == index || !self.queue.remove(index) {
                    return Err("moved");
                }
            }
            Cmd::Move { from, to, id } => {
                if !there(self, from, &id) || !self.queue.shift(from, to) {
                    return Err("moved");
                }
            }
            Cmd::Add { track, next } => {
                self.remember(&track);
                let (id, end) = (track.id.clone(), self.queue.items.len());
                let at = if next { (self.queue.at + 1).min(end) } else { end };
                self.queue.items.insert(at, *track);
                if end == 0 {
                    self.queue.jump(0);
                    self.start_anew();
                }
                self.host_added(&[id]);
            }
        }
        Ok(())
    }

    fn link_rate(&mut self, on: bool, like: bool) -> Result<(), &'static str> {
        let id = self.queue.current().map(|t| rate_id(&t.id)).ok_or("empty")?;
        if !self.backend.signed_in_now() || id.starts_with("local-") {
            return Err("empty");
        }
        let had = self.devices.liked.get(&id).copied().flatten();
        if (had == Some(like)) == on {
            return Ok(());
        }
        self.devices.liked.insert(id.clone(), on.then_some(like));
        self.backend.request(match (on, like) {
            (true, true) => Req::Like { video_id: id, like: true },
            (true, false) => Req::Dislike { video_id: id, skip_generation: None },
            (false, _) => Req::RemoveRating { video_id: id, was_disliked: !like },
        });
        Ok(())
    }

    /// Play here what the phone was playing, from where it was.
    fn link_take_over(&mut self, give: Give) -> Result<(), &'static str> {
        if self.jam.open() {
            return Err("jam");
        }
        if give.items.is_empty() {
            return Err("empty");
        }
        log::info!("link: taking over a queue of {} songs", give.items.len());
        for track in &give.items {
            self.remember(track);
        }
        self.queue.items = give.items;
        self.queue.jump(give.index);
        self.queue.repeat = repeat_from(give.repeat);
        self.note_asked(&[]);
        self.radio = None;
        self.reopened = false;
        self.start(give.pos);
        if !give.playing {
            self.pause();
        }
        Ok(())
    }

    /// The queue for a phone to play on from here, in answer to its number `n`.
    fn link_give(&mut self, n: u64) -> Result<Value, &'static str> {
        if self.jam.open() {
            return Err("jam");
        }
        // Files of My files stay here: a phone has no way to them.
        let at = self.queue.current().filter(|t| !t.id.starts_with("local-")).map(|_| self.queue.at).ok_or("empty")?;
        let part = &self.queue.items[around(self.queue.items.len(), at)];
        let first = around(self.queue.items.len(), at).start;
        let index = part[..at - first].iter().filter(|t| !t.id.starts_with("local-")).count();
        let items = songs(part.iter().filter(|t| !t.id.starts_with("local-")));
        if index >= items.len() {
            return Err("empty");
        }
        Ok(json!({
            "t": "give",
            "re": n,
            "index": index,
            "pos": self.position().as_millis() as u64,
            "playing": !self.paused,
            "repeat": repeat_name(self.queue.repeat),
            "items": items,
        }))
    }

    fn link_tell(&mut self, due: bool) {
        if self.remote_link.phones.is_empty() {
            self.remote_link.told = None;
            return;
        }
        let playing = !self.paused && !self.loading && self.queue.current().is_some();
        let speed = (f64::from(self.audio.status.speed()) * 1000.0).round() / 1000.0;
        let track = self.queue.current();
        let rating = self.rating();
        let Value::Object(mut body) = json!({
            "track": track,
            "index": self.queue.at,
            "count": self.queue.items.len(),
            "playing": playing,
            "loading": self.loading,
            "dur": self.audio.status.duration().map(|d| d.as_millis() as u64).or(track.and_then(|t| t.duration).map(|s| u64::from(s) * 1000)).unwrap_or(0),
            "liked": rating == Some("like"),
            "disliked": rating == Some("dislike"),
            "repeat": repeat_name(self.queue.repeat),
            "shuffle": false,
            "volume": (f64::from(self.audio.volume()) * 100.0).round() / 100.0,
            "jam": if self.jam.guest() { Some("guest") } else { self.jam.open().then_some("host") },
            "queue": self.queue_number(),
        }) else {
            return;
        };
        if speed != 1.0 {
            body.insert("speed".into(), speed.into());
        }
        let pos = self.position().as_millis() as u64;
        let known = self.remote_link.told.as_ref().is_some_and(|(old, was, at)| {
            let expected = if playing { was + (at.elapsed().as_secs_f64() * speed * 1000.0) as u64 } else { *was };
            *old == body && pos.abs_diff(expected) < MOVED
        });
        if !due && known {
            return;
        }
        self.remote_link.told = Some((body.clone(), pos, Instant::now()));
        body.insert("pos".into(), pos.into());
        self.remote_link.link.publish(Told { body: Arc::new(body), handled: self.remote_link.phones.clone() });
    }

    fn link_body(&self) -> Value {
        let link = &self.remote_link.link;
        let (code, left) = match link.code() {
            Some(CodeNow::Good { digits, left }) => (Some(digits), left),
            _ => (None, Duration::ZERO),
        };
        let phones: Vec<Value> = link.phones().iter().map(|p| json!({ "id": p.id, "name": p.name, "here": p.here.is_some() })).collect();
        json!({ "on": self.remote_link.on, "code": code, "left": left.as_secs(), "phones": phones, "address": link.reached_at() })
    }

    /// `GET /api/link`, and with a body the page's changes: `on`, `pair`, `forget`.
    pub(super) fn link_api(&mut self, request: Request, body: Option<&Value>) {
        if let Some(body) = body {
            if let Some(on) = body["on"].as_bool() {
                let file = self.dir.join("aeri_link_on");
                let kept = if on { std::fs::write(&file, b"") } else { std::fs::remove_file(&file).or_else(|e| if e.kind() == std::io::ErrorKind::NotFound { Ok(()) } else { Err(e) }) };
                if let Err(e) = kept {
                    return reply(request, 500, &json!({ "error": format!("That couldn't be saved: {e}") }));
                }
                self.remote_link.on = on;
                self.link_tick();
            }
            if body["pair"] == true {
                self.remote_link.link.new_code();
            } else if body["pair"] == false {
                self.remote_link.link.drop_code();
            }
            if let Some(id) = body["forget"].as_str() {
                self.remote_link.link.forget(id);
            }
        }
        reply(request, 200, &self.link_body());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_phone_is_told_the_part_of_the_queue_around_the_song() {
        assert_eq!(around(10, 3), 0..10);
        assert_eq!(around(2000, 1000), 950..1501);
        assert_eq!(around(0, 0), 0..0);
    }
}
