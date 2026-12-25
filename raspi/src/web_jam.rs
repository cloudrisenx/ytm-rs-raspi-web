//! Listen together without a screen: the room of jam.rs, hosted or joined as ui/jam.rs
//! does. No crossfade.

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::audio::AudioCmd;
use crate::jam::{Cmd, Event, GuestCap, Jam, Member, RoomState, Tick};
use std::sync::atomic::Ordering;

use super::Player;

/// Tighter than ui/jam.rs's 350 ms and 15 s: the Pi's output delay moves, so it corrects sooner and
/// as host sends the position more often.
const MAX_DRIFT: Duration = Duration::from_millis(150);
const TICK_EVERY: Duration = Duration::from_secs(5);
const BEFORE: usize = 20;
const AFTER: usize = 100;
/// Between seeks toward the host, so one that lands late isn't chased every half second.
const SEEK_EVERY: Duration = Duration::from_secs(3);

#[derive(Default)]
pub struct Room {
    conn: Option<Jam>,
    created: bool,
    welcomed: bool,
    reconnecting: bool,
    you: String,
    host: String,
    members: Vec<Member>,
    /// Guests may control playback, and may add songs.
    control: bool,
    adding: bool,
    /// Host: a song a guest plays starts at once; how many each may have waiting; turns.
    play_now: bool,
    cap: GuestCap,
    by_listener: bool,
    error: Option<String>,
    notice: Option<String>,
    /// Who added which song (video id to member id and name): the host's own record,
    /// and as a guest the host's word.
    added: HashMap<String, (String, String)>,
    sent_sig: u64,
    sent: Option<(Tick, Instant)>,
    sent_from: usize,
    /// Guest: the host's last word, and the song loaded to follow it.
    last: Option<(Tick, Instant)>,
    loaded: Option<String>,
    load_started: Option<Instant>,
    load_ms: u64,
    sought: Option<Instant>,
}

impl Room {
    pub fn open(&self) -> bool {
        self.conn.is_some()
    }

    pub fn is_host(&self) -> bool {
        self.conn.is_some() && if self.welcomed { self.host == self.you } else { self.created }
    }

    pub fn guest(&self) -> bool {
        self.conn.is_some() && !self.is_host()
    }

    /// Guest: the song ran out here before the host named the next one.
    pub fn ran_out(&mut self) {
        self.loaded = None;
    }

    /// The name of whoever added this song, shown beside it.
    pub fn added_by(&self, id: &str) -> Option<&str> {
        self.added.get(id).map(|(_, name)| name.as_str()).filter(|name| !name.is_empty())
    }

    pub fn state(&self) -> Value {
        match &self.conn {
            None => json!({ "error": self.error }),
            Some(conn) => json!({
                "code": conn.code,
                "link": crate::jam::share_link(&conn.code),
                "host": self.is_host(),
                "connecting": !self.welcomed || self.reconnecting,
                "members": self.members.iter().map(|m| json!({ "name": m.name, "host": m.id == self.host, "you": m.id == self.you })).collect::<Vec<_>>(),
                "control": self.control,
                "adding": self.adding,
                "play_now": self.play_now,
                "cap": self.cap.limit(),
                "by_listener": self.by_listener,
                "notice": self.notice,
            }),
        }
    }
}

impl Player {
    pub(crate) fn jam_open(&mut self, code: String, create: bool, name: &str) {
        self.jam_leave();
        self.library.list = None;
        let name: String = name.trim().chars().take(40).collect();
        let name = if name.is_empty() { "Raspberry Pi".to_owned() } else { name };
        self.radio = None;
        self.jam = Room { created: create, adding: true, load_ms: 800, conn: Some(Jam::start(&self.backend, code, create, name)), ..Default::default() };
        self.jam_yt_only();
    }

    /// The host's leaving ends the room. What plays here carries on.
    pub(crate) fn jam_leave(&mut self) {
        if self.jam.is_host()
            && let Some(conn) = &self.jam.conn
        {
            conn.end();
        }
        self.jam = Room::default();
    }

