//! Social features of the dashboard: comments, the Related tab, song credits, and the
//! app's other settings (history, ratings, audio cache, lyrics, proxy, Spotify sync,
//! export and import).

use std::path::Path;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tiny_http::Request;

use super::web_api::{read, write};
use super::{Player, reply, web_auth};
use crate::backend::{Req, Resp, set_reports_plays};
use crate::transfer::sync::Auto;
use crate::{audio_cache, model, proxy};

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    /// Played songs are added to the account's YouTube Music history.
    report_plays: bool,
    skip_disliked: bool,
    hide_dislike: bool,
    audio_cache: bool,
    audio_cache_gb: u32,
    /// New Spotify transfers are kept in sync.
    sync_new: bool,
}

impl Default for Saved {
    fn default() -> Self {
        Self { report_plays: false, skip_disliked: false, hide_dislike: false, audio_cache: false, audio_cache_gb: audio_cache::DEFAULT_GB, sync_new: false }
    }
}

#[derive(PartialEq)]
enum Want {
    /// The tag the answer comes back with.
    Comments(String),
    Related(u64),
    Credits(String),
}

#[derive(Default)]
pub struct State {
    saved: Saved,
    waiting: Vec<(Want, Instant, Request)>,
    asks: u64,
    started: bool,
    /// What a sync check last had to say, and its number.
    notice: (u64, String),
}

impl State {
    pub fn load(dir: &Path) -> Self {
        let saved: Saved = read(&dir.join("web_social.json")).unwrap_or_default();
        // Set before anything plays.
        set_reports_plays(saved.report_plays);
        Self { saved, ..Default::default() }
    }

    pub(super) fn sync_new(&self) -> bool {
        self.saved.sync_new
    }
}

fn text(v: &Value) -> &str {
    v.as_str().unwrap_or_default()
}

/// The first string keyed `key` anywhere under `v`.
fn find_str(v: &Value, key: &str) -> Option<String> {
    match v {
        Value::Object(m) => m.get(key).and_then(Value::as_str).map(str::to_owned).or_else(|| m.values().find_map(|x| find_str(x, key))),
        Value::Array(a) => a.iter().find_map(|x| find_str(x, key)),
        _ => None,
    }
}

fn token_of(item: &Value) -> Option<&str> {
    item["continuationEndpoint"]["continuationCommand"]["token"].as_str().or_else(|| item["button"]["buttonRenderer"]["command"]["continuationCommand"]["token"].as_str())
}

/// One comment, from the entities its view model points to (ui/comments.rs).
fn comment(vm: &Value, muts: &[Value], replies: Option<&str>, depth: u8) -> Option<Value> {
    if vm["commentKey"].is_null() && !vm["commentViewModel"].is_null() {
        return comment(&vm["commentViewModel"], muts, replies, depth);
    }
    let by_key = |k: &Value| k.as_str().and_then(|key| muts.iter().find(|m| m["entityKey"] == key)).map(|m| &m["payload"]);
    let e = &by_key(&vm["commentKey"])?["commentEntityPayload"];
    let state = by_key(&vm["toolbarStateKey"]).map(|t| &t["engagementToolbarStateEntityPayload"]);
    let surface = by_key(&vm["toolbarSurfaceKey"]).map(|p| &p["engagementToolbarSurfaceEntityPayload"]);
    let action = |k: &str| surface.and_then(|p| p[k]["innertubeCommand"]["performCommentActionEndpoint"]["action"].as_str());
    Some(json!({
        "author": text(&e["author"]["displayName"]),
        "published": text(&e["properties"]["publishedTime"]),
        "text": text(&e["properties"]["content"]["content"]),
        "likes": text(&e["toolbar"]["likeCountNotliked"]).trim(),
        "likes_liked": text(&e["toolbar"]["likeCountLiked"]).trim(),
        "replies": text(&e["toolbar"]["replyCount"]),
        "creator": e["author"]["isCreator"] == true,
        "hearted": state.is_some_and(|s| s["heartState"] == "TOOLBAR_HEART_STATE_HEARTED"),
        "liked": state.is_some_and(|s| s["likeState"] == "TOOLBAR_LIKE_STATE_LIKED"),
        "replies_token": replies,
        "reply_params": surface.and_then(|p| find_str(&p["replyCommand"], "createReplyParams")),
        "like": action("likeCommand"),
        "unlike": action("unlikeCommand"),
        "depth": depth,
    }))
}

