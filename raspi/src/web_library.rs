//! Library features of the dashboard: the other Library tabs, all new releases, hiding
//! explicit songs, podcasts, download settings, lists kept downloaded, Speed dial pins and
//! a playlist's suggested songs. Settings are kept in web_library.json.

use std::collections::HashMap;
use std::path::Path;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tiny_http::Request;

use super::web_api::{read, song, write};
use super::{Player, reply};
use crate::backend::{KeptDownload, Req, Resp};
use crate::downloads::{self, FileFormat, FileLyrics};
use crate::model::{ShelfKind, Target, Track};

/// How often the lists kept downloaded are looked at again for new songs.
// shortcut: a fixed period, and a long list is fetched whole each time.
const SYNC_EVERY: Duration = Duration::from_secs(6 * 60 * 60);

const LIKED: &str = "LM";

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    hide_explicit: bool,
    restricted: bool,
    podcasts: bool,
    download_liked: bool,
    /// Downloading a playlist also keeps it downloaded.
    keep_playlists: bool,
    /// Playlists kept downloaded, by id (Liked Music is `download_liked`).
    kept: Vec<String>,
    /// `FileFormat::key` and `FileLyrics::key`; empty is the default.
    format: String,
    lyrics: String,
    opus_only: bool,
    per_list: bool,
    per_artist: bool,
}

#[derive(PartialEq)]
enum Want {
    /// Albums, artists or podcasts of the library.
    Shelf(String),
    Uploads,
    NewReleases,
    Pin,
    /// A playlist's suggested songs.
    Suggestions(String),
}

#[derive(Default)]
pub struct State {
    saved: Saved,
    waiting: Vec<(Want, Instant, Request)>,
    /// Explore's full list of new releases, as last heard.
    new_all: Vec<Value>,
    /// By playlist id: the token for its next suggestions, and whether that's a refresh.
    tokens: HashMap<String, (String, bool)>,
    asks: u64,
    /// Kept lists being looked at, to stop them if turned off.
    pending: HashMap<String, KeptDownload>,
    synced: Option<Instant>,
}

impl State {
    pub fn load(dir: &Path) -> Self {
        let saved: Saved = read(&dir.join("web_library.json")).unwrap_or_default();
        apply_downloads(&saved);
        crate::ytm::set_podcasts(saved.podcasts);
        Self { saved, ..Self::default() }
    }
}

/// After `downloads::init`, which starts with the defaults.
fn apply_downloads(saved: &Saved) {
    downloads::set_format(FileFormat::from_key(&saved.format));
    // Retags the downloaded songs when it changes.
    downloads::set_file_lyrics(FileLyrics::from_key(&saved.lyrics));
    downloads::set_opus_only(saved.opus_only);
    downloads::set_per_list(saved.per_list);
    downloads::set_per_artist(saved.per_artist);
}

/// Drop explicit songs, and each one's playlist entry id with it.
fn clean_list(tracks: &mut Vec<Track>, set_ids: &mut Vec<Option<String>>) {
    let mut keep = tracks.iter().map(|t| !t.explicit);
    set_ids.retain(|_| keep.next().unwrap_or(true));
    tracks.retain(|t| !t.explicit);
}

fn clean_shelves(shelves: &mut [crate::model::Shelf]) {
    for shelf in shelves {
        match &mut shelf.kind {
            ShelfKind::Cards(cards) => cards.retain(|c| !matches!(&c.target, Target::Song(t) if t.explicit)),
            ShelfKind::Songs { tracks, .. } => tracks.retain(|t| !t.explicit),
        }
    }
}

/// Take explicit songs out of an answer before any page sees it.
fn clean(response: &mut Resp) {
    match response {
        Resp::Search(found) => found.tracks.retain(|t| !t.explicit),
        Resp::Home(home) => clean_shelves(&mut home.shelves),
        Resp::Mood(page) => clean_shelves(&mut page.shelves),
        Resp::Explore(explore) => explore.top.retain(|t| !t.explicit),
        Resp::Artist(page) => page.top.retain(|t| !t.explicit),
        Resp::Collection { c, .. } => clean_list(&mut c.tracks, &mut c.set_ids),
        Resp::CollectionMore { tracks, set_ids, .. } => clean_list(tracks, set_ids),
        Resp::History(tracks) | Resp::Uploads(tracks) | Resp::Radio { tracks, .. } => tracks.retain(|t| !t.explicit),
        Resp::Suggestions { batch: Some(batch), .. } => batch.tracks.retain(|t| !t.explicit),
        _ => {}
    }
}