    /// The host's switches; what `body` doesn't name stays.
    pub(crate) fn jam_control(&mut self, body: &Value) {
        if !self.jam.is_host() {
            return;
        }
        let room = &mut self.jam;
        let switch = |key: &str, now: bool| body[key].as_bool().unwrap_or(now);
        (room.control, room.adding) = (switch("control", room.control), switch("adding", room.adding));
        (room.play_now, room.by_listener) = (switch("play_now", room.play_now), switch("by_listener", room.by_listener));
        if let Some(cap) = body["cap"].as_u64() {
            // 0: no limit.
            room.cap = if cap == 0 { GuestCap::UNLIMITED } else { GuestCap::songs(cap.min(100) as u32) };
        }
        if let Some(conn) = &room.conn {
            conn.set_control(room.control, room.adding);
        }
        self.reorder();
    }

    /// Host: the songs the host queued have their turn too.
    pub(crate) fn host_added(&mut self, ids: &[String]) {
        if self.jam.is_host() && !self.jam.you.is_empty() {
            self.jam.added.extend(ids.iter().map(|id| (id.clone(), (self.jam.you.clone(), String::new()))));
            self.reorder();
        }
    }

    /// By listener: the songs to come take turns.
    fn reorder(&mut self) {
        let from = self.queue.at + 1;
        if !self.jam.is_host() || !self.jam.by_listener || from >= self.queue.items.len() {
            return;
        }
        let owner = |id: &str| self.jam.added.get(id).map(|(owner, _)| owner.as_str());
        let owners: Vec<Option<&str>> = self.queue.items[from..].iter().map(|t| owner(&t.id)).collect();
        let listeners: Vec<&str> = self.jam.members.iter().map(|m| m.id.as_str()).collect();
        let order = turns(&owners, &listeners, self.queue.current().and_then(|t| owner(&t.id)));
        let mut rest: Vec<Option<_>> = self.queue.items.drain(from..).map(Some).collect();
        self.queue.items.extend(order.into_iter().filter_map(|i| rest[i].take()));
    }

    /// Handle what arrived, then (host) send changes or (guest) catch up.
    pub(crate) fn jam_tick(&mut self) {
        let Some(conn) = &self.jam.conn else { return };
        let events: Vec<Event> = std::iter::from_fn(|| conn.try_recv()).collect();
        for event in events {
            self.jam_event(event);
        }
        if !self.jam.welcomed || self.jam.reconnecting {
            return;
        }
        if self.jam.is_host() {
            self.host_send();
        } else if self.jam.load_started.is_some() && !self.loading && !self.paused {
            // The song started for the room just began: learn how long that took.
            let took = self.jam.load_started.take().map_or(0, |t| t.elapsed().as_millis() as u64);
            self.jam.load_ms = u64::midpoint(self.jam.load_ms, took.min(8000)).max(200);
            self.sync();
        }
    }

    fn jam_event(&mut self, event: Event) {
        let room = &mut self.jam;
        match event {
            Event::Welcome { you, host, control, queue, members } => {
                (room.welcomed, room.reconnecting, room.sent_sig) = (true, false, 0);
                (room.you, room.host, room.members) = (you, host, members);
                (room.control, room.adding) = (control, queue);
            }
            Event::Members { host, members } => {
                if room.you != room.host && host == room.you {
                    room.sent_sig = 0;
                }
                (room.host, room.members) = (host, members);
            }
            Event::Control { on, queue } => (room.control, room.adding) = (on, queue),
            Event::State(state, at) if !room.is_host() => self.apply_state(state, at),
            Event::Tick(tick, at) if !room.is_host() => {
                room.last = Some((tick, at));
                self.sync();
            }
            Event::State(..) | Event::Tick(..) => {}
            Event::Req { from, name, cmd } => self.host_request(from, name, cmd),
            Event::Notice(message) => room.notice = Some(message),
            Event::Reconnecting => room.reconnecting = true,
            Event::Closed(message) => self.jam = Room { error: Some(message), ..Default::default() },
        }
    }