fn nodes(items: &[Value], muts: &[Value], depth: u8, out: &mut Vec<Value>) {
    for item in items {
        let thread = &item["commentThreadRenderer"];
        let more = &item["continuationItemRenderer"];
        if !thread.is_null() {
            let subs = thread["replies"]["commentRepliesRenderer"]["subThreads"].as_array().map(Vec::as_slice).unwrap_or_default();
            let token = if depth == 0 { subs.iter().find_map(|x| token_of(&x["continuationItemRenderer"])) } else { None };
            out.extend(comment(&thread["commentViewModel"]["commentViewModel"], muts, token, depth));
            if depth > 0 {
                nodes(subs, muts, depth + 1, out);
            }
        } else if !item["commentViewModel"].is_null() {
            out.extend(comment(&item["commentViewModel"], muts, None, depth));
        } else if let Some(token) = token_of(more) {
            let label = more["button"]["buttonRenderer"]["text"]["runs"][0]["text"].as_str().unwrap_or("Show more");
            out.push(json!({ "more": token, "label": label, "depth": depth }));
        }
    }
}

/// A page of comments as the web page gets it. The header's parts are only on a first
/// page (the song's, or another sort's).
fn comments(v: &Value) -> Value {
    if v["commentsOff"] == true {
        return json!({ "off": true, "items": [] });
    }
    let mut items = Vec::new();
    for endpoint in v["onResponseReceivedEndpoints"].as_array().into_iter().flatten() {
        for key in ["reloadContinuationItemsCommand", "appendContinuationItemsAction"] {
            items.extend(endpoint[key]["continuationItems"].as_array().into_iter().flatten().cloned());
        }
    }
    let mut body = json!({});
    for item in &items {
        let header = &item["commentsHeaderRenderer"];
        if let Some(runs) = header["countText"]["runs"].as_array() {
            body["count"] = json!(runs.iter().filter_map(|r| r["text"].as_str()).collect::<String>());
            body["create"] = json!(find_str(&header["createRenderer"], "createCommentParams"));
            let sorts = header["sortMenu"]["sortFilterSubMenuRenderer"]["subMenuItems"].as_array().map(Vec::as_slice).unwrap_or_default();
            body["sort"] = json!(sorts.iter().map(|s| find_str(&s["continuation"], "continuation").or_else(|| find_str(&s["serviceEndpoint"], "token"))).collect::<Vec<_>>());
        }
    }
    let muts = v["frameworkUpdates"]["entityBatchUpdate"]["mutations"].as_array().map(Vec::as_slice).unwrap_or_default();
    let mut list = Vec::new();
    nodes(&items, muts, 0, &mut list);
    body["items"] = json!(list);
    body
}

impl Player {
    /// `None`: the request was one of these and is answered, or kept to answer later.
    pub(super) fn social_get(&mut self, request: Request, path: &str, query: &str) -> Option<Request> {
        match path {
            "/api/comments" => {
                let token = url::form_urlencoded::parse(query.as_bytes()).find(|(k, _)| k == "token").map(|(_, v)| v.into_owned()).unwrap_or_default();
                if !token.is_empty() {
                    self.social_wait(Want::Comments(token.clone()), request, Req::CommentsPage { token });
                } else if let Some(video_id) = self.queue.current().map(|t| t.id.clone()) {
                    self.social_wait(Want::Comments(format!("video:{video_id}")), request, Req::Comments { video_id });
                } else {
                    reply(request, 404, &json!({ "error": "Nothing is playing." }));
                }
            }
            "/api/related" => {
                let Some(video_id) = self.queue.current().map(|t| t.id.clone()) else {
                    reply(request, 404, &json!({ "error": "Nothing is playing." }));
                    return None;
                };
                self.social.asks += 1;
                let (generation, epoch) = (self.social.asks, self.backend.api().epoch());
                self.social_wait(Want::Related(generation), request, Req::Related { video_id, generation, epoch });
            }
            "/api/credits" => {
                let Some(track) = self.queue.current().cloned() else {
                    reply(request, 404, &json!({ "error": "Nothing is playing." }));
                    return None;
                };
                self.social_wait(Want::Credits(track.id.clone()), request, Req::Credits(track));
            }
            "/api/extras" => self.extras_reply(request, false),
            // Preferences only: the cookie, tokens, proxy and password are never in these.
            "/api/export" => {
                let file = json!({ "app": "aeri web settings", "version": 1, "settings": self.usual_settings(), "lyrics": self.lyrics_export(), "social": self.social.saved });
                web_auth::send(request, 200, "application/json", file.to_string().into_bytes(), "no-store");
            }
            _ => return Some(request),
        }
        None
    }

