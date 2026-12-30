//! Library features of the dashboard: the other Library tabs, all new releases, hiding
//! explicit songs and artists, podcasts, download settings, lists kept downloaded, Speed dial pins and
//! a playlist's suggested songs. Settings are kept in web_library.json.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tiny_http::Request;

use super::hidden::{Hidden, artist_ids};
use super::resume::Lists;
use super::web_api::{read, song, write};
use super::{Player, reply};
use crate::backend::{KeptDownload, Req, Resp};
use crate::downloads::{self, FileFormat, FileLyrics};
use crate::model::{Card, Link, ShelfKind, Target, Track};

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
    /// Opus downloads are named `.ogg`, for players that don't know `.opus`.
    opus_as_ogg: bool,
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
    /// The artists and songs hidden from their menus, kept in web_hidden.json and web_hidden_songs.json.
    pub(super) hiding: Hidden,
    /// The queue's songs that play though by a hidden artist: it was started from their own
    /// page or album. Not those that joined after.
    pub(super) asked: HashSet<String>,
    /// The playlist the queue was started from, and its songs: not those that joined after.
    pub(super) list: Option<(String, HashSet<String>)>,
    /// How far each playlist was played, kept in web_lists.json, and the song last noted there.
    lists: Lists,
    noted: String,
    /// The playlist load that is a hidden artist's own, for its next pages.
    own_load: u64,
    /// The country picked for Explore's charts, until the player restarts.
    pub(super) charts: Option<String>,
}

impl State {
    pub fn load(dir: &Path) -> Self {
        let saved: Saved = read(&dir.join("web_library.json")).unwrap_or_default();
        apply_downloads(&saved);
        crate::ytm::set_podcasts(saved.podcasts);
        let titles: BTreeMap<String, String> = read(&dir.join("web_hidden_songs.json")).unwrap_or_default();
        let hiding = Hidden { songs: titles.keys().cloned().collect(), titles, artists: read(&dir.join("web_hidden.json")).unwrap_or_default() };
        Self { saved, hiding, lists: read(&dir.join("web_lists.json")).unwrap_or_default(), ..Self::default() }
    }
}

/// After `downloads::init`, which starts with the defaults.
fn apply_downloads(saved: &Saved) {
    downloads::set_format(FileFormat::from_key(&saved.format));
    // Retags the downloaded songs when it changes.
    downloads::set_file_lyrics(FileLyrics::from_key(&saved.lyrics));
    downloads::set_opus_as_ogg(saved.opus_as_ogg);
    downloads::set_opus_only(saved.opus_only);
    downloads::set_per_list(saved.per_list);
    downloads::set_per_artist(saved.per_artist);
}

/// Drop the songs `out` says, and each one's playlist entry id with it.
fn clean_list(tracks: &mut Vec<Track>, set_ids: &mut Vec<Option<String>>, out: &dyn Fn(&Track) -> bool) {
    let mut keep = tracks.iter().map(|t| !out(t));
    set_ids.retain(|_| keep.next().unwrap_or(true));
    tracks.retain(|t| !out(t));
}

fn clean_cards(cards: &mut Vec<Card>, out: &dyn Fn(&Track) -> bool) {
    cards.retain(|c| !matches!(&c.target, Target::Song(t) if out(t)));
}

fn clean_shelves(shelves: &mut [crate::model::Shelf], out: &dyn Fn(&Track) -> bool) {
    for shelf in shelves {
        match &mut shelf.kind {
            ShelfKind::Cards(cards) => clean_cards(cards, out),
            ShelfKind::Songs { tracks, .. } => tracks.retain(|t| !out(t)),
        }
    }
}

/// Take the songs `out` says out of an answer.
fn clean(response: &mut Resp, out: &dyn Fn(&Track) -> bool) {
    match response {
        Resp::Search(found) => {
            found.tracks.retain(|t| !out(t));
            found.top.take_if(|c| matches!(&c.target, Target::Song(t) if out(t)));
        }
        Resp::Suggest { hits, .. } => clean_cards(hits, out),
        Resp::Home(home) => clean_shelves(&mut home.shelves, out),
        Resp::HomeMore(page) => clean_shelves(&mut page.shelves, out),
        Resp::ListenAgain { page, .. } => clean_cards(&mut page.cards, out),
        Resp::ListenAgainMore { cards, .. } => clean_cards(cards, out),
        Resp::Mood(page) => clean_shelves(&mut page.shelves, out),
        Resp::Related { shelves: Some(shelves), .. } => clean_shelves(shelves, out),
        Resp::Explore(explore) => explore.top.retain(|t| !out(t)),
        Resp::Artist(page) => {
            page.top.retain(|t| !out(t));
            clean_cards(&mut page.videos, out);
            clean_cards(&mut page.library, out);
        }
        Resp::Collection { c, .. } => clean_list(&mut c.tracks, &mut c.set_ids, out),
        Resp::CollectionMore { tracks, set_ids, .. } => clean_list(tracks, set_ids, out),
        Resp::Uploads(tracks) | Resp::Radio { tracks, .. } => tracks.retain(|t| !out(t)),
        Resp::History(page) => page.tracks.retain(|t| !out(t)),
        Resp::HistoryMore { tracks, .. } => tracks.retain(|t| !out(t)),
        Resp::Suggestions { batch: Some(batch), .. } => batch.tracks.retain(|t| !out(t)),
        _ => {}
    }
}