    // -------------------------------------------------------------------- host

    fn host_send(&mut self) {
        let from = self.queue.at.saturating_sub(BEFORE);
        let to = (self.queue.at + AFTER).min(self.queue.items.len()).max(from);
        let rows = self.queue.items.get(from..to).unwrap_or_default();
        let vid = self.queue.current().map(|t| t.id.clone()).unwrap_or_default();
        let cap = self.jam.cap;
        // The room's clock is what is heard: the Pi's speakers run its buffer behind.
        let position = if self.loading || self.ended { self.from } else { self.audio.status.position().saturating_sub(self.audio.status.lyric_latency()) };
        let playing = !self.paused && !self.queue.items.is_empty();
        let tick = Tick { vid, pos: position.as_millis() as u64, playing };
        let mut hash = std::collections::hash_map::DefaultHasher::new();
        for track in rows {
            track.id.hash(&mut hash);
        }
        (self.queue.at - from, &tick.vid, playing, self.generation).hash(&mut hash);
        (cap, self.jam.play_now && self.jam.adding).hash(&mut hash);
        let sig = hash.finish() | 1;
        let now = Instant::now();
        let Some(conn) = &self.jam.conn else { return };
        if sig != self.jam.sent_sig {
            let ours = |id: &str| self.jam.added.get(id);
            conn.send_state(&RoomState {
                queue: rows.to_vec(),
                index: self.queue.at - from,
                by: rows.iter().filter_map(|t| Some((t.id.clone(), ours(&t.id)?.1.clone()))).collect(),
                owner: rows.iter().filter_map(|t| Some((t.id.clone(), ours(&t.id)?.0.clone()))).collect(),
                vid: tick.vid.clone(),
                pos: tick.pos,
                playing,
                guest_waiting: cap,
                play_now: self.jam.play_now && self.jam.adding,
                ..Default::default()
            });
            (self.jam.sent_sig, self.jam.sent_from, self.jam.sent) = (sig, from, Some((tick, now)));
            return;
        }
        // A song still loading has no real position yet: send once it plays.
        if self.loading {
            return;
        }
        let Some((sent, at)) = &self.jam.sent else { return };
        let jumped = (sent.position_at(*at).as_millis() as i64 - tick.pos as i64).abs() > 1500;
        if jumped || (playing && at.elapsed() >= TICK_EVERY) {
            // For finding out why the room hears the host early or late: what was taken off.
            log::info!("jam: tick at {} ms, output delay taken off {} ms", tick.pos, self.audio.status.lyric_latency().as_millis());
            conn.send_tick(&tick);
            self.jam.sent = Some((tick, now));
        }
    }

    fn host_request(&mut self, from: String, name: String, cmd: Cmd) {
        if !self.jam.is_host() {
            return;
        }
        match cmd {
            Cmd::Add { track } => self.guest_song(from, name, track, false, false),
            Cmd::Next { track, now } => self.guest_song(from, name, track, true, now),
            // The server only passes these on while guests may control playback.
            Cmd::Toggle if self.paused => self.resume(),
            Cmd::Toggle => self.pause(),
            Cmd::Skip => self.skip(),
            Cmd::Prev => self.previous(),
            Cmd::Seek { pos } => {
                self.seek(pos as f64 / 1000.0);
            }
            Cmd::Jump { index } => {
                if self.queue.jump(self.jam.sent_from.saturating_add(index)) {
                    self.start_anew();
                }
            }
        }
        self.dirty = true;
    }