    /// As `social_get`, for a POST.
    pub(super) fn social_post(&mut self, request: Request, path: &str, body: &Value) -> Option<Request> {
        match path {
            "/api/comments/post" | "/api/comments/reply" | "/api/comments/like" => self.comment_post(request, path, body),
            "/api/extras" => match self.extras_post(body) {
                Ok(()) => self.extras_reply(request, body["clear_cache"] == true),
                Err(error) => reply(request, 400, &json!({ "error": error })),
            },
            "/api/import" => match self.import(body) {
                Ok(()) => self.extras_reply(request, false),
                Err(error) => reply(request, 400, &json!({ "error": error })),
            },
            _ => return Some(request),
        }
        None
    }

    fn social_wait(&mut self, want: Want, request: Request, ask: Req) {
        self.social.waiting.push((want, Instant::now(), request));
        self.backend.request(ask);
    }

    fn social_answer(&mut self, want: &Want, status: u16, body: &Value) {
        let (answered, waiting): (Vec<_>, Vec<_>) = std::mem::take(&mut self.social.waiting).into_iter().partition(|(w, ..)| w == want);
        self.social.waiting = waiting;
        for (_, _, request) in answered {
            reply(request, status, body);
        }
    }

    /// Only ever these three actions, as the account, from a button.
    fn comment_post(&mut self, request: Request, path: &str, body: &Value) {
        if !self.backend.signed_in_now() {
            return reply(request, 403, &json!({ "error": "Sign in first." }));
        }
        let (params, words, action) = (text(&body["params"]), text(&body["text"]).trim(), text(&body["action"]));
        let (endpoint, send) = match path {
            "/api/comments/post" if !params.is_empty() && !words.is_empty() => ("comment/create_comment", json!({ "createCommentParams": params, "commentText": words })),
            "/api/comments/reply" if !params.is_empty() && !words.is_empty() => ("comment/create_comment_reply", json!({ "createReplyParams": params, "commentText": words })),
            "/api/comments/like" if !action.is_empty() => ("comment/perform_comment_action", json!({ "actions": [action] })),
            _ => return reply(request, 400, &json!({ "error": "Write something first." })),
        };
        self.social.asks += 1;
        let tag = format!("web:{}", self.social.asks);
        self.social_wait(Want::Comments(tag.clone()), request, Req::CommentAction { endpoint: endpoint.to_owned(), body: send, tag });
    }

    /// `None`: the answer was one of these.
    pub(super) fn social_resp(&mut self, response: Resp) -> Option<Resp> {
        match response {
            Resp::CommentsPage { token, page } => {
                let (status, body) = match page {
                    Some(_) if token.starts_with("web:") => (200, json!({})),
                    Some(page) => (200, comments(&page)),
                    None => (502, json!({ "error": "That didn't work. Try again." })),
                };
                self.social_answer(&Want::Comments(token), status, &body);
            }
            Resp::Related { generation, shelves, .. } => {
                let (status, body) = match shelves {
                    Some(shelves) => {
                        let mut sections = Vec::new();
                        for shelf in &shelves {
                            match &shelf.kind {
                                model::ShelfKind::Cards(cards) => self.section(&mut sections, &shelf.title, cards),
                                model::ShelfKind::Songs { tracks, .. } => self.song_section(&mut sections, &shelf.title, tracks),
                            }
                        }
                        (200, json!({ "sections": sections }))
                    }
                    None => (502, json!({ "error": "Related didn't load." })),
                };
                self.social_answer(&Want::Related(generation), status, &body);
            }
            Resp::Credits { video_id, credits } => {
                let (status, body) = match credits {
                    Some(credits) => (200, json!({ "credits": credits.iter().map(|c| json!({ "role": c.role, "names": c.names })).collect::<Vec<_>>() })),
                    None => (502, json!({ "error": "The credits didn't load." })),
                };
                self.social_answer(&Want::Credits(video_id), status, &body);
            }
            other => {
                // Seen here, handled by the player as before.
                if let Resp::Disliked { video_id, ok: true, .. } = &other
                    && self.social.saved.skip_disliked
                    && !self.jam.guest()
                    && self.queue.current().is_some_and(|t| t.id == *video_id)
                {
                    let before = self.generation;
                    self.skip();
                    // Nothing to skip to, and no radio on its way.
                    if self.generation == before && self.radio.is_none() {
                        self.pause();
                    }
                }
                return Some(other);
            }
        }
        None
    }

