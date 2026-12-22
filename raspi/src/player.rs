//! The player behind the web dashboard: the queue, the requests and the jam.

mod play_queue;
pub(crate) mod local_source;
mod web_api;
mod web_auth;
mod web_browser;
mod web_devices;
mod web_jam;
mod web_library;
mod web_lyrics;
mod web_playback;
mod web_social;
mod web_sources;
mod web_transfer;

use crate::*;

use std::collections::HashMap;
use std::io::Read as _;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tiny_http::{Method, Request, Server};

use crate::audio::{AudioCmd, AudioEvent, AudioHandle};
use crate::backend::{Backend, Req, Resp};
use crate::model::Track;
use self::play_queue::{PlayQueue, Repeat, skip_to};
use self::web_api::{Settings, card_item, song, song_item};
use self::web_auth::Auth;

/// What a request left waiting wants from the core.
#[derive(PartialEq)]
enum Waiting {
    /// The words and the filter ("songs", "albums", …).
    Search(String, String),
    Suggest(String),
    Home(bool),
    /// The shelves further down Home.
    HomeMore,
    /// The account's picture.
    Photo,
    Library,
    /// A playlist or an album, by its load number.
    Playlist(u64),
    Artist(String),
    History,
    Lyrics(String),
    Rating(String),
    AddTo(String),
    SignIn,
    /// A Moods & genres category, by its params.
    Mood(String),
    Channels,
    SwitchChannel,
    /// A download, by the song's title.
    Download(String),
    /// A playlist change, by the playlist's id (a new one: by its title).
    Edit(String),
    /// An album or playlist saved to the library, or taken out.
    Saved,
}

/// What follows a long playlist's first page.
struct Rest {
    load: u64,
    liked: bool,
    /// The list's first song, to tell whether it is still the one `found` holds.
    first: Option<String>,
    rows: Vec<Value>,
    done: bool,
}

struct Player {
    backend: Backend,
    audio: AudioHandle,
    queue: PlayQueue<Track>,
    /// The last search's songs: playing one of them queues them all.
    found: Vec<Track>,
    // shortcut: every song ever searched is kept, for its cover; cap it if a run lasts weeks.
    known: HashMap<String, Track>,
    /// Covers of playlists, albums and artists, by their id.
    art: HashMap<String, String>,
    waiting: Vec<(Waiting, Instant, Request)>,
    loads: u64,
    generation: u64,
    paused: bool,
    loading: bool,
    /// The song ran out or failed: resuming starts it again.
    ended: bool,
    /// A stream that broke off was reopened once already.
    reopened: bool,
    /// Where the song on its way starts.
    from: Duration,
    error: Option<String>,
    dir: std::path::PathBuf,
    settings: Settings,
    /// The radio on its way: its ask, and whether to play on into it when it arrives.
    radio: Option<(u64, bool)>,
    asks: u64,
    /// SponsorBlock's segments for a song.
    segments: Option<(String, Vec<sponsorblock::Segment>)>,
    /// The queue or volume may have changed since web_state.json was written.
    dirty: bool,
    saved_at: Instant,
    /// The session the channels were listed in; a switch applies only in it.
    epoch: u64,
    /// The play ListenBrainz was last told of, and whether it has been counted.
    scrobbled: Option<(u64, bool)>,
    /// How far the downloads of whole lists are.
    downloading: Option<String>,
    transfer: Arc<transfer::Transfer>,
    jam: web_jam::Room,
    lyrics: web_lyrics::State,
    playback: web_playback::State,
    library: web_library::State,
    social: web_social::State,
    rest: Option<Rest>,
    devices: web_devices::State,
    browser: web_browser::Browser,
    /// A Last.fm sign-in waits for the listener to allow it.
    lastfm_pending: Arc<std::sync::atomic::AtomicBool>,
}

impl Player {
    /// `t` as the user's own sources are asked for it. Not in a jam: everyone there hears YouTube's recording.
    fn asked(&self, t: &Track) -> Option<crate::sources::Song> {
        if self.jam.open() { None } else { crate::sources::song(t) }
    }

    /// Start the queue's current song, as the interface does (ui/playback.rs).
    fn start(&mut self, at: Duration) {
        let Some(track) = self.queue.current().cloned() else { return };
        let (halt, song_of, song) = self.playback_starting(&track, at);
        self.audio.status.wanted_gen.store(self.generation, Ordering::Relaxed);
        self.audio.status.duration_ms.store(track.duration.map_or(0, |d| u64::from(d) * 1000), Ordering::Relaxed);
        self.audio.send(halt);
        self.audio.send(AudioCmd::Warm);
        (self.paused, self.loading, self.ended, self.error) = (false, true, false, None);
        self.from = at;
        if matches!(self.radio, Some((_, true))) {
            self.radio = None;
        }
        self.ask_segments();
        self.backend.request(Req::Play { video_id: track.id.clone(), generation: self.generation, at, report: at.is_zero(), song_of, song, ask: self.asked(&track) });
    }

    fn ask_segments(&self) {
        let Some(track) = self.queue.current() else { return };
        if self.settings.sponsorblock && self.segments.as_ref().is_none_or(|(id, _)| *id != track.id) {
            self.backend.request(Req::Segments { video_id: track.id.clone() });
        }
    }

    fn skip_segment(&mut self) {
        if !self.settings.sponsorblock || self.paused || self.loading || self.jam.guest() || self.playback_song_version() {
            return;
        }
        let (Some(track), Some((id, segments)), Some(duration)) = (self.queue.current(), &self.segments, self.audio.status.duration()) else { return };
        if *id != track.id {
            return;
        }
        let duration = duration.as_secs_f64();
        let spans: Vec<(f64, f64)> = segments.iter().filter(|s| s.fits(duration)).map(|s| (s.start, s.end)).collect();
        if let Some(end) = skip_to(&spans, self.audio.status.position().as_secs_f64(), self.from.as_secs_f64()) {
            // shortcut: reopens the stream at the segment's end, as seeking does; a short gap.
            self.start(Duration::from_secs_f64(end.min(duration - 0.5).max(0.0)));
        }
    }

    /// Ask for the current song's radio, which joins the queue when it arrives.
    fn ask_radio(&mut self, advance: bool) {
        let Some(track) = self.queue.current() else { return };
        let seed = track.id.clone();
        self.asks += 1;
        self.radio = Some((self.asks, advance));
        self.backend.request(Req::Radio { seed, song_of: None, smart: false, mix: None, ask: self.asks });
    }

    /// The song finished: the next one, or with autoplay its radio.
    fn advance(&mut self) {
        if self.jam.guest() {
            (self.paused, self.ended) = (true, true);
            self.jam.ran_out();
        } else if self.queue.repeat == Repeat::One || self.queue.next() {
            self.start_anew();
        } else if self.settings.autoplay {
            (self.loading, self.ended, self.from) = (true, true, Duration::ZERO);
            self.ask_radio(true);
        } else {
            (self.paused, self.ended) = (true, true);
        }
    }

    fn apply_settings(&self) {
        use audio::{eq, reverb::RoomSize, stereo};
        let s = &self.settings;
        let gains = s.eq.map(|g| g.clamp(-eq::MAX_DB, eq::MAX_DB));
        self.audio.set_eq(s.equalizer, &gains, s.no_clip, 0);
        self.audio.set_normalize(if s.normalize { audio::Normalize::Normal } else { audio::Normalize::Off });
        let crossfeed = stereo::Crossfeed::ALL[usize::from(s.crossfeed).min(stereo::Crossfeed::ALL.len() - 1)];
        self.audio.set_stereo(stereo::Settings { crossfeed, mono: s.mono, balance: s.balance.clamp(-100, 100) });
        self.audio.set_reverb(s.reverb.min(100), RoomSize::ALL[usize::from(s.room).min(RoomSize::ALL.len() - 1)], 0, false);
        // One speed for every song (ytm-rs 0.5.1 keeps one per song): the playing song's, which the next shares.
        let speed = self.audio.status.speed_arc();
        speed.set(s.speed.clamp(0.5, 2.0));
        speed.set_keep_pitch(s.keep_pitch);
        speed.set_pitch(s.pitch.clamp(-12, 12));
        self.audio.set_skip_silence(s.skip_silence);
        self.audio.set_pause_fade(s.pause_fade);
    }

    /// The settings as the page gets them, with the equalizer presets to pick from.
    fn settings_body(&self) -> Value {
        let mut body = json!(self.settings);
        body["presets"] = json!(audio::eq::PRESETS.map(|(name, _)| name));
        body["preset"] = json!(audio::eq::preset_name(&self.settings.eq));
        body
    }