    fn guest_song(&mut self, from: String, name: String, track: crate::model::Track, next: bool, now: bool) {
        let now = now && self.jam.play_now;
        let cap = self.jam.cap.limit().unwrap_or(u32::MAX) as usize;
        let upcoming = self.queue.items.iter().skip(self.queue.at + 1);
        let waiting = upcoming.filter(|t| self.jam.added.get(&t.id).is_some_and(|(owner, _)| *owner == from)).count();
        if !self.jam.adding || track.id.is_empty() || (!now && waiting >= cap) {
            return;
        }
        self.remember(&track);
        self.jam.added.insert(track.id.clone(), (from, name));
        if self.queue.items.is_empty() {
            self.queue.items.push(track);
            self.queue.jump(0);
            return self.start_anew();
        }
        let mut at = self.queue.at + 1;
        while !next && self.queue.items.get(at).is_some_and(|t| self.jam.added.contains_key(&t.id)) {
            at += 1;
        }
        let at = at.min(self.queue.items.len());
        self.queue.items.insert(at, track);
        if now && self.queue.jump(at) {
            return self.start_anew();
        }
        self.reorder();
    }

    // ------------------------------------------------------------------- guest

    fn apply_state(&mut self, state: RoomState, at: Instant) {
        for track in &state.queue {
            self.remember(track);
        }
        let tick = Tick { vid: state.vid, pos: state.pos, playing: state.playing };
        let owner = state.owner;
        self.jam.added = state.by.into_iter().map(|(id, name)| {
            let member = owner.get(&id).cloned().unwrap_or_default();
            (id, (member, name))
        }).collect();
        self.queue.items = state.queue;
        if !self.queue.jump(state.index.min(self.queue.items.len().saturating_sub(1))) {
            self.stop_at(Duration::ZERO);
            self.jam.last = None;
            return;
        }
        self.jam.last = Some((tick, at));
        self.sync();
    }

    /// Nothing sounds; the current song shows at `position`.
    pub(super) fn stop_at(&mut self, position: Duration) {
        self.playback.resume_at = None;
        self.generation += 1;
        self.audio.status.wanted_gen.store(self.generation, Ordering::Relaxed);
        self.audio.send(AudioCmd::Stop);
        (self.loading, self.paused, self.ended, self.from) = (false, true, true, position);
        self.audio.status.position_ms.store(position.as_millis() as u64, Ordering::Relaxed);
        let seconds = self.queue.current().and_then(|t| t.duration).unwrap_or(0);
        self.audio.status.duration_ms.store(u64::from(seconds) * 1000, Ordering::Relaxed);
        self.jam.loaded = None;
    }

    /// Get playback to where the host is.
    pub(super) fn sync(&mut self) {
        let Some((tick, at)) = self.jam.last.clone() else { return };
        if tick.vid.is_empty() {
            return;
        }
        // A tick can name a song before its state arrives: wait for the state then.
        if self.queue.current().is_none_or(|t| t.id != tick.vid) {
            let Some(found) = self.queue.items.iter().position(|t| t.id == tick.vid) else { return };
            self.queue.jump(found);
        }
        // Nothing to hear it on: it joins in again once there is (`devices_tick`).
        if self.devices.unplugged() {
            if !self.paused {
                self.stop_at(tick.position_at(at));
            }
            return;
        }
        // Playing: run its buffer ahead of the host, so it is heard in time with the host.
        let target = tick.position_at(at) + if tick.playing { self.audio.status.lyric_latency() } else { Duration::ZERO };
        if self.jam.loaded.as_deref() != Some(tick.vid.as_str()) {
            if !tick.playing {
                return self.stop_at(target);
            }
            self.reopened = false;
            // Opened a little ahead: by the time it starts, the host is there.
            self.start(target + Duration::from_millis(self.jam.load_ms));
            (self.jam.loaded, self.jam.load_started) = (Some(tick.vid), Some(Instant::now()));
            return;
        }
        if self.loading {
            return;
        }
        if tick.playing == self.paused {
            self.paused = !tick.playing;
            self.audio.send(if tick.playing { AudioCmd::Resume } else { AudioCmd::Pause });
        }
        let off = (self.audio.status.position_smooth().as_millis() as i64 - target.as_millis() as i64).unsigned_abs();
        if off > MAX_DRIFT.as_millis() as u64 && self.jam.sought.is_none_or(|t| t.elapsed() >= SEEK_EVERY) {
            self.jam.sought = Some(Instant::now());
            self.audio.send(if tick.playing { AudioCmd::SeekLive { pos: target, at: Instant::now() } } else { AudioCmd::Seek(target) });
        }
    }