/// A playlist's id goes with and without this in front.
fn list_id(id: &str) -> &str {
    id.strip_prefix("VL").unwrap_or(id)
}

fn param(query: &str, name: &str) -> String {
    url::form_urlencoded::parse(query.as_bytes()).find(|(k, _)| k == name).map(|(_, v)| v.into_owned()).unwrap_or_default()
}

impl Player {
    pub(super) fn library_start(&mut self) {
        let saved = &self.library.saved;
        self.backend.set_hide_explicit(saved.hide_explicit, saved.restricted);
    }

    /// Whether playback goes past `t`: hidden itself, or by a hidden artist.
    pub(super) fn skips(&self, t: &Track) -> bool {
        self.library.hiding.song(&t.id) || self.by_hidden_artist(t)
    }

    /// By a hidden artist, and not asked for as theirs.
    pub(super) fn by_hidden_artist(&self, t: &Track) -> bool {
        self.library.hiding.by_artist(t) && !self.library.asked.contains(&t.id)
    }

    /// The queue was just replaced, by a list of `by`'s when it is an album or an artist's
    /// page: a hidden artist's own songs, asked for there, aren't skipped.
    pub(super) fn note_asked(&mut self, by: &[Link]) {
        self.library.list = None;
        let own = self.library.hiding.owns(by, self.queue.items.iter());
        self.library.asked = if own { self.queue.items.iter().map(|t| t.id.clone()).collect() } else { HashSet::new() };
    }

    /// The queue is playlist `id` now, whose place is kept as it plays.
    pub(super) fn note_list(&mut self, id: &str) {
        if (1..=200).contains(&id.len()) {
            self.library.list = Some((list_id(id).to_owned(), self.queue.items.iter().map(|t| t.id.clone()).collect()));
            self.library.noted.clear();
        }
    }

    /// The song playlist `id`, which starts with `first`, was left at, if further on.
    pub(super) fn left_at(&self, id: &str, first: Option<&Track>) -> Option<&str> {
        self.library.lists.at(list_id(id)).filter(|at| first.is_some_and(|t| t.id != *at))
    }

    /// Take explicit songs, when hidden, and hidden artists' out of an answer before anything
    /// sees it. A hidden artist's own page, album or playlist still lists theirs.
    pub(super) fn library_clean(&mut self, response: &mut Resp) {
        let own = match response {
            Resp::Artist(page) => {
                let ids = artist_ids(&page.id, &page.name, page.channel_id.as_deref(), &page.top);
                let own = ids.iter().any(|id| self.library.hiding.artist(id));
                // Hidden from a song's menu, which knows only one of their ids: the others too.
                if own && !ids.iter().all(|id| self.library.hiding.artist(id)) {
                    self.hide_artist(&ids, &page.name, true);
                }
                own
            }
            Resp::Collection { load, c, .. } => {
                let own = self.library.hiding.owns(if c.is_album { &c.artists } else { &[] }, c.tracks.iter());
                if own {
                    self.library.own_load = *load;
                }
                own
            }
            // shortcut: as its first page was; look at it all again if such lists turn out mixed.
            Resp::CollectionMore { load, .. } => *load == self.library.own_load,
            _ => false,
        };
        let (explicit, hiding) = (self.library.saved.hide_explicit, &self.library.hiding);
        // Lists still show a hidden song, to be brought back from its menu.
        let radio = matches!(response, Resp::Radio { .. });
        if explicit || !hiding.artists.is_empty() || (radio && !hiding.songs.is_empty()) {
            clean(response, &|t| (explicit && t.explicit) || (!own && hiding.by_artist(t)) || (radio && hiding.song(&t.id)));
        }
    }