    /// Tell ListenBrainz and Last.fm what plays, and count it at half the song or 4 minutes
    /// (ui/integrations.rs).
    fn scrobble(&mut self) {
        let (lastfm, brainz) = (lastfm::user().is_some(), listenbrainz::user().is_some());
        if self.paused || self.loading || self.ended || !(lastfm || brainz) {
            return;
        }
        let Some(t) = self.queue.current() else { return };
        let position = self.audio.status.position();
        let length = Duration::from_millis(self.audio.status.duration_ms.load(Ordering::Relaxed));
        let due = length >= Duration::from_secs(30) && position >= (length / 2).min(Duration::from_secs(240));
        let counted = self.scrobbled.filter(|(generation, _)| *generation == self.generation).map(|(_, done)| done);
        if t.artists.is_empty() || counted == Some(true) || (counted == Some(false) && !due) {
            return;
        }
        let play = lastfm::Scrobble {
            artist: t.artists[0].name.clone(),
            track: lyrics::scrobble_title(&t.title),
            album: t.album.as_ref().map(|a| a.name.clone()),
            duration: (!length.is_zero()).then_some(length.as_secs() as u32),
            timestamp: unix_secs() as i64 - position.as_secs() as i64,
        };
        let listen = listenbrainz::Listen {
            artist: t.artist_line(),
            track: play.track.clone(),
            album: play.album.clone(),
            duration: play.duration,
            timestamp: play.timestamp,
            video_id: t.id.clone(),
        };
        let http = self.backend.http();
        // As in the app: a play picked up past the mark was counted before.
        self.scrobbled = Some((self.generation, due));
        if counted.is_none() {
            if lastfm {
                self.backend.spawn(lastfm::now_playing(&http, &play));
            }
            if brainz {
                self.backend.spawn(listenbrainz::now_playing(&http, &listen));
            }
        } else {
            if lastfm {
                self.backend.spawn(lastfm::scrobble(&http, play));
            }
            if brainz {
                self.backend.spawn(listenbrainz::listen(&http, listen));
            }
        }
    }

    fn save(&mut self) {
        // shortcut: written at most every 2 s (SD card); a power cut loses what came after.
        if self.dirty && self.saved_at.elapsed() >= Duration::from_secs(2) {
            (self.dirty, self.saved_at) = (false, Instant::now());
            web_api::save_state(&self.dir, &self.queue.items, self.queue.at, self.audio.volume());
        }
    }

    fn remember(&mut self, track: &Track) {
        if let Some(album) = track.album.as_ref().and_then(|a| a.id.clone())
            && let Some(url) = model::pick(&track.thumbs, 226)
        {
            self.art.entry(album).or_insert_with(|| url.to_owned());
        }
        self.known.insert(track.id.clone(), track.clone());
    }

    /// A card as the page's item, remembered so its cover (and playing it) works.
    fn item(&mut self, card: &model::Card) -> Value {
        match &card.target {
            model::Target::Song(track) => self.remember(track),
            model::Target::Album(id) | model::Target::Playlist(id) | model::Target::Artist(id) => {
                if let Some(url) = model::pick(&card.thumbs, 226) {
                    self.art.insert(id.clone(), url.to_owned());
                }
            }
        }
        card_item(card)
    }

    fn section(&mut self, sections: &mut Vec<Value>, title: &str, cards: &[model::Card]) {
        if !cards.is_empty() {
            let items: Vec<Value> = cards.iter().map(|c| self.item(c)).collect();
            sections.push(json!({ "title": title, "items": items }));
        }
    }

    fn song_section(&mut self, sections: &mut Vec<Value>, title: &str, tracks: &[Track]) {
        if !tracks.is_empty() {
            for track in tracks {
                self.remember(track);
            }
            // `rows`: the page lays songs out in columns of this many, as the app's grid.
            sections.push(json!({ "title": title, "rows": 4, "items": tracks.iter().map(song_item).collect::<Vec<_>>() }));
        }
    }

    fn start_anew(&mut self) {
        self.reopened = false;
        self.start(Duration::ZERO);
    }

    fn pause(&mut self) {
        self.paused = true;
        self.audio.send(AudioCmd::Pause);
    }

    fn resume(&mut self) {
        if let Some(at) = self.playback.resume_at.take() {
            return self.start(at);
        }
        if self.ended {
            return self.start_anew();
        }
        self.paused = false;
        self.audio.send(AudioCmd::Resume);
    }

    fn skip(&mut self) {
        if self.queue.next() {
            self.playback_skip();
        } else if self.settings.autoplay {
            self.ask_radio(true);
        }
    }

    fn previous(&mut self) {
        if self.audio.status.position() <= Duration::from_secs(3) {
            self.queue.prev();
        }
        self.start_anew();
    }

    fn shuffle(&mut self) {
        self.playback_shuffle();
    }

    fn seek(&mut self, to: f64) -> bool {
        let length = self.audio.status.duration_ms.load(Ordering::Relaxed) as f64 / 1000.0;
        if self.queue.current().is_none() || !(0.0..length).contains(&to) {
            return false;
        }
        let paused = self.paused;
        // Reopened there: the decoder a song starts with can't be moved.
        self.start(Duration::from_secs_f64(to));
        self.paused = paused;
        true
    }

    /// A song that fails to open or play gets one more try, from where it was, before the
    /// error is shown. `reopened` is cleared when a song is started anew.
    fn retry_or_fail(&mut self, message: String, at: Duration) {
        if self.reopened || self.ended {
            return self.fail(message);
        }
        log::warn!("{message}; trying again");
        self.reopened = true;
        self.start(at);
    }

    fn fail(&mut self, message: String) {
        log::warn!("{message}");
        (self.loading, self.paused, self.ended, self.error) = (false, true, true, Some(message));
    }

    fn state(&self) -> Value {
        let status = &self.audio.status;
        let position = if self.loading { self.from.as_secs_f64() } else { status.position_smooth().as_secs_f64() };
        let mut state = json!({
            "signed_in": self.backend.signed_in_now(),
            "track": self.queue.current().map(song),
            "playing": !self.paused && self.queue.current().is_some(),
            "loading": self.loading,
            "position": position,
            "duration": status.duration_ms.load(Ordering::Relaxed) as f64 / 1000.0,
            "volume": self.audio.volume(),
            "index": self.queue.at,
            "queue": self.queue.items.iter().map(|t| {
                let mut row = song(t);
                row["by"] = json!(self.jam.added_by(&t.id));
                row
            }).collect::<Vec<_>>(),
            "repeat": match self.queue.repeat {
                Repeat::Off => "off",
                Repeat::All => "all",
                Repeat::One => "one",
            },
            "error": self.error,
            // What is playing, as the desktop's Song info says it ("FLAC · 24-bit · 96 kHz"), and whose it is.
            "quality": status.stream_info(self.generation).map(|i| json!({ "text": i.full(), "lossless": i.codec.lossless(), "source": match i.origin { crate::quality::Origin::Source { name } => Some(name), _ => None } })),
            "lyrics_rev": self.lyrics.rev,
            "rating": self.rating(),
            "downloading": self.downloading,
            "jam": self.jam.state(),
        });
        self.playback_state(&mut state);
        self.library_state(&mut state);
        self.social_state(&mut state);
        state
    }

    fn audio_event(&mut self, event: AudioEvent) {
        match event {
            AudioEvent::Started { generation } if generation == self.generation => {
                self.loading = false;
                // Paused while it was still on its way.
                if self.paused {
                    self.audio.send(AudioCmd::Pause);
                }
            }
            AudioEvent::Finished { generation } if generation == self.generation => {
                if !self.playback_slept() {
                    self.advance();
                }
                self.dirty = true;
            }
            AudioEvent::Ending { generation } => self.playback_ending(generation),
            AudioEvent::PrepareNext { generation } => self.playback_prepare_next(generation),
            AudioEvent::GaplessAdvanced { generation } => self.playback_gapless_advanced(generation),
            AudioEvent::Interrupted { generation, at, .. } if generation == self.generation => {
                if self.reopened {
                    self.fail("The stream broke off.".to_owned());
                } else {
                    self.reopened = true;
                    self.start(at);
                }
            }
            AudioEvent::Error(e) => self.retry_or_fail(e, self.audio.status.position_smooth()),
            _ => {}
        }
    }