    /// What a guest's button asks of the host. `Err`: why it isn't asked.
    pub(crate) fn guest_request(&mut self, path: &str, body: &Value) -> Result<(), &'static str> {
        let known = || body["id"].as_str().and_then(|id| self.known.get(id)).cloned().ok_or("Search for the song again.");
        let cmd = match path {
            // It shows as paused here only: asking the host would pause the room.
            "/api/resume" if self.devices.unplugged() => return Err(super::web_devices::UNPLUGGED),
            "/api/pause" if !self.paused => Cmd::Toggle,
            "/api/resume" if self.paused => Cmd::Toggle,
            "/api/pause" | "/api/resume" => return Ok(()),
            "/api/next" => Cmd::Skip,
            "/api/prev" => Cmd::Prev,
            "/api/seek" => Cmd::Seek { pos: (body["position"].as_f64().unwrap_or(0.0).max(0.0) * 1000.0) as u64 },
            "/api/play" => match body["index"].as_u64() {
                Some(index) if self.moved_on(index, &body["is"]) => return Err(super::MOVED_ON),
                Some(index) => Cmd::Jump { index: index as usize },
                None => Cmd::Next { track: known()?, now: true },
            },
            // A list, as one tapped in it: the song it starts from.
            "/api/play_list" => {
                let id = body["index"].as_u64().map_or(&Value::Null, |at| &body["ids"][at as usize]);
                Cmd::Next { track: id.as_str().and_then(|id| self.known.get(id)).cloned().ok_or("Search for the song again.")?, now: true }
            }
            "/api/queue" if body.get("ids").is_some() => return Err(crate::tr!("jam-add-one")),
            "/api/queue" => Cmd::Add { track: known()? },
            _ => return Err("Only the host can do that."),
        };
        if matches!(&cmd, Cmd::Add { track } | Cmd::Next { track, .. } if track.id.starts_with("local-")) {
            return Err(super::NO_FILES);
        }
        if cmd.is_control() && !self.jam.control {
            return Err("Only the host controls playback.");
        }
        if !cmd.is_control() && !self.jam.adding {
            return Err("The host turned adding songs off.");
        }
        if let Some(conn) = &self.jam.conn {
            self.jam.notice = None;
            conn.request(cmd);
        }
        Ok(())
    }
}

/// ui/jam.rs's `by_listener`: the order of the songs to come, one per listener in turn,
/// starting after whoever added the one playing. Songs no one added go last.
fn turns(owners: &[Option<&str>], listeners: &[&str], after: Option<&str>) -> Vec<usize> {
    let mut left: Vec<&str> = owners.iter().flatten().copied().chain(after).filter(|o| !listeners.contains(o)).collect();
    left.sort_unstable();
    left.dedup();
    let mut turns: Vec<&str> = listeners.to_vec();
    turns.extend(left);
    if let Some(p) = after.and_then(|a| turns.iter().position(|t| *t == a)) {
        turns.rotate_left(p + 1);
    }
    let mut songs = vec![std::collections::VecDeque::new(); turns.len()];
    let mut unowned = Vec::new();
    for (i, owner) in owners.iter().enumerate() {
        match owner.and_then(|o| turns.iter().position(|t| *t == o)) {
            Some(t) => songs[t].push_back(i),
            None => unowned.push(i),
        }
    }
    let mut out = Vec::with_capacity(owners.len());
    while out.len() + unowned.len() < owners.len() {
        out.extend(songs.iter_mut().filter_map(std::collections::VecDeque::pop_front));
    }
    out.extend(unowned);
    out
}
