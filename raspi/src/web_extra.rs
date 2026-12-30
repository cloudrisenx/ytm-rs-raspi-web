//! What the desktop app gained that the page asks for one at a time: radio chips, older listens,
//! a song's likes, upload date and waveform, Not interested and DNS-over-HTTPS.

use std::collections::{HashMap, HashSet};
use std::time::Instant;

use serde_json::{Value, json};
use tiny_http::{Method, Request};

use super::play_queue::add_place;
use super::web_api::song;
use super::{Player, Waiting, rate_id, reply};
use crate::backend::{Req, Resp};
use crate::dns;
use crate::model::{RadioChip, Target};

/// The most bars a waveform is drawn with.
const BARS: usize = 120;
/// The most songs whose bars are kept.
const KEPT: usize = 50;

#[derive(Default)]
pub struct State {
    /// The mixes the radio offers, the song it was asked from, and the chip on its way.
    chips: Vec<RadioChip>,
    seed: String,
    pub asked: Option<(u64, String)>,
    /// The songs the radio put in the queue: a chip replaces those to come.
    pub radio: HashSet<String>,
    /// The songs added by hand, for "Add to queue" to keep their order.
    pub added: HashSet<String>,
    /// Each Home card's "Not interested" token, by its target.
    pub tokens: HashMap<String, String>,
    /// The bars of the songs measured last: a Pi 2 takes long over one.
    waves: Vec<(String, Vec<f32>)>,
}

impl Player {
    /// The radio's answer has chips of its own, whatever was picked.
    pub(super) fn extra_chips(&mut self, seed: &str, chips: Vec<RadioChip>) {
        if !chips.is_empty() {
            (self.extra.chips, self.extra.seed) = (chips, seed.to_owned());
        }
    }

    /// The songs of the picked mix take the place of the radio's ones to come.
    pub(super) fn extra_mix(&mut self, mix: &str, tracks: Vec<crate::model::Track>) {
        if tracks.is_empty() {
            return;
        }
        let at = self.queue.at;
        let mut i = 0;
        let radio = &self.extra.radio;
        self.queue.items.retain(|t| {
            i += 1;
            i <= at + 1 || !radio.contains(&t.id)
        });
        for track in tracks {
            if !self.queue.items.iter().any(|t| t.id == track.id) {
                self.remember(&track);
                self.extra.radio.insert(track.id.clone());
                self.queue.items.push(track);
            }
        }
        for chip in &mut self.extra.chips {
            chip.selected = chip.mix == mix;
        }
        self.dirty = true;
    }

    /// Where "Add to queue" puts songs: the end (ahead of autoplay's), or, keeping their order, after those already added.
    pub(super) fn extra_add_at(&self) -> usize {
        let end = self.queue.items.len();
        if !self.settings.queue_in_order {
            // shortcut: which songs a radio added isn't kept over a restart; then the end is the place.
            return add_place(&self.queue.items, self.queue.at + 1, |t| self.extra.radio.contains(&t.id), |t| self.extra.added.contains(&t.id));
        }
        let mut at = (self.queue.at + 1).min(end);
        while at < end && self.extra.added.contains(&self.queue.items[at].id) {
            at += 1;
        }
        at
    }

    pub(super) fn extra_state(&self, state: &mut Value) {
        // Of a queue since replaced, they would mix from a song that isn't there.
        let shown = self.queue.items.iter().any(|t| t.id == self.extra.seed);
        state["chips"] = json!(self.extra.chips.iter().filter(|_| shown).map(|c| json!({ "title": c.title, "mix": c.mix, "selected": c.selected })).collect::<Vec<_>>());
    }