    fn response(&mut self, response: Resp) {
        let Some(response) = self.playback_resp(response) else { return };
        let Some(response) = self.library_resp(response) else { return };
        let Some(response) = self.social_resp(response) else { return };
        match response {
            Resp::Search(found) => {
                self.match_local_found(&found);
                let all = Waiting::Search(found.query.clone(), "all".to_owned());
                if self.waiting.iter().any(|(w, ..)| *w == all) {
                    for track in &found.tracks {
                        self.remember(track);
                    }
                    self.found = found.tracks.clone();
                    let top = found.top.as_ref().map(|c| self.item(c));
                    let tracks: Vec<Value> = found.tracks.iter().take(4).map(song).collect();
                    let [artists, albums, playlists] = [&found.artists, &found.albums, &found.playlists].map(|cards| cards.iter().map(|c| self.item(c)).collect::<Vec<_>>());
                    self.answer(&all, 200, &json!({ "top": top, "tracks": tracks, "artists": artists, "albums": albums, "playlists": playlists }));
                }
                let songs = Waiting::Search(found.query.clone(), "songs".to_owned());
                if self.waiting.iter().any(|(w, ..)| *w == songs) {
                    self.list(&songs, None, found.tracks);
                }
                let either = |all: Vec<model::Card>, few: Vec<model::Card>| if all.is_empty() { few } else { all };
                let mut community = found.community;
                let mut playlists = either(found.all_playlists, found.playlists);
                playlists.append(&mut community);
                for (filter, cards) in [("albums", either(found.all_albums, found.albums)), ("artists", either(found.all_artists, found.artists)), ("playlists", playlists)] {
                    let want = Waiting::Search(found.query.clone(), filter.to_owned());
                    if self.waiting.iter().any(|(w, ..)| *w == want) {
                        let items: Vec<Value> = cards.iter().map(|c| self.item(c)).collect();
                        self.answer(&want, 200, &json!({ "items": items }));
                    }
                }
            }
            Resp::Suggest { query, terms, hits, .. } => {
                let terms: Vec<&str> = terms.iter().map(|s| s.text.as_str()).collect();
                let hits: Vec<Value> = hits.iter().take(4).map(|c| self.item(c)).collect();
                let body = json!({ "suggestions": terms, "hits": hits });
                self.answer(&Waiting::Suggest(query), 200, &body);
            }
            Resp::Home(home) => {
                let sections = self.home_sections(&home.shelves);
                let chips: Vec<Value> = home.chips.iter().map(|c| json!({ "title": c.title, "params": c.params, "selected": c.selected })).collect();
                self.answer(&Waiting::Home(false), 200, &json!({ "chips": chips, "sections": sections, "more": home.continuation }));
            }
            Resp::HomeMore(page) => {
                let sections = self.home_sections(&page.shelves);
                self.answer(&Waiting::HomeMore, 200, &json!({ "sections": sections, "more": page.continuation }));
            }
            Resp::Explore(explore) => {
                let mut sections = Vec::new();
                self.section(&mut sections, "New albums and singles", &explore.new_albums);
                self.section(&mut sections, "Charts", &explore.charts);
                self.song_section(&mut sections, "Top songs", &explore.top);
                for group in &explore.moods {
                    let moods: Vec<Value> = group.moods.iter().map(|m| json!({ "title": m.title, "params": m.params, "color": format!("#{:06x}", m.color & 0x00ff_ffff) })).collect();
                    sections.push(json!({ "title": group.title, "moods": moods }));
                }
                self.answer(&Waiting::Home(true), 200, &json!({ "sections": sections }));
            }
            Resp::Mood(page) => {
                let mut sections = Vec::new();
                for shelf in &page.shelves {
                    match &shelf.kind {
                        model::ShelfKind::Cards(cards) => self.section(&mut sections, &shelf.title, cards),
                        model::ShelfKind::Songs { tracks, .. } => self.song_section(&mut sections, &shelf.title, tracks),
                    }
                }
                self.answer(&Waiting::Mood(page.params), 200, &json!({ "title": page.title, "sections": sections }));
            }
            Resp::Artist(page) => {
                let mut sections = Vec::new();
                self.song_section(&mut sections, "Top songs", &page.top);
                // The page's Play button queues these.
                self.found = page.top.clone();
                for shelf in &page.releases {
                    self.section(&mut sections, &shelf.title, &shelf.cards);
                }
                self.section(&mut sections, "Videos", &page.videos);
                self.section(&mut sections, "From your library", &page.library);
                self.section(&mut sections, "Playlists", &page.playlists);
                self.section(&mut sections, "Fans might also like", &page.similar);
                if let Some(url) = model::pick(&page.banner, 226) {
                    self.art.entry(page.id.clone()).or_insert_with(|| url.to_owned());
                }
                let banner = model::pick(&page.banner, 1080).map(|url| self.art.insert(format!("banner-{}", page.id), url.to_owned())).is_some();
                let body = json!({ "title": page.name, "sections": sections, "banner": banner, "subscribers": page.subscribers, "monthly": page.monthly_audience });
                self.answer(&Waiting::Artist(page.id), 200, &body);
            }
            Resp::History(tracks) => self.list(&Waiting::History, None, tracks),
            Resp::Lyrics { video_id, lyrics, .. } => self.lyrics_arrived(video_id, lyrics),
            Resp::LyricsExtras { video_id, source, target, extras, generation } => self.extras_arrived(video_id, source, target, extras, generation),
            Resp::Link { to, found, .. } => self.link_arrived(to, found),
            Resp::Radio { tracks, ask, .. } => {
                let Some((_, advance)) = self.radio.filter(|(asked, _)| *asked == ask) else { return };
                self.radio = None;
                for track in tracks {
                    if !self.queue.items.iter().any(|t| t.id == track.id) {
                        self.remember(&track);
                        self.queue.items.push(track);
                    }
                }
                if advance {
                    let paused = self.paused;
                    if self.queue.next() {
                        self.start_anew();
                        self.paused = paused;
                    } else {
                        (self.loading, self.paused, self.ended) = (false, true, true);
                    }
                }
                self.dirty = true;
            }
            Resp::RadioFailed { ask } => {
                if let Some((_, advance)) = self.radio.filter(|(asked, _)| *asked == ask) {
                    self.radio = None;
                    if advance {
                        (self.loading, self.paused, self.ended) = (false, true, true);
                    }
                }
            }
            Resp::Segments { video_id, segments } => self.segments = Some((video_id, segments)),
            // What `ask_rating` asked for. A click made meanwhile is newer, so it stays.
            Resp::SongRating { video_id, rating: Some(rating), .. } => {
                self.devices.liked.entry(video_id).or_insert(match rating {
                    crate::ytm::SongRating::Like => Some(true),
                    crate::ytm::SongRating::Dislike => Some(false),
                    crate::ytm::SongRating::Indifferent => None,
                });
                self.dirty = true;
            }
            // Right after a restart the first ask often fails (sign-in not settled): try again, three times at most.
            Resp::SongRating { video_id, round, rating: None } if round < 3 && self.queue.current().is_some_and(|t| t.id == video_id) => {
                self.backend.request(Req::SongRating { video_id, round: round + 1 });
            }
            Resp::Liked { video_id, .. } => self.rated(video_id, true),
            Resp::LikedMany { failed, .. } => {
                for id in failed {
                    self.rated(id, false);
                }
            }
            Resp::Disliked { video_id, ok, .. } | Resp::RatingRemoved { video_id, ok, .. } => self.rated(video_id, ok),
            Resp::AddedToPlaylist { id, error, .. } => {
                let (status, body) = match error {
                    Some(e) => (502, json!({ "error": e })),
                    None => (200, json!({})),
                };
                self.answer(&Waiting::AddTo(id), status, &body);
            }
            Resp::AlreadyInPlaylist { id, .. } => self.answer(&Waiting::AddTo(id), 200, &json!({})),
            Resp::Collection { load, c, more } => {
                for track in &c.tracks {
                    self.remember(track);
                }
                let liked = c.id.trim_start_matches("VL") == "LM";
                if liked {
                    self.devices.liked.extend(c.tracks.iter().map(|t| (t.id.clone(), Some(true))));
                }
                // Each song's place in the playlist, for taking it out or moving it.
                let tracks: Vec<Value> = c
                    .tracks
                    .iter()
                    .enumerate()
                    .map(|(i, t)| {
                        let mut row = song(t);
                        row["set_id"] = json!(c.set_ids.get(i).cloned().flatten());
                        row
                    })
                    .collect();
                let body = json!({ "title": c.title, "id": c.id, "album": c.is_album, "owned": c.owned && !c.is_album, "description": c.description, "tracks": tracks, "more": more.then_some(load) });
                if more {
                    self.rest = Some(Rest { load, liked, first: c.tracks.first().map(|t| t.id.clone()), rows: Vec::new(), done: false });
                }
                self.found = c.tracks;
                self.answer(&Waiting::Playlist(load), 200, &body);
            }
            Resp::CollectionMore { load, tracks, set_ids, more, .. } => {
                for track in &tracks {
                    self.remember(track);
                }
                let Some(rest) = self.rest.as_mut().filter(|r| r.load == load) else { return };
                for (i, t) in tracks.iter().enumerate() {
                    let mut row = song(t);
                    row["set_id"] = json!(set_ids.get(i).cloned().flatten());
                    rest.rows.push(row);
                }
                rest.done = !more;
                if rest.liked {
                    self.devices.liked.extend(tracks.iter().map(|t| (t.id.clone(), Some(true))));
                }
                // Playing one still queues them all, unless another list was opened since.
                if self.found.first().map(|t| &t.id) == rest.first.as_ref() {
                    self.found.extend(tracks);
                }
            }
            Resp::PlaylistCreated { id, title, .. } => self.answer(&Waiting::Edit(title), 200, &json!({ "id": id })),
            Resp::PlaylistChanged { id, change: crate::backend::PlaylistChange::SavedToLibrary } => {
                self.answer(&Waiting::Edit(id), 200, &json!({}));
                self.answer(&Waiting::Saved, 200, &json!({}));
            }
            Resp::PlaylistChanged { id, .. } => self.answer(&Waiting::Edit(id), 200, &json!({})),
            Resp::RemovedFromLibrary { result, .. } => match result {
                Ok(_) => self.answer(&Waiting::Saved, 200, &json!({})),
                Err(error) => self.answer(&Waiting::Saved, 502, &json!({ "error": error })),
            },
            Resp::Subscribed { channel_id, ok, .. } => {
                let (status, body) = if ok { (200, json!({})) } else { (502, json!({ "error": "The subscription didn't change." })) };
                self.answer(&Waiting::Edit(channel_id), status, &body);
            }
            Resp::RemoveFailed { id, error, .. } => self.answer(&Waiting::Edit(id), 502, &json!({ "error": error })),
            Resp::PlaylistMoved { id, ok, .. } => {
                let (status, body) = if ok { (200, json!({})) } else { (502, json!({ "error": "The song didn't move." })) };
                self.answer(&Waiting::Edit(id), status, &body);
            }
            // It doesn't say which: every change waiting hears of it.
            Resp::DeleteFailed { error } => {
                let (failed, waiting): (Vec<_>, Vec<_>) = std::mem::take(&mut self.waiting).into_iter().partition(|(w, ..)| matches!(w, Waiting::Edit(_)));
                self.waiting = waiting;
                for (_, _, request) in failed {
                    reply(request, 502, &json!({ "error": error }));
                }
            }
            Resp::Downloads(runs) => {
                let (done, total) = runs.iter().filter(|r| !r.finished() && !r.cancelled).fold((0, 0), |(d, t), r| (d + r.done, t + r.total));
                self.downloading = (total > 0).then(|| format!("Downloading {done} of {total}"));
                let failed: usize = runs.iter().filter(|r| r.finished()).map(|r| r.failed.len()).sum();
                if failed > 0 {
                    self.error = Some(format!("Downloads that failed: {failed}"));
                }
            }
            Resp::Library(library) => {
                let playlists: Vec<Value> = library
                    .playlists
                    .iter()
                    .filter_map(|card| {
                        let model::Target::Playlist(id) = &card.target else { return None };
                        if let Some(url) = model::pick(&card.thumbs, 226) {
                            self.art.insert(id.clone(), url.to_owned());
                        }
                        Some(json!({ "id": id, "title": card.title, "subtitle": card.subtitle }))
                    })
                    .collect();
                let body = if library.playlists_failed { json!({ "error": "Your playlists didn't load. Try again." }) } else { json!({ "playlists": playlists }) };
                self.answer(&Waiting::Library, if library.playlists_failed { 502 } else { 200 }, &body);
            }
            Resp::LoggedIn(true) => self.answer(&Waiting::SignIn, 200, &json!({})),
            Resp::Account { photo, .. } => {
                let found = photo.map(|url| self.art.insert("account".to_owned(), url)).is_some() || self.art.contains_key("account");
                self.answer(&Waiting::Photo, 200, &json!({ "photo": found }));
            }
            Resp::Channels(channels) => {
                self.epoch = channels.epoch;
                let list: Vec<Value> = channels.list.iter().map(|c| json!({ "name": c.name, "page_id": c.page_id, "current": c.page_id == channels.current })).collect();
                let body = json!({ "signed_in": true, "listenbrainz": listenbrainz::user(), "lastfm": lastfm::user(), "lastfm_available": lastfm::available(), "channels": list });
                self.answer(&Waiting::Channels, 200, &body);
            }
            Resp::SwitchedChannel { error, .. } => {
                let (status, body) = match error {
                    Some(e) => (502, json!({ "error": e })),
                    None => (200, json!({})),
                };
                self.answer(&Waiting::SwitchChannel, status, &body);
            }
            Resp::Downloaded { title, .. } => self.answer(&Waiting::Download(title), 200, &json!({})),
            Resp::LoadFailed { load, .. } => self.answer(&Waiting::Playlist(load), 502, &json!({ "error": "That list didn't load." })),
            Resp::PlayError { generation, msg, .. } if generation == self.generation => self.retry_or_fail(msg, self.from),
            Resp::Error(e) => self.fail_waiting(&e),
            Resp::Offline => self.fail_waiting("No internet connection."),
            _ => {}
        }
    }