    /// Adds to what `/api/state` says.
    pub(super) fn social_state(&self, state: &mut Value) {
        state["social"] = json!({
            "hide_dislike": self.social.saved.hide_dislike,
            "lyrics_scale": self.lyrics_scale(),
            "notice": self.social.notice,
        });
    }

    /// Shown once on every open page and on the Pi's own screen.
    pub(super) fn tell(&mut self, notice: String) {
        self.social.notice = (self.social.notice.0 + 1, notice);
    }

    /// Runs after every event, at least twice a second.
    pub(super) fn social_tick(&mut self) {
        if !self.social.started {
            self.social.started = true;
            self.apply_audio_cache();
            self.transfer.ensure_schedule(&self.backend);
        }
        for notice in self.transfer.take_notices() {
            log::info!("spotify sync: {notice}");
            self.tell(notice);
        }
        for notice in self.uploads.take_notices() {
            self.tell(notice);
        }
        if self.social.waiting.iter().any(|(_, asked, _)| asked.elapsed() > Duration::from_secs(30)) {
            let (old, waiting): (Vec<_>, Vec<_>) = std::mem::take(&mut self.social.waiting).into_iter().partition(|(_, asked, _)| asked.elapsed() > Duration::from_secs(30));
            self.social.waiting = waiting;
            for (_, _, request) in old {
                reply(request, 504, &json!({ "error": "YouTube Music took too long." }));
            }
        }
    }

    pub(super) fn keeps_songs(&self) -> bool {
        self.social.saved.audio_cache
    }

    fn apply_audio_cache(&self) {
        let saved = &self.social.saved;
        self.backend.set_audio_cache(if saved.audio_cache { audio_cache::cap_bytes(saved.audio_cache_gb) } else { 0 });
    }