    fn hide_artist(&mut self, ids: &[String], name: &str, hide: bool) {
        self.library.hiding.set_artist(ids, name, hide);
        write(&self.dir.join("web_hidden.json"), &self.library.hiding.artists);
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
                    self.library_wait(Want::NewReleases, request, Req::Explore(Vec::new(), self.library.charts.clone()));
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
            // `ids`: those the page knows them by; `on` false brings them back.
            "/api/hide_artist" => {
                let ids: Vec<String> = body["ids"].as_array().into_iter().flatten().filter_map(Value::as_str).filter(|id| !id.is_empty() && id.len() <= 100).take(10).map(str::to_owned).collect();
                if ids.is_empty() {
                    reply(request, 400, &json!({ "error": "Which artist?" }));
                    return None;
                }
                // Named as their songs name them; a page without any sends its title.
                let known = self.known.values().flat_map(|t| &t.artists).find(|a| a.id.as_ref().is_some_and(|id| ids.contains(id))).map(|a| a.name.clone());
                let name = known.unwrap_or_else(|| body["name"].as_str().unwrap_or(&ids[0]).chars().take(200).collect());
                self.hide_artist(&ids, &name, body["on"] != false);
                reply(request, 200, &self.state());
            }
            "/api/hide_song" => {
                if id.is_empty() || id.len() > 100 {
                    reply(request, 400, &json!({ "error": "Which song?" }));
                    return None;
                }
                let title = || body["title"].as_str().unwrap_or(id).chars().take(200).collect();
                let track = Track { id: id.to_owned(), title: self.known.get(id).map_or_else(title, |t| t.title.clone()), ..Default::default() };
                self.library.hiding.set_song(&track, body["on"] != false);
                write(&self.dir.join("web_hidden_songs.json"), &self.library.hiding.titles);
                reply(request, 200, &self.state());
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
            ("opus_as_ogg", &mut saved.opus_as_ogg),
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
    pub(super) fn library_resp(&mut self, response: Resp) -> Option<Resp> {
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
                (self.found, self.found_by) = (tracks, Vec::new());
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
            Resp::Offline { .. } => self.library_fail("No internet connection."),
            _ => {}
        }
        Some(response)
    }

    /// Adds to what `/api/state` says.
    pub(super) fn library_state(&self, state: &mut Value) {
        let hiding = &self.library.hiding;
        state["hidden_songs"] = json!(hiding.titles.iter().map(|(id, title)| json!({ "id": id, "title": title })).collect::<Vec<_>>());
        // Each once, with all the ids they go by.
        state["hidden_artists"] = json!(hiding.artist_list().into_iter().map(|(main, name)| json!({
            "name": name,
            "ids": hiding.artists.iter().filter(|(_, (_, m))| m == main).map(|(id, _)| id).collect::<Vec<_>>(),
        })).collect::<Vec<_>>());
    }

    /// Runs after every event, at least twice a second.
    pub(super) fn library_tick(&mut self) {
        let (old, waiting): (Vec<_>, Vec<_>) = std::mem::take(&mut self.library.waiting).into_iter().partition(|(_, asked, _)| asked.elapsed() > Duration::from_secs(30));
        self.library.waiting = waiting;
        for (_, _, request) in old {
            reply(request, 504, &json!({ "error": "YouTube Music took too long." }));
        }
        // Not in a jam's shared queue, nor a song that only waits there.
        if !self.paused && !self.jam.open()
            && let (Some((list, songs)), Some(track)) = (&self.library.list, self.queue.current())
            && self.library.noted != track.id
            && songs.contains(&track.id)
        {
            self.library.noted.clone_from(&track.id);
            self.library.lists.note(list, &track.id);
            write(&self.dir.join("web_lists.json"), &self.library.lists);
        }
        // A song already queued, or restored from the last run, is passed over.
        if self.library.saved.hide_explicit && !self.paused && !self.jam.guest() && self.queue.current().is_some_and(|t| t.explicit) {
            if self.queue_next() {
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

#[cfg(test)]
mod tests {
    use super::*;

    /// What a hidden artist's songs leave a list with, entry ids kept in step.
    #[test]
    fn a_hidden_artists_songs_leave_lists() {
        let track = |id: &str, by: &str| Track { id: id.into(), artists: vec![Link { name: by.into(), id: Some(by.into()) }], ..Default::default() };
        let mut hiding = Hidden::default();
        hiding.set_artist(&["UC1".into()], "Artist", true);
        let out = |t: &Track| hiding.by_artist(t);
        let mut more = Resp::CollectionMore { id: String::new(), load: 1, tracks: vec![track("a", "UC1"), track("b", "UC2")], set_ids: vec![Some("1".into()), Some("2".into())], more: false, failed: false };
        clean(&mut more, &out);
        let Resp::CollectionMore { tracks, set_ids, .. } = more else { unreachable!() };
        assert_eq!((tracks.len(), tracks[0].id.as_str(), set_ids), (1, "b", vec![Some("2".to_owned())]));
        let mut radio = Resp::Radio { seed: String::new(), tracks: vec![track("a", "UC1"), track("b", "UC2")], chips: Vec::new(), mix: None, smart: true, ask: 0 };
        clean(&mut radio, &out);
        assert!(matches!(radio, Resp::Radio { tracks, .. } if tracks.len() == 1));
    }
}