    fn home_sections(&mut self, shelves: &[model::Shelf]) -> Vec<Value> {
        let mut sections = Vec::new();
        for shelf in shelves {
            let before = sections.len();
            match &shelf.kind {
                model::ShelfKind::Cards(cards) => self.section(&mut sections, &shelf.title, cards),
                model::ShelfKind::Songs { tracks, .. } => self.song_section(&mut sections, &shelf.title, tracks),
            }
            if let Some(section) = sections.get_mut(before) {
                section["strapline"] = json!(shelf.strapline.as_ref().filter(|_| !shelf.own));
                section["speed_dial"] = json!(shelf.speed_dial);
            }
        }
        sections
    }

    fn fail_waiting(&mut self, message: &str) {
        log::warn!("{message}");
        for (_, _, request) in std::mem::take(&mut self.waiting) {
            reply(request, 502, &json!({ "error": message }));
        }
    }

    fn rated(&mut self, id: String, ok: bool) {
        let (status, body) = if ok { (200, self.state()) } else { (502, json!({ "error": "The rating didn't save." })) };
        self.answer(&Waiting::Rating(id), status, &body);
    }

    fn answer(&mut self, want: &Waiting, status: u16, body: &Value) {
        let (answered, waiting): (Vec<_>, Vec<_>) = std::mem::take(&mut self.waiting).into_iter().partition(|(w, ..)| w == want);
        self.waiting = waiting;
        for (_, _, request) in answered {
            reply(request, status, body);
        }
    }

    /// Songs a page asked for: playing one of them queues them all.
    fn list(&mut self, want: &Waiting, title: Option<String>, tracks: Vec<Track>) {
        for track in &tracks {
            self.remember(track);
        }
        let body = json!({ "title": title, "tracks": tracks.iter().map(song).collect::<Vec<_>>() });
        self.found = tracks;
        self.answer(want, 200, &body);
    }

    fn wait(&mut self, want: Waiting, request: Request, ask: Req) {
        self.waiting.push((want, Instant::now(), request));
        self.backend.request(ask);
    }

    fn drop_old_requests(&mut self) {
        let (old, waiting): (Vec<_>, Vec<_>) = std::mem::take(&mut self.waiting).into_iter().partition(|(want, asked, _)| {
            // A download on a slow line takes its time.
            asked.elapsed() > Duration::from_secs(if matches!(want, Waiting::Download(_)) { 300 } else { 30 })
        });
        self.waiting = waiting;
        for (_, _, request) in old {
            reply(request, 504, &json!({ "error": "YouTube Music took too long." }));
        }
    }