    /// `extras` with the size of the audio cache, emptied first when `clear`: away from the
    /// player's loop, as that is hundreds of files on an SD card.
    fn extras_reply(&self, request: Request, clear: bool) {
        let (mut body, dir) = (self.extras(), audio_cache::dir(&self.dir));
        std::thread::spawn(move || {
            let mut used = 0;
            for file in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                if clear && let Err(e) = std::fs::remove_file(file.path()) {
                    log::warn!("clearing the audio cache: {e}");
                } else if !clear {
                    used += file.metadata().map_or(0, |m| m.len());
                }
            }
            body["cache_used"] = json!(used);
            reply(request, 200, &body);
        });
    }

    fn extras(&self) -> Value {
        let saved_proxy = proxy::load(&self.dir);
        let (mode, address) = match &saved_proxy {
            proxy::Setting::System => ("system", None),
            proxy::Setting::Off => ("off", None),
            // Never with its password.
            proxy::Setting::Custom(address) => ("custom", proxy::parse(address).ok().map(|u| proxy::redact(&u))),
        };
        let links: Vec<Value> = self
            .transfer
            .rows()
            .into_iter()
            .map(|r| json!({ "key": r.key, "name": r.name, "songs": r.songs, "to_review": r.to_review, "remove": r.remove, "problem": r.problem.is_some(), "error": r.error }))
            .collect();
        let auto = Auto::ALL.iter().position(|a| *a == self.transfer.auto());
        let mut body = json!(self.social.saved);
        body["cache_sizes"] = json!(audio_cache::CAPS_GB);
        body["proxy"] = json!({ "mode": mode, "address": address, "restart": saved_proxy != *proxy::active() });
        body["sync"] = json!({ "auto": auto, "links": links, "checking": self.transfer.checking() });
        body["lyrics"] = self.lyrics_prefs();
        body
    }

    /// Only the keys sent change.
    fn extras_post(&mut self, body: &Value) -> Result<(), String> {
        let proxy_body = &body["proxy"];
        if let Some(mode) = proxy_body["mode"].as_str() {
            let address = text(&proxy_body["url"]).trim();
            let setting = match mode {
                "system" => Some(proxy::Setting::System),
                "off" => Some(proxy::Setting::Off),
                "custom" if !address.is_empty() => Some(proxy::Setting::Custom(address.to_owned())),
                // An empty address keeps the one saved, which the page never gets whole.
                "custom" if matches!(proxy::load(&self.dir), proxy::Setting::Custom(_)) => None,
                _ => return Err("Type the proxy's address.".to_owned()),
            };
            if let Some(setting) = setting {
                proxy::save(&self.dir, &setting).map_err(|e| e.to_string())?;
            }
        }
        let saved = &mut self.social.saved;
        for (key, slot) in [
            ("report_plays", &mut saved.report_plays),
            ("skip_disliked", &mut saved.skip_disliked),
            ("hide_dislike", &mut saved.hide_dislike),
            ("audio_cache", &mut saved.audio_cache),
            ("sync_new", &mut saved.sync_new),
        ] {
            if let Some(on) = body[key].as_bool() {
                *slot = on;
            }
        }
        if let Some(gb) = body["audio_cache_gb"].as_u64().and_then(|gb| audio_cache::CAPS_GB.into_iter().find(|c| u64::from(*c) == gb)) {
            saved.audio_cache_gb = gb;
        }
        write(&self.dir.join("web_social.json"), &self.social.saved);
        set_reports_plays(self.social.saved.report_plays);
        self.apply_audio_cache();
        if body["clear_cache"] == true {
            // A song still being written is turned away.
            audio_cache::bump_epoch(&self.dir);
        }
        if body["lyrics"].is_object() {
            self.lyrics_prefs_post(&body["lyrics"]);
        }
        let sync = &body["sync"];
        if let Some(auto) = sync["auto"].as_u64().and_then(|at| Auto::ALL.get(at as usize)) {
            self.transfer.set_auto(*auto);
        }
        // Only a link that exists: its key names a file.
        if let Some(link) = sync["key"].as_str().and_then(|key| self.transfer.link(key)) {
            match text(&sync["do"]) {
                "check" => self.transfer.check_link(&self.backend, &link.key),
                "review" => self.transfer.review_link(&self.backend, &link.key),
                "unlink" => self.transfer.unlink(&link.key),
                "remove" => self.transfer.set_remove(&link.key, sync["on"] == true),
                _ => {}
            }
        }
        Ok(())
    }

    /// A file from `/api/export`. Nothing outside those preferences is taken.
    fn import(&mut self, file: &Value) -> Result<(), String> {
        if file["app"] != "aeri web settings" || file["version"] != 1 {
            return Err("That isn't a settings file from this page.".to_owned());
        }
        self.take_settings(self.usual_settings().merged(&file["settings"]));
        self.settings.save(&self.dir);
        self.apply_settings();
        self.ask_segments();
        self.lyrics_import(&file["lyrics"]);
        if let Ok(saved) = Saved::deserialize(&file["social"]) {
            self.social.saved = saved;
            if !audio_cache::CAPS_GB.contains(&self.social.saved.audio_cache_gb) {
                self.social.saved.audio_cache_gb = audio_cache::DEFAULT_GB;
            }
            write(&self.dir.join("web_social.json"), &self.social.saved);
            set_reports_plays(self.social.saved.report_plays);
            self.apply_audio_cache();
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_comments_page_has_its_header_comments_and_more() {
        let page = json!({
            "onResponseReceivedEndpoints": [{ "reloadContinuationItemsCommand": { "continuationItems": [
                { "commentsHeaderRenderer": { "countText": { "runs": [{ "text": "2" }, { "text": " comments" }] } } },
                { "commentViewModel": { "commentKey": "k" } },
                { "continuationItemRenderer": { "continuationEndpoint": { "continuationCommand": { "token": "next" } } } },
            ] } }],
            "frameworkUpdates": { "entityBatchUpdate": { "mutations": [
                { "entityKey": "k", "payload": { "commentEntityPayload": { "author": { "displayName": "@a" }, "properties": { "content": { "content": "Hi" } } } } },
            ] } },
        });
        let body = comments(&page);
        assert_eq!(body["count"], "2 comments");
        assert_eq!(body["items"][0]["author"], "@a");
        assert_eq!(body["items"][0]["text"], "Hi");
        assert_eq!(body["items"][1]["more"], "next");
    }
}