fn param(query: &str, name: &str) -> String {
    url::form_urlencoded::parse(query.as_bytes()).find(|(k, _)| k == name).map(|(_, v)| v.into_owned()).unwrap_or_default()
}

impl Player {
    pub(super) fn library_start(&mut self) {
        let saved = &self.library.saved;
        self.backend.set_hide_explicit(saved.hide_explicit, saved.restricted);
    }

    fn library_wait(&mut self, want: Want, request: Request, ask: Req) {
        self.library.waiting.push((want, Instant::now(), request));
        self.backend.request(ask);
    }

    fn library_answer(&mut self, want: &Want, status: u16, body: &Value) {
        let (answered, waiting): (Vec<_>, Vec<_>) = std::mem::take(&mut self.library.waiting).into_iter().partition(|(w, ..)| w == want);
        self.library.waiting = waiting;
        for (_, _, request) in answered {
            reply(request, status, body);
        }
    }

    fn library_fail(&mut self, message: &str) {
        for (_, _, request) in std::mem::take(&mut self.library.waiting) {
            reply(request, 502, &json!({ "error": message }));
        }
    }

    /// The item a Speed dial pin is for.
    fn pin_target(&self, kind: &str, id: &str) -> Option<Target> {
        match kind {
            "song" => self.known.get(id).cloned().map(Target::Song),
            "album" => Some(Target::Album(id.to_owned())),
            "playlist" => Some(Target::Playlist(id.to_owned())),
            "artist" => Some(Target::Artist(id.to_owned())),
            _ => None,
        }
    }

    /// `None`: the request was one of these and is answered, or kept to answer later.
    pub(super) fn library_get(&mut self, request: Request, path: &str, query: &str) -> Option<Request> {
        match path {
            "/api/shelf" => {
                let tab = param(query, "tab");
                if !["albums", "artists", "podcasts", "uploads"].contains(&tab.as_str()) {
                    reply(request, 400, &json!({ "error": "Unknown tab." }));
                } else if !self.backend.signed_in_now() {
                    reply(request, 403, &json!({ "error": "Sign in first." }));
                } else if tab == "uploads" {
                    self.library_wait(Want::Uploads, request, Req::Uploads);
                } else {
                    self.library_wait(Want::Shelf(tab), request, Req::Library);
                }
            }
            "/api/newreleases" => {
                if self.library.new_all.is_empty() {
                    self.library_wait(Want::NewReleases, request, Req::Explore(Vec::new()));
                } else {
                    reply(request, 200, &self.new_releases());
                }
            }
            "/api/libsettings" => reply(request, 200, &json!(self.library.saved)),
            "/api/speeddial" => {
                let pinned = self.pin_target(&param(query, "kind"), &param(query, "id")).and_then(|t| crate::ytm::speed_dial(&t));
                reply(request, 200, &json!({ "pinned": pinned }));
            }
            "/api/suggestions" => {
                let id = param(query, "id");
                match self.library.tokens.get(&id).cloned() {
                    Some((token, refresh)) => {
                        self.library.asks += 1;
                        let ask = Req::Suggestions { playlist_id: id.clone(), token, refresh, generation: self.library.asks, epoch: self.backend.epoch() };
                        self.library_wait(Want::Suggestions(id), request, ask);
                    }
                    None => reply(request, 200, &json!({ "tracks": null })),
                }
            }
            _ => return Some(request),
        }
        None
    }

    fn new_releases(&self) -> Value {
        json!({ "title": "New albums and singles", "sections": [{ "title": "All new releases", "items": self.library.new_all }] })
    }