    fn handle(&mut self, request: Request, covers: &tokio::runtime::Runtime, http: &reqwest::Client) {
        let url = request.url().to_owned();
        let (path, query) = url.split_once('?').unwrap_or((&url, ""));
        let get = *request.method() == Method::Get;
        let param = |name: &str| url::form_urlencoded::parse(query.as_bytes()).find(|(k, _)| k == name).map(|(_, v)| v.trim().to_owned()).unwrap_or_default();
        let request = if get {
            let Some(request) = self.playback_get(request, path, query) else { return };
            let Some(request) = self.library_get(request, path, query) else { return };
            let Some(request) = self.social_get(request, path, query) else { return };
            request
        } else {
            request
        };
        let mut request = request;
        if get && path == "/api/search" {
            let words = param("q");
            if words.is_empty() {
                return reply(request, 400, &json!({ "error": "Type something to search for." }));
            }
            let filter = Some(param("filter")).filter(|f| !f.is_empty()).unwrap_or_else(|| "songs".to_owned());
            if !["all", "songs", "albums", "artists", "playlists"].contains(&filter.as_str()) {
                return reply(request, 400, &json!({ "error": "Unknown filter." }));
            }
            return self.wait(Waiting::Search(words.clone(), filter), request, Req::Search(words));
        }
        if get && path == "/api/suggest" {
            let words = param("q");
            if words.is_empty() {
                return reply(request, 200, &json!({ "suggestions": [] }));
            }
            return self.wait(Waiting::Suggest(words.clone()), request, Req::Suggest { query: words, round: 0 });
        }
        if get && path == "/api/home" {
            // `more`: the token for the shelves further down.
            let more = param("more");
            if !more.is_empty() {
                return self.wait(Waiting::HomeMore, request, Req::HomeMore(more, false));
            }
            let explore = param("explore") == "1";
            // `params`: the mood chip picked above Home.
            let mood = Some(param("params")).filter(|p| !p.is_empty());
            let ask = if explore { Req::Explore(Vec::new()) } else { Req::Home(mood, false) };
            return self.wait(Waiting::Home(explore), request, ask);
        }
        if get && (path == "/api/album" || path == "/api/artist") {
            let id = param("id");
            if id.is_empty() {
                return reply(request, 400, &json!({ "error": "Which one?" }));
            }
            if path == "/api/artist" {
                return self.wait(Waiting::Artist(id.clone()), request, Req::Artist(id));
            }
            self.loads += 1;
            return self.wait(Waiting::Playlist(self.loads), request, Req::Album { id, load: self.loads });
        }
        if get && path == "/api/mood" {
            let params = param("id");
            if params.is_empty() {
                return reply(request, 400, &json!({ "error": "Which one?" }));
            }
            return self.wait(Waiting::Mood(params.clone()), request, Req::Mood(params));
        }
        if get && path == "/api/history" {
            if !self.backend.signed_in_now() {
                return reply(request, 403, &json!({ "error": "Sign in to see your history." }));
            }
            return self.wait(Waiting::History, request, Req::History);
        }
        if get && path == "/api/lyrics" {
            return self.lyrics_get(request);
        }
        if get && path == "/api/browser" {
            let browser = self.browser.shared.clone();
            let mut shared = browser.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(cookie) = shared.cookie.take() {
                self.transfer.set_cookie(Some(cookie), &self.backend);
                return reply(request, 200, &json!({ "done": true }));
            }
            return reply(request, 200, &json!({ "running": shared.running, "seq": shared.seq, "error": shared.error }));
        }
        if get && path == "/api/browser/frame" {
            let frame = self.browser.shared.lock().unwrap_or_else(|e| e.into_inner()).frame.clone();
            return web_auth::send(request, 200, "image/jpeg", frame, "no-store");
        }
        if get && path == "/api/speaker" {
            return reply(request, 200, &speaker_state());
        }
        if get && path == "/api/outputs" {
            return reply(request, 200, &self.outputs());
        }
        if get && let Some(id) = path.strip_prefix("/api/local/cover/") {
            return match local_source::cover(id) {
                Some((bytes, mime)) => web_auth::send(request, 200, mime, bytes, "private, max-age=86400"),
                None => web_auth::send(request, 404, "text/plain", b"No cover".to_vec(), "no-store"),
            };
        }
        if get && path == "/api/local" {
            return reply(request, 200, &local_source::library());
        }
        if get && path == "/api/sources" {
            return reply(request, 200, &web_sources::list());
        }
        if get && path == "/api/settings" {
            return reply(request, 200, &self.settings_body());
        }
        // Asked when the page finds itself signed in; then served as /api/cover/account.
        if get && path == "/api/photo" {
            self.art.remove("account");
            if !self.backend.signed_in_now() {
                return reply(request, 200, &json!({ "photo": false }));
            }
            return self.wait(Waiting::Photo, request, Req::Account);
        }
        if get && path == "/api/account" {
            if !self.backend.signed_in_now() {
                return reply(request, 200, &json!({ "signed_in": false, "listenbrainz": listenbrainz::user(), "lastfm": lastfm::user(), "lastfm_available": lastfm::available(), "channels": [] }));
            }
            return self.wait(Waiting::Channels, request, Req::Channels);
        }
        if get && path == "/api/downloads" {
            let tracks = downloads::all();
            for track in &tracks {
                self.remember(track);
            }
            let body = json!({ "title": "Downloads", "tracks": tracks.iter().map(song).collect::<Vec<_>>() });
            self.found = tracks;
            return reply(request, 200, &body);
        }
        if get && path == "/api/spotify" {
            return reply(request, 200, &self.spotify());
        }
        if get && path == "/api/library" {
            return self.wait(Waiting::Library, request, Req::Library);
        }
        if get && path == "/api/playlist_more" {
            let (load, from) = (param("load").parse().unwrap_or(0), param("from").parse().unwrap_or(0));
            let body = match self.rest.as_ref().filter(|r| r.load == load) {
                Some(rest) => json!({ "tracks": rest.rows.get(from..).unwrap_or_default(), "done": rest.done }),
                // Another list took its place.
                None => json!({ "tracks": [], "done": true }),
            };
            return reply(request, 200, &body);
        }
        if get && path == "/api/playlist" {
            let id = url::form_urlencoded::parse(query.as_bytes()).find(|(k, _)| k == "id").map(|(_, v)| v.into_owned()).unwrap_or_default();
            if id.is_empty() {
                return reply(request, 400, &json!({ "error": "Which playlist?" }));
            }
            self.loads += 1;
            return self.wait(Waiting::Playlist(self.loads), request, Req::Playlist { id, load: self.loads, stream: true });
        }
        if get && let Some(id) = path.strip_prefix("/api/cover/") {
            if let Some(file) = id.strip_prefix("local-") {
                return match local_source::cover(file) {
                    Some((bytes, mime)) => web_auth::send(request, 200, mime, bytes, "private, max-age=86400"),
                    None => web_auth::send(request, 404, "text/plain", b"No cover".to_vec(), "no-store"),
                };
            }
            let listed = self.known.get(id).and_then(|t| model::pick(&t.thumbs, 226)).or_else(|| self.art.get(id).map(String::as_str));
            // An artist's banner is wide and drawn large; everything else is a small square.
            let Some(url) = listed.map(|u| if id.starts_with("banner-") { model::sized_for(u, 1080, true) } else { model::sized(u, 226) }) else {
                return reply(request, 404, &json!({ "error": "No cover." }));
            };
            let http = http.clone();
            covers.spawn(async move {
                let image = async {
                    let response = http.get(url).timeout(Duration::from_secs(10)).send().await?.error_for_status()?;
                    let kind = response.headers().get("content-type").and_then(|v| v.to_str().ok()).unwrap_or("image/jpeg").to_owned();
                    anyhow::Ok((kind, response.bytes().await?.to_vec()))
                };
                match image.await {
                    Ok((kind, bytes)) => {
                        web_auth::send(request, 200, &kind, bytes, "private, max-age=86400");
                    }
                    Err(e) => {
                        log::info!("cover: {e:#}");
                        reply(request, 502, &json!({ "error": "The cover didn't load." }));
                    }
                }
            });
            return;
        }
        // Every rating heard so far, for the thumbs beside listed songs.
        if get && path == "/api/ratings" {
            return reply(request, 200, &self.ratings());
        }
        if get && path == "/api/state" {
            return reply(request, 200, &self.state());
        }
        if *request.method() != Method::Post {
            return reply(request, 404, &json!({ "error": "Not found." }));
        }
        let mut body = String::new();
        // A pasted cookie runs to several KB; a long list's ids to more.
        let _ = request.as_reader().take(128 * 1024).read_to_string(&mut body);
        let body: Value = serde_json::from_str(&body).unwrap_or_default();
        let id = body["id"].as_str().unwrap_or_default();
        self.dirty = true;
        let Some(request) = self.playback_post(request, path, &body) else { return };
        let Some(request) = self.library_post(request, path, &body) else { return };
        let Some(request) = self.social_post(request, path, &body) else { return };
        if path.starts_with("/api/spotify/") {
            return match self.spotify_post(path, &body) {
                Ok(()) => reply(request, 200, &self.spotify()),
                Err((status, error)) => reply(request, status, &json!({ "error": error })),
            };
        }
        if path.starts_with("/api/playlist/") {
            return self.edit_playlist(request, path, &body);
        }
        let transport = ["/api/play", "/api/queue", "/api/pause", "/api/resume", "/api/next", "/api/prev", "/api/seek", "/api/radio", "/api/shuffle", "/api/repeat", "/api/remove"];
        if self.jam.guest() && transport.contains(&path) {
            return match self.guest_request(path, &body) {
                Ok(()) => reply(request, 200, &self.state()),
                Err(error) => reply(request, 403, &json!({ "error": error })),
            };
        }
        match path {
            "/api/jam/start" => self.jam_open(jam::new_code(), true, body["name"].as_str().unwrap_or_default()),
            "/api/jam/join" => {
                let Some(code) = jam::normalize_code(body["code"].as_str().unwrap_or_default()) else {
                    return reply(request, 400, &json!({ "error": "A room code has 6 characters." }));
                };
                self.jam_open(code, false, body["name"].as_str().unwrap_or_default());
            }
            "/api/jam/leave" => self.jam_leave(),
            "/api/jam/control" => self.jam_control(&body),
            "/api/lyrics" => {
                return match self.lyrics_post(&body) {
                    Ok(()) => reply(request, 200, &self.state()),
                    Err(error) => reply(request, 404, &json!({ "error": error })),
                };
            }
            "/api/speaker" => {
                let on = body["on"] == true;
                if on {
                    self.pause();
                    self.audio.send(AudioCmd::Stop);
                    crate::audio::RELEASED.store(true, Ordering::Relaxed);
                }
                if let Err(error) = speaker_set(on, self.outputs()["current"].as_str().unwrap_or_default()) {
                    crate::audio::RELEASED.store(false, Ordering::Relaxed);
                    return reply(request, 500, &json!({ "error": error }));
                }
                if !on {
                    crate::audio::RELEASED.store(false, Ordering::Relaxed);
                }
                return reply(request, 200, &speaker_state());
            }
            "/api/play" | "/api/resume" | "/api/next" | "/api/prev" | "/api/swap" if crate::audio::RELEASED.load(Ordering::Relaxed) => {
                return reply(request, 409, &json!({ "error": "This Pi is a network speaker now. Turn that off in Settings > Sound to play here." }));
            }
            "/api/outputs" => {
                self.outputs_post(&body);
                // The speaker follows the output picked here: it starts again on the new one.
                if crate::audio::RELEASED.load(Ordering::Relaxed) && body.get("output").is_some() {
                    let _ = speaker_set(true, self.outputs()["current"].as_str().unwrap_or_default());
                }
                return reply(request, 200, &self.outputs());
            }
            "/api/lastfm" => {
                if body["disconnect"] == true {
                    lastfm::sign_out();
                    self.scrobbled = None;
                } else if !lastfm::available() {
                    return reply(request, 501, &json!({ "error": "This build has no Last.fm API key." }));
                } else if self.lastfm_pending.swap(true, Ordering::Relaxed) {
                    return reply(request, 409, &json!({ "error": "A Last.fm sign-in is already waiting. Allow it on Last.fm, or try again in a few minutes." }));
                } else {
                    let (http, pending) = (http.clone(), self.lastfm_pending.clone());
                    covers.spawn(async move {
                        // The page gets the address to allow it at; the wait goes on behind it.
                        let slot = std::sync::Mutex::new(Some(request));
                        let answer = |status, body: Value| {
                            if let Some(request) = slot.lock().unwrap().take() {
                                reply(request, status, &body);
                            }
                        };
                        if let Err(e) = lastfm::sign_in_with(&http, |url| answer(200, json!({ "url": url }))).await {
                            log::warn!("last.fm sign-in: {e:#}");
                            answer(502, json!({ "error": format!("{e:#}") }));
                        }
                        pending.store(false, Ordering::Relaxed);
                    });
                    return;
                }
            }
            "/api/download_list" => {
                let ids = body["ids"].as_array().map(Vec::as_slice).unwrap_or_default();
                let tracks: Vec<Track> = ids.iter().filter_map(|id| self.known.get(id.as_str()?).cloned()).collect();
                if tracks.is_empty() {
                    return reply(request, 400, &json!({ "error": "No songs to download." }));
                }
                let title = body["title"].as_str().unwrap_or_default().to_owned();
                self.backend.request(Req::DownloadMany { target: None, title, tracks: Some(tracks), confirmed: true, kept: None });
            }
            "/api/settings" => {
                self.settings = self.settings.merged(&body);
                if let Some((_, gains)) = audio::eq::PRESETS.iter().find(|(name, _)| body["preset"] == *name) {
                    self.settings.eq = *gains;
                }
                self.settings.save(&self.dir);
                self.apply_settings();
                self.ask_segments();
                return reply(request, 200, &self.settings_body());
            }
            "/api/save_library" | "/api/subscribe" => {
                if !self.backend.signed_in_now() {
                    return reply(request, 403, &json!({ "error": "Sign in first." }));
                }
                let on = body["on"] != false;
                if id.is_empty() {
                    return reply(request, 400, &json!({ "error": "Which one?" }));
                }
                if path == "/api/subscribe" {
                    return self.wait(Waiting::Edit(id.to_owned()), request, Req::Subscribe { channel_id: id.to_owned(), on });
                }
                let target = match body["kind"].as_str() {
                    Some("album") => model::Target::Album(id.to_owned()),
                    Some("playlist") => model::Target::Playlist(id.to_owned()),
                    _ => return reply(request, 400, &json!({ "error": "Only albums and playlists are saved." })),
                };
                return self.wait(Waiting::Saved, request, Req::SaveToLibrary { target, save: on });
            }
            "/api/radio" => {
                let Some(track) = self.known.get(id).cloned() else {
                    return reply(request, 404, &json!({ "error": "Search for the song again." }));
                };
                let playing = self.queue.current().is_some_and(|t| t.id == track.id) && !self.ended;
                self.queue.items = vec![track];
                self.queue.jump(0);
                if !playing {
                    self.start_anew();
                }
                self.ask_radio(false);
            }
            "/api/like" | "/api/add_to_playlist" => {
                if !self.backend.signed_in_now() {
                    return reply(request, 403, &json!({ "error": "Sign in first." }));
                }
                // A file of My files is liked as the YouTube song it was matched to.
                let id = rate_id(id);
                let id = id.as_str();
                let Some(track) = self.known.get(id).cloned() else {
                    return reply(request, 404, &json!({ "error": "Search for the song again." }));
                };
                let video_id = track.id.clone();
                if path == "/api/add_to_playlist" {
                    let playlist = body["playlist"].as_str().unwrap_or_default().to_owned();
                    if playlist.is_empty() {
                        return reply(request, 400, &json!({ "error": "Which playlist?" }));
                    }
                    let ask = Req::AddToPlaylist { playlist_id: playlist.clone(), tracks: vec![track], duplicates: ytm::Duplicates::Skip, done: false };
                    return self.wait(Waiting::AddTo(playlist), request, ask);
                }
                let ask = match body["rating"].as_str() {
                    Some("like") => Req::Like { video_id: video_id.clone(), like: true },
                    Some("dislike") => Req::Dislike { video_id: video_id.clone(), skip_generation: None },
                    Some("none") => Req::RemoveRating { video_id: video_id.clone(), was_disliked: false },
                    _ => return reply(request, 400, &json!({ "error": "Rate it like, dislike or none." })),
                };
                let rating = body["rating"].as_str();
                self.devices.liked.insert(video_id.clone(), (rating != Some("none")).then_some(rating == Some("like")));
                return self.wait(Waiting::Rating(video_id), request, ask);
            }
            "/api/signin" => {
                let pasted = body["cookie"].as_str().unwrap_or_default().trim();
                let cookie = pasted.strip_prefix("cookie:").or_else(|| pasted.strip_prefix("Cookie:")).unwrap_or(pasted).trim().to_owned();
                if cookie.is_empty() {
                    return reply(request, 400, &json!({ "error": "Paste the cookie first." }));
                }
                return self.wait(Waiting::SignIn, request, Req::SetCookie(cookie));
            }
            "/api/signout" => self.backend.request(Req::Logout),
            "/api/browser" => {
                match body["action"].as_str() {
                    Some("start") => self.browser.start(&self.dir),
                    Some("stop") => self.browser.stop(),
                    _ => self.browser.input(body.clone()),
                }
                return reply(request, 200, &json!({}));
            }
            "/api/channel" => {
                if !self.backend.signed_in_now() {
                    return reply(request, 403, &json!({ "error": "Sign in first." }));
                }
                let page_id = body["page_id"].as_str().map(str::to_owned);
                return self.wait(Waiting::SwitchChannel, request, Req::SwitchChannel { page_id, epoch: self.epoch });
            }
            "/api/download" => {
                let Some(track) = self.known.get(id).cloned() else {
                    return reply(request, 404, &json!({ "error": "Search for the song again." }));
                };
                return self.wait(Waiting::Download(track.title.clone()), request, Req::Download { track, for_video: None });
            }
            "/api/delete_download" => {
                if let Err(e) = downloads::delete(id) {
                    log::warn!("delete download {id}: {e:#}");
                    return reply(request, 502, &json!({ "error": "The download couldn't be deleted." }));
                }
            }
            "/api/sources" => {
                let id = body["id"].as_str().unwrap_or_default().to_owned();
                let done = move |request, r: Result<(), String>| match r {
                    Ok(()) => reply(request, 200, &web_sources::list()),
                    Err(e) => reply(request, 400, &json!({ "error": e })),
                };
                if let Some(url) = body["add"].as_str() {
                    let url = url.to_owned();
                    covers.spawn(async move { done(request, web_sources::add(&url).await) });
                } else if body["test"] == true {
                    covers.spawn(async move { done(request, web_sources::test(&id).await) });
                } else if body["remove"] == true {
                    done(request, web_sources::change(&id, None));
                } else {
                    done(request, web_sources::change(&id, body["enabled"].as_bool()));
                }
                return;
            }
            "/api/listenbrainz" => {
                let text = |key: &str| body[key].as_str().unwrap_or_default().trim().to_owned();
                let (server, token) = (text("server"), text("token"));
                if body["disconnect"] == true {
                    listenbrainz::sign_out();
                    self.scrobbled = None;
                } else if token.is_empty() {
                    return reply(request, 400, &json!({ "error": "Paste your user token first." }));
                } else {
                    let http = http.clone();
                    covers.spawn(async move {
                        match listenbrainz::connect(&http, &server, &token).await {
                            Ok(name) => reply(request, 200, &json!({ "name": name })),
                            Err(e) => reply(request, 502, &json!({ "error": format!("{e:#}") })),
                        }
                    });
                    return;
                }
            }
            "/api/play" if self.jam.open() && id.starts_with("local-") => {
                return reply(request, 409, &json!({ "error": "In a jam everyone hears YouTube's recording, so a file from My files can't play." }));
            }
            "/api/swap" if self.jam.open() => {
                return reply(request, 409, &json!({ "error": "In a jam everyone hears the same YouTube recording." }));
            }
            "/api/play" => {
                if let Some((album, at)) = local_source::album_of(id) {
                    // A file from My files plays as itself, and the album after it.
                    self.queue.items = album;
                    self.queue.jump(at);
                } else if let Some(index) = body["index"].as_u64() {
                    if !self.queue.jump(index as usize) {
                        return reply(request, 400, &json!({ "error": "That isn't in the queue." }));
                    }
                } else if let Some(at) = self.found.iter().position(|t| t.id == id) {
                    self.queue.items = self.found.clone();
                    self.queue.jump(at);
                } else if let Some(at) = self.queue.items.iter().position(|t| t.id == id) {
                    self.queue.jump(at);
                } else {
                    return reply(request, 404, &json!({ "error": "Search for the song again." }));
                }
                self.radio = None;
                self.start_anew();
            }
            // The playing song as another version of it (a file from My files, or YouTube's),
            // from where it is: the queue stays as it is.
            "/api/swap" => {
                let track = match local_source::album_of(id) {
                    Some((mut album, at)) => Some(album.swap_remove(at)),
                    None => self.known.get(id).cloned(),
                };
                let (Some(track), at) = (track, self.queue.at) else {
                    return reply(request, 404, &json!({ "error": "Search for the song again." }));
                };
                if self.queue.items.len() <= at {
                    return reply(request, 400, &json!({ "error": "Nothing is playing." }));
                }
                self.remember(&track);
                if let Some(codec) = body["codec"].as_str() {
                    crate::backend::force_codec(&track.id, codec == "opus");
                }
                self.queue.items[at] = track;
                self.radio = None;
                self.reopened = false;
                self.start(Duration::from_secs_f64(body["position"].as_f64().unwrap_or(0.0).max(0.0)));
            }
            "/api/queue" => {
                let Some(track) = self.known.get(id) else {
                    return reply(request, 404, &json!({ "error": "Search for the song again." }));
                };
                let track = track.clone();
                let added = track.id.clone();
                // `next`: right after the playing song.
                let end = self.queue.items.len();
                let at = if body["next"] == true { (self.queue.at + 1).min(end) } else { end };
                self.queue.items.insert(at, track);
                if self.queue.items.len() == 1 {
                    self.start_anew();
                }
                self.host_added(&added);
            }
            "/api/pause" => self.pause(),
            "/api/resume" => self.resume(),
            "/api/next" => self.skip(),
            "/api/prev" => self.previous(),
            "/api/seek" => {
                if !body["position"].as_f64().is_some_and(|to| self.seek(to)) {
                    return reply(request, 400, &json!({ "error": "That isn't a place in the song." }));
                }
            }
            "/api/remove" => {
                if !body["index"].as_u64().is_some_and(|at| self.queue.remove(at as usize)) {
                    return reply(request, 400, &json!({ "error": "That song can't be removed." }));
                }
            }
            "/api/shuffle" => self.shuffle(),
            "/api/repeat" => {
                self.queue.repeat = match self.queue.repeat {
                    Repeat::Off => Repeat::All,
                    Repeat::All => Repeat::One,
                    Repeat::One => Repeat::Off,
                };
            }
            "/api/volume" => {
                let Some(volume) = body["volume"].as_f64() else {
                    return reply(request, 400, &json!({ "error": "Send a volume from 0 to 1." }));
                };
                self.audio.set_volume(volume.clamp(0.0, 1.0) as f32);
            }
            _ => return reply(request, 404, &json!({ "error": "Not found." })),
        }
        reply(request, 200, &self.state());
    }