    pub(super) fn extra_handle(&mut self, request: Request, path: &str, query: &str, body: &Value) -> Option<Request> {
        let get = *request.method() == Method::Get;
        let param = |name: &str| url::form_urlencoded::parse(query.as_bytes()).find(|(k, _)| k == name).map(|(_, v)| v.into_owned()).unwrap_or_default();
        let text = |key: &str| body[key].as_str().unwrap_or_default().to_owned();
        match (path, get) {
            ("/api/history", true) if !param("more").is_empty() => {
                let token = param("more");
                self.wait(Waiting::MoreHistory(token.clone()), request, Req::HistoryMore(token));
            }
            ("/api/plays", true) => match self.known.get(&rate_id(&param("id"))).cloned().filter(|t| !t.id.starts_with("local-")) {
                Some(track) => self.wait(Waiting::Plays(track.id.clone()), request, Req::SongPlays(track)),
                None => reply(request, 200, &json!({})),
            },
            ("/api/likes" | "/api/uploaded", true) => {
                let id = rate_id(&param("id"));
                if id.is_empty() || id.starts_with("local-") {
                    reply(request, 200, &json!({}));
                } else if path == "/api/likes" {
                    self.wait(Waiting::Likes(id.clone()), request, Req::Heatmap { video_id: id });
                } else {
                    self.wait(Waiting::Uploaded(id.clone()), request, Req::UploadDate(id));
                }
            }
            // Measuring a lossless file takes so long on a 32-bit Pi that the sound breaks up.
            ("/api/wave", true) if cfg!(target_arch = "arm") && self.audio.status.stream_info(self.generation).is_some_and(|i| i.codec.lossless()) => reply(request, 200, &json!({ "bars": [] })),
            ("/api/wave", true) => match self.queue.current().map(|t| t.id.clone()) {
                Some(id) => {
                    let want = Waiting::Wave(id.clone());
                    if let Some((_, bars)) = self.extra.waves.iter().find(|(kept, _)| *kept == id) {
                        reply(request, 200, &json!({ "bars": bars }));
                    } else if self.waiting.iter().any(|(w, ..)| *w == want) {
                        // Being measured: every screen asking gets that one answer.
                        self.waiting.push((want, Instant::now(), request));
                    } else {
                        self.wait(want, request, Req::Waveform { video_id: id });
                    }
                }
                None => reply(request, 200, &json!({ "bars": [] })),
            },
            ("/api/not_interested", false) => {
                let (id, kind) = (text("id"), text("kind"));
                let target = match kind.as_str() {
                    "song" => self.known.get(&id).cloned().map(Target::Song),
                    "album" => Some(Target::Album(id.clone())),
                    "playlist" => Some(Target::Playlist(id.clone())),
                    "artist" => Some(Target::Artist(id.clone())),
                    _ => None,
                };
                let token = target.as_ref().and_then(|t| self.extra.tokens.get(&crate::ytm::target_key(t)).cloned());
                match (target, token) {
                    (Some(target), Some(token)) => self.wait(Waiting::NotInterested(crate::ytm::target_key(&target)), request, Req::NotInterested { target, token }),
                    _ => reply(request, 404, &json!({ "error": "Load Home again." })),
                }
            }
            ("/api/radio/chip", false) => {
                let mix = text("mix");
                if !self.extra.chips.iter().any(|c| c.mix == mix) || self.queue.current().is_none() {
                    reply(request, 409, &json!({ "error": "The queue has changed. Try again." }));
                } else {
                    self.asks += 1;
                    self.extra.asked = Some((self.asks, mix.clone()));
                    self.backend.request(Req::Radio { seed: self.extra.seed.clone(), song_of: None, smart: false, mix: Some(mix), ask: self.asks });
                    reply(request, 200, &self.state());
                }
            }
            // A custom address may hold a token, so it is never sent back.
            ("/api/dns", get) => {
                if !get {
                    let setting = match text("mode").as_str() {
                        "cloudflare" => dns::Setting::Cloudflare,
                        "google" => dns::Setting::Google,
                        "custom" => dns::Setting::Custom(text("url").trim().to_owned()),
                        _ => dns::Setting::System,
                    };
                    let custom_ok = !matches!(setting, dns::Setting::Custom(_)) || dns::resolver_for(&setting).is_ok();
                    if !custom_ok {
                        reply(request, 400, &json!({ "error": "That isn't a DNS-over-HTTPS address." }));
                        return None;
                    }
                    if let Err(e) = dns::save(&self.dir, &setting) {
                        reply(request, 500, &json!({ "error": format!("That couldn't be saved: {e}") }));
                        return None;
                    }
                }
                let saved = dns::load(&self.dir);
                let mode = match saved {
                    dns::Setting::System => "system",
                    dns::Setting::Cloudflare => "cloudflare",
                    dns::Setting::Google => "google",
                    dns::Setting::Custom(_) => "custom",
                };
                reply(request, 200, &json!({ "mode": mode, "restart": saved != *dns::active() }));
            }
            _ => return Some(request),
        }
        None
    }

    pub(super) fn extra_resp(&mut self, response: Resp) -> Option<Resp> {
        match response {
            Resp::HistoryMore { token, tracks, continuation } => {
                for track in &tracks {
                    self.remember(track);
                }
                let body = json!({ "tracks": tracks.iter().map(song).collect::<Vec<_>>(), "continuation": continuation });
                // Playing one still queues them all.
                self.found.extend(tracks);
                self.answer(&Waiting::MoreHistory(token), 200, &body);
            }
            Resp::Heatmap { video_id, info } => {
                let likes = info.ok().and_then(|i| i.likes);
                self.answer(&Waiting::Likes(video_id), 200, &json!({ "likes": likes }));
            }
            Resp::SongPlays { video_id, plays } => self.answer(&Waiting::Plays(video_id), 200, &json!({ "plays": plays })),
            Resp::UploadDate { video_id, day } => self.answer(&Waiting::Uploaded(video_id), 200, &json!({ "day": day })),
            Resp::Waveform { video_id, wave } => {
                let bars = wave.ok().flatten().map(|w| w.bars(BARS)).unwrap_or_default();
                if !bars.is_empty() {
                    if self.extra.waves.len() >= KEPT {
                        self.extra.waves.remove(0);
                    }
                    self.extra.waves.push((video_id.clone(), bars.clone()));
                }
                self.answer(&Waiting::Wave(video_id), 200, &json!({ "bars": bars }));
            }
            Resp::NotInterested { target, ok } => {
                let (status, body) = if ok { (200, json!({})) } else { (502, json!({ "error": "That didn't save." })) };
                self.answer(&Waiting::NotInterested(crate::ytm::target_key(&target)), status, &body);
            }
            other => return Some(other),
        }
        None
    }
}

impl Player {
    /// Gives each card of a Home shelf the token its "Not interested" needs, if it has one.
    pub(super) fn extra_tokens(&mut self, shelf: &crate::model::Shelf, section: &mut Value) {
        let crate::model::ShelfKind::Cards(cards) = &shelf.kind else { return };
        let Some(items) = section["items"].as_array_mut() else { return };
        for (card, item) in cards.iter().zip(items) {
            let key = crate::ytm::target_key(&card.target);
            if let Some(token) = shelf.not_interested.get(&key) {
                self.extra.tokens.insert(key, token.clone());
                item["not_interested"] = json!(true);
            }
        }
    }
}