    /// As `library_get`, for a POST.
    pub(super) fn library_post(&mut self, request: Request, path: &str, body: &Value) -> Option<Request> {
        let id = body["id"].as_str().unwrap_or_default();
        match path {
            "/api/libsettings" => {
                self.library_change(body);
                reply(request, 200, &json!(self.library.saved));
            }
            "/api/speeddial" => {
                let target = self.pin_target(body["kind"].as_str().unwrap_or_default(), id);
                match target {
                    _ if !self.backend.signed_in_now() => reply(request, 403, &json!({ "error": "Sign in first." })),
                    Some(target) if crate::ytm::speed_dial(&target).is_some() => {
                        self.library_wait(Want::Pin, request, Req::SpeedDial { target, pin: body["pin"] == true });
                    }
                    _ => reply(request, 404, &json!({ "error": "This can't be pinned. Open Home and try again." })),
                }
            }
            // A list's own download, when it needs the list's id: for its folder, or to keep it.
            "/api/download_list" if !id.is_empty() && (self.library.saved.per_list || self.library.saved.keep_playlists) => {
                let ids = body["ids"].as_array().map(Vec::as_slice).unwrap_or_default();
                let tracks: Vec<Track> = ids.iter().filter_map(|id| self.known.get(id.as_str()?).cloned()).collect();
                if tracks.is_empty() {
                    reply(request, 400, &json!({ "error": "No songs to download." }));
                    return None;
                }
                let album = body["album"] == true;
                let target = if album { Target::Album(id.to_owned()) } else { Target::Playlist(id.to_owned()) };
                let title = body["title"].as_str().unwrap_or_default().to_owned();
                self.backend.request(Req::DownloadMany { target: Some(target), title, tracks: Some(tracks), confirmed: true, kept: None });
                if self.library.saved.keep_playlists && !album && self.backend.signed_in_now() && id.trim_start_matches("VL") != LIKED && id != crate::ytm::LIBRARY_SONGS {
                    self.library_change(&json!({ "keep": id, "on": true }));
                }
                reply(request, 200, &self.state());
            }
            _ => return Some(request),
        }
        None
    }

    /// Settings by their names, or `keep` (a playlist's id) with `on`.
    fn library_change(&mut self, body: &Value) {
        let saved = &mut self.library.saved;
        let (liked, mut start, mut stop) = (saved.download_liked, None, None);
        for (key, field) in [
            ("hide_explicit", &mut saved.hide_explicit),
            ("restricted", &mut saved.restricted),
            ("podcasts", &mut saved.podcasts),
            ("download_liked", &mut saved.download_liked),
            ("keep_playlists", &mut saved.keep_playlists),
            ("opus_only", &mut saved.opus_only),
            ("per_list", &mut saved.per_list),
            ("per_artist", &mut saved.per_artist),
        ] {
            if let Some(on) = body[key].as_bool() {
                *field = on;
            }
        }
        if let Some(format) = body["format"].as_str() {
            saved.format = FileFormat::from_key(format).key().to_owned();
        }
        if let Some(lyrics) = body["lyrics"].as_str() {
            saved.lyrics = FileLyrics::from_key(lyrics).key().to_owned();
        }
        if saved.download_liked != liked {
            let list = Some(LIKED.to_owned());
            if liked { stop = list } else { start = list }
        }
        if let Some(id) = body["keep"].as_str().filter(|id| !id.is_empty()) {
            let had = saved.kept.iter().any(|k| k == id);
            if body["on"] != false && !had {
                saved.kept.push(id.to_owned());
                start = Some(id.to_owned());
            } else if body["on"] == false && had {
                saved.kept.retain(|k| k != id);
                stop = Some(id.to_owned());
            }
        }
        write(&self.dir.join("web_library.json"), &self.library.saved);
        apply_downloads(&self.library.saved);
        crate::ytm::set_podcasts(self.library.saved.podcasts);
        self.library_start();
        if let Some(id) = start {
            self.keep_sync(id);
        }
        if let Some(id) = stop {
            if let Some(pending) = self.library.pending.remove(&id) {
                pending.cancel();
            }
            // What's downloaded stays.
            self.backend.cancel_downloads(&id);
        }
    }

    /// Download what a kept list has and the disk doesn't.
    fn keep_sync(&mut self, id: String) {
        if !self.backend.signed_in_now() {
            return;
        }
        let kept = KeptDownload::new(&id);
        self.library.pending.insert(id.clone(), kept.clone());
        self.backend.request(Req::DownloadMany { target: Some(Target::Playlist(id)), title: String::new(), tracks: None, confirmed: true, kept: Some(kept) });
    }