    fn edit_playlist(&mut self, request: Request, path: &str, body: &Value) {
        if !self.backend.signed_in_now() {
            return reply(request, 403, &json!({ "error": "Sign in first." }));
        }
        let text = |key: &str| body[key].as_str().unwrap_or_default().trim().to_owned();
        let (id, title, set_id) = (text("id"), text("title"), text("set_id"));
        let no_name = || json!({ "error": "Give it a name." });
        let (want, ask) = match path {
            "/api/playlist/create" => {
                if title.is_empty() {
                    return reply(request, 400, &no_name());
                }
                // With a song to start it, when saved from a song's menu.
                let video_ids = self.known.get(&text("song")).map(|t| t.id.clone()).into_iter().collect();
                (title.clone(), Req::CreatePlaylist { title, video_ids })
            }
            _ if id.is_empty() => return reply(request, 400, &json!({ "error": "Which playlist?" })),
            "/api/playlist/rename" => {
                if title.is_empty() {
                    return reply(request, 400, &no_name());
                }
                (id.clone(), Req::EditPlaylist { id, title, description: text("description"), privacy: None, cover: None })
            }
            "/api/playlist/delete" => (id.clone(), Req::DeletePlaylist(id)),
            "/api/playlist/remove" => (id.clone(), Req::RemoveFromPlaylist { playlist_id: id, items: vec![(text("song"), set_id)] }),
            "/api/playlist/move" if !set_id.is_empty() => {
                self.asks += 1;
                let before = body["before"].as_str().map(str::to_owned);
                (id.clone(), Req::MoveInPlaylist { playlist_id: id, move_id: self.asks, set_id, before })
            }
            _ => return reply(request, 404, &json!({ "error": "Not found." })),
        };
        self.wait(Waiting::Edit(want), request, ask);
    }
}

fn reply(request: Request, status: u16, body: &Value) {
    web_auth::send(request, status, "application/json", body.to_string().into_bytes(), "no-store");
}

pub fn main() -> anyhow::Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn,aeri_headless=info")).init();

    let dir = data_dir();
    std::fs::create_dir_all(&dir)?;
    proxy::init(&dir);
    downloads::init(&dir, "", "", false, downloads::FileLyrics::Synced, downloads::FileFormat::Aac, false);
    listenbrainz::init(&dir);
    lastfm::init(&dir);
    drop(crate::sources::load(&dir)); // the saved list of sources, which playback reads
    i18n::init(None);

    local_source::start();
    let port: u16 = std::env::var("AERI_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(8766);
    let host = std::env::var("AERI_HOST").unwrap_or_else(|_| "0.0.0.0".to_owned());
    let mut auth = Auth::new(&dir, std::env::var("AERI_PASSWORD").unwrap_or_default())?;
    let server = Server::http((host.as_str(), port)).map_err(|e| anyhow::anyhow!("port {port}: {e}"))?;
    let (request_tx, request_rx) = crossbeam_channel::unbounded();
    std::thread::Builder::new().name("http".into()).spawn(move || {
        for request in server.incoming_requests() {
            if request_tx.send(request).is_err() {
                break;
            }
        }
    })?;

    let (audio_tx, audio_rx) = crossbeam_channel::unbounded();
    let (resp_tx, resp_rx) = crossbeam_channel::unbounded();
    let audio = audio::spawn(1.0, true, destination::Destination::Local(None), audio_tx, || {});
    let settings = Settings::load(&dir);
    let saved = web_api::load_state(&dir);
    // What the room and a transfer use to say something changed.
    let (wake_tx, wake_rx) = crossbeam_channel::bounded::<()>(1);
    let wake: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
        let _ = wake_tx.try_send(());
    });
    let transfer = transfer::Transfer::new(&dir, wake.clone());
    let lyrics = web_lyrics::State::load(&dir);
    let playback = web_playback::State::load(&dir);
    let library = web_library::State::load(&dir);
    let social = web_social::State::load(&dir);
    let devices = web_devices::State::load(&dir, wake.clone());
    let backend = Backend::new(dir.clone(), resp_tx, audio.clone(), wake)?;
    let covers = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build()?;
    let http = proxy::http();
    let mut player = Player { backend, audio, queue: PlayQueue::new(), found: Vec::new(), known: HashMap::new(), art: HashMap::new(), waiting: Vec::new(), loads: 0, generation: 0, paused: false, loading: false, ended: false, reopened: false, from: Duration::ZERO, error: None, dir, settings, radio: None, asks: 0, segments: None, dirty: false, saved_at: Instant::now(), epoch: 0, scrobbled: None, downloading: None, transfer, jam: Default::default(), lyrics, playback, library, social, rest: None, devices, browser: Default::default(), lastfm_pending: Default::default() };
    player.apply_settings();
    player.playback_apply();
    player.devices_start();
    player.library_start();
    // Where the last run left off, waiting for Play.
    if let Some(saved) = saved {
        player.audio.set_volume(saved.volume.clamp(0.0, 1.0));
        for track in &saved.queue {
            player.remember(track);
        }
        player.queue.items = saved.queue;
        if player.queue.jump(saved.at) || player.queue.jump(0) {
            (player.paused, player.ended) = (true, true);
            let seconds = player.queue.current().and_then(|t| t.duration).unwrap_or(0);
            player.audio.status.duration_ms.store(u64::from(seconds) * 1000, Ordering::Relaxed);
        }
    }
    player.playback_restore();
    log::info!("listening on http://{host}:{port}");

    loop {
        crossbeam_channel::select! {
            recv(request_rx) -> request => {
                // The page, signing in, and turning away whoever hasn't: all before the player.
                if let Some(request) = auth.gate(request?) {
                    player.handle(request, &covers, &http);
                }
            }
            recv(audio_rx) -> event => player.audio_event(event?),
            recv(resp_rx) -> response => player.response(response?),
            recv(wake_rx) -> _ => {}
            // Often enough to catch the start of a segment.
            default(Duration::from_millis(500)) => {}
        }
        player.jam_tick();
        player.remote_tick();
        player.ask_rating();
        player.playback_tick();
        player.library_tick();
        player.social_tick();
        player.skip_segment();
        player.scrobble();
        player.save();
        player.drop_old_requests();
    }
}