    /// `None`: the answer was one of these.
    pub(super) fn library_resp(&mut self, mut response: Resp) -> Option<Resp> {
        if self.library.saved.hide_explicit {
            clean(&mut response);
        }
        match response {
            Resp::Explore(ref explore) => {
                self.library.new_all = explore.new_all.iter().map(|c| self.item(c)).collect();
                if !self.library.new_all.is_empty() {
                    let body = self.new_releases();
                    self.library_answer(&Want::NewReleases, 200, &body);
                } else {
                    self.library_answer(&Want::NewReleases, 502, &json!({ "error": "New releases didn't load." }));
                }
            }
            // Passed on: the playlists are the core's to answer.
            Resp::Library(ref library) => {
                for (tab, cards, failed) in [("albums", &library.albums, library.albums_failed), ("artists", &library.artists, library.artists_failed), ("podcasts", &library.podcasts, false)] {
                    let want = Want::Shelf(tab.to_owned());
                    if failed {
                        self.library_answer(&want, 502, &json!({ "error": "That part of your library didn't load. Try again." }));
                    } else if self.library.waiting.iter().any(|(w, ..)| *w == want) {
                        let items: Vec<Value> = cards.iter().map(|c| self.item(c)).collect();
                        self.library_answer(&want, 200, &json!({ "items": items }));
                    }
                }
            }
            Resp::Uploads(tracks) => {
                for track in &tracks {
                    self.remember(track);
                }
                let body = json!({ "tracks": tracks.iter().map(song).collect::<Vec<_>>() });
                self.found = tracks;
                self.library_answer(&Want::Uploads, 200, &body);
                return None;
            }
            Resp::Collection { ref c, .. } => match &c.suggestions_token {
                Some(token) => {
                    self.library.tokens.insert(c.id.clone(), (token.clone(), false));
                }
                None => {
                    self.library.tokens.remove(&c.id);
                }
            },
            Resp::Suggestions { id, batch, .. } => {
                let want = Want::Suggestions(id.clone());
                let Some(batch) = batch else {
                    self.library_answer(&want, 502, &json!({ "error": "Suggestions didn't load." }));
                    return None;
                };
                for track in &batch.tracks {
                    self.remember(track);
                }
                let more = batch.next.is_some();
                match batch.next {
                    Some(next) => self.library.tokens.insert(id, (next, true)),
                    None => self.library.tokens.remove(&id),
                };
                self.library_answer(&want, 200, &json!({ "tracks": batch.tracks.iter().map(song).collect::<Vec<_>>(), "more": more }));
                return None;
            }
            Resp::SpeedDialChanged { .. } => {
                self.library_answer(&Want::Pin, 200, &json!({}));
                return None;
            }
            Resp::KeptDownloadChecked(kept) => {
                self.library.pending.remove(&kept.id);
                return None;
            }
            // Passed on too: it doesn't say whose request failed.
            Resp::Error(ref e) => self.library_fail(e),
            Resp::Offline => self.library_fail("No internet connection."),
            _ => {}
        }
        Some(response)
    }

    /// Adds to what `/api/state` says.
    pub(super) fn library_state(&self, _state: &mut Value) {}

    /// Runs after every event, at least twice a second.
    pub(super) fn library_tick(&mut self) {
        let (old, waiting): (Vec<_>, Vec<_>) = std::mem::take(&mut self.library.waiting).into_iter().partition(|(_, asked, _)| asked.elapsed() > Duration::from_secs(30));
        self.library.waiting = waiting;
        for (_, _, request) in old {
            reply(request, 504, &json!({ "error": "YouTube Music took too long." }));
        }
        // A song already queued, or restored from the last run, is passed over.
        if self.library.saved.hide_explicit && !self.paused && !self.jam.guest() && self.queue.current().is_some_and(|t| t.explicit) {
            if self.queue.next() {
                self.start_anew();
            } else {
                self.pause();
                if self.settings.autoplay {
                    self.ask_radio(false);
                }
            }
            self.dirty = true;
        }
        if self.library.synced.is_none_or(|at| at.elapsed() >= SYNC_EVERY) && self.backend.signed_in_now() {
            self.library.synced = Some(Instant::now());
            let saved = &self.library.saved;
            let lists: Vec<String> = saved.kept.iter().cloned().chain(saved.download_liked.then(|| LIKED.to_owned())).collect();
            for id in lists {
                self.keep_sync(id);
            }
        }
    }
}