/// Pi fork: whether Shairport (AirPlay receiver) runs, i.e. this Pi is a network speaker.
fn speaker_state() -> serde_json::Value {
    json!({ "on": speaker_running() })
}

fn speaker_running() -> bool {
    std::process::Command::new("pgrep").args(["-f", "shairport-sync -c"]).output().is_ok_and(|o| o.status.success())
}

/// Starts or stops Shairport as this user (no sudo), on the output picked in the dashboard, which
/// is written to its own config file. Started again, it moves to the new output.
fn speaker_set(on: bool, output: &str) -> Result<(), String> {
    use std::process::{Command, Stdio};
    let _ = Command::new("pkill").args(["-f", "shairport-sync -c"]).status();
    if !on {
        return Ok(());
    }
    // The audio thread lets go of the card within a poll or two.
    std::thread::sleep(std::time::Duration::from_millis(700));
    // AirPlay is 16-bit 44.1 kHz: ALSA's plug layer converts where a card can't take that itself.
    let device = match output.strip_prefix("alsa:") {
        Some(card) => match card.strip_prefix("hw:") {
            Some(rest) => format!("plughw:{rest}"),
            None => card.to_owned(),
        },
        None => "default".to_owned(),
    };
    let home = std::env::var("HOME").map_err(|_| "No home folder.".to_owned())?;
    let conf = format!("{home}/.config/aeri-shairport.conf");
    let text = format!("general = {{ name = \"Raspi\"; }};\nalsa = {{ output_device = \"{device}\"; }};\n");
    std::fs::create_dir_all(format!("{home}/.config")).and_then(|()| std::fs::write(&conf, text)).map_err(|e| format!("Could not write the speaker's settings: {e}"))?;
    let mut child = Command::new("shairport-sync").args(["-c", &conf]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map_err(|e| format!("Could not start shairport-sync: {e}"))?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    std::thread::sleep(std::time::Duration::from_millis(500));
    if speaker_running() { Ok(()) } else { Err("shairport-sync stopped at once (is the output free?).".into()) }
}

/// Pi fork: a file of My files (`local-N`) and the YouTube song it was matched to, for its like.
static YT_OF: std::sync::LazyLock<std::sync::Mutex<HashMap<String, String>>> = std::sync::LazyLock::new(Default::default);
/// The searches made to match a file: the query asked, and the file (id, title, first artist, length).
static MATCHING: std::sync::LazyLock<std::sync::Mutex<HashMap<String, Wanted>>> = std::sync::LazyLock::new(Default::default);
/// A file of My files (id, title, first artist, length).
type Wanted = (String, String, String, Option<u32>);
/// The files already matched, or tried: each is searched for once.
static TRIED: std::sync::LazyLock<std::sync::Mutex<std::collections::HashSet<String>>> = std::sync::LazyLock::new(Default::default);

/// The id a song is liked under: its own, or for a file of My files the YouTube song matched to it.
pub(super) fn rate_id(id: &str) -> String {
    YT_OF.lock().unwrap().get(id).cloned().unwrap_or_else(|| id.to_owned())
}

/// Letters and digits only, lower case, without anything in brackets: "Cincin (Remastered)" is "cincin".
fn plain(s: &str) -> String {
    let (mut out, mut depth) = (String::new(), 0u32);
    for c in s.chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = depth.saturating_sub(1),
            c if depth == 0 && c.is_alphanumeric() => out.extend(c.to_lowercase()),
            _ => {}
        }
    }
    out
}

impl Player {
    /// A jam plays YouTube Music\'s recording for everyone: what plays here from the user's own files is
    /// started again from where it is, as the YouTube song it matches (or skipped, with none), and the
    /// files in the queue become their YouTube songs (or leave it).
    pub(super) fn jam_yt_only(&mut self) {
        let (from, position) = (self.queue.at, self.audio.status.position());
        let from_source = self.audio.status.stream_info(self.generation).is_some_and(|i| matches!(i.origin, crate::quality::Origin::Source { .. }));
        let (mut items, mut at, mut changed, mut gone) = (Vec::new(), 0, false, false);
        for (i, t) in std::mem::take(&mut self.queue.items).into_iter().enumerate() {
            let kept = if t.id.starts_with("local-") {
                let yt = rate_id(&t.id);
                changed |= i == from;
                self.known.get(&yt).filter(|_| yt != t.id).cloned()
            } else {
                Some(t)
            };
            gone |= i == from && kept.is_none();
            let present = kept.is_some();
            items.extend(kept);
            if i == from {
                at = if present { items.len() - 1 } else { items.len() };
            }
        }
        self.queue.at = at.min(items.len().saturating_sub(1));
        self.queue.items = items;
        if self.paused || self.queue.items.is_empty() {
            return;
        }
        let Some(id) = self.queue.current().map(|t| t.id.clone()) else { return };
        if gone {
            self.start(Duration::ZERO);
        } else if changed || from_source {
            crate::backend::force_codec(&id, true);
            self.start(position);
        }
    }

    /// Asks YouTube Music once for the song a file of My files is (title, artist), to like it there.
    pub(super) fn match_local(&mut self, track: &Track) {
        if !self.backend.signed_in_now() || !TRIED.lock().unwrap().insert(track.id.clone()) {
            return;
        }
        let artist = track.artists.first().map(|a| a.name.clone()).unwrap_or_default();
        let query = format!("{} {}", track.title, artist);
        MATCHING.lock().unwrap().insert(query.clone(), (track.id.clone(), track.title.clone(), artist, track.duration));
        self.backend.request(Req::Search(query));
    }

    /// The answer to `match_local`: the first song of the same title, by that artist, about as long.
    fn match_local_found(&mut self, found: &crate::backend::SearchResults) {
        let Some((local, title, artist, length)) = MATCHING.lock().unwrap().remove(&found.query) else { return };
        let (title, artist) = (plain(&title), plain(&artist));
        let hit = found.tracks.iter().find(|t| {
            plain(&t.title) == title
                && !title.is_empty()
                && t.artists.iter().any(|a| plain(&a.name).contains(&artist) || artist.contains(&plain(&a.name)))
                && match (t.duration, length) {
                    (Some(a), Some(b)) => a.abs_diff(b) <= 6,
                    _ => true,
                }
        });
        if let Some(hit) = hit.cloned() {
            log::info!("{local} is liked as the YouTube song {}", hit.id);
            self.remember(&hit);
            YT_OF.lock().unwrap().insert(local, hit.id);
        }
    }
}
