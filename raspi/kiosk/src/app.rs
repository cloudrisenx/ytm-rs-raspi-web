//! What the screen shows and does. All of `App` lives on the screen's thread; everything that waits
//! for the player runs on another and comes back through `on_ui`.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant, SystemTime};

use serde_json::{Value, json};
use slint::platform::{PointerEventButton, WindowEvent};
use slint::{Color, ComponentHandle as _, Image, LogicalPosition, Model as _, ModelRc, SharedString, Timer, TimerMode, VecModel};

use crate::api::{Api, Failed, enc};
use crate::covers::{self, Covers, Key, Look, Pixels};
use crate::lists::{self, Tools};
use crate::pages::{self, Block, More, Page, cell, time};
use crate::screen::{self, Fit, Own};
use crate::settings::{self, Act as Do, Live, Prefs};
use crate::walk::{self, Spot};
use crate::{Cell, Choice, G, Kind, Kiosk, Row};

mod saver;
mod side;
mod more;
mod extra;
mod tools;

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

pub fn with(f: impl FnOnce(&mut App)) {
    APP.with_borrow_mut(|app| app.as_mut().map(f));
}

fn on_ui(f: impl FnOnce(&mut App) + Send + 'static) {
    let _ = slint::invoke_from_event_loop(move || with(f));
}

/// What the services list in RestartPreventExitStatus: the person asked for it.
const EXIT: i32 = 42;

/// How long the adjustment that opens by itself waits for somebody.
const ALONE: Duration = Duration::from_secs(60);

/// The tabs of Now playing that are pages.
const PANES: [(&str, &str); 3] = [("related", "Related"), ("comments", "Comments"), ("credits", "Song info")];
const PAGE: usize = 0;
const QUEUE: usize = 1;
const SIDE: usize = 2;
const FOUND: usize = 3;
const SET: usize = 4;
// Not lists of rows, but keys scroll them.
const MENU: usize = 5;
const LYRICS: usize = 6;

/// Home and Explore are asked for again after this long.
const OLD: Duration = Duration::from_secs(30 * 60);
/// How long before a line is sung the lyrics begin to move to it.
const GLIDE: f64 = 0.5;
/// How long the ring of the keys stays after the last one.
const RING: Duration = Duration::from_secs(15);
/// A step of the playing song's bars while the graphics chip draws, where they are on the screen.
const BEAT: Duration = Duration::from_millis(200);
/// A step of the light going over the word being sung.
const WORD: f64 = 0.066;
/// And of the backdrop, whose slow drift needs no more: each step draws the whole screen again.
const DRIFT: Duration = Duration::from_millis(500);

/// Something for the player to do.
#[derive(Clone, Default)]
struct Post {
    path: String,
    body: Value,
    /// Done when the first is refused: the player only queues from the list it answered last.
    or: Option<(&'static str, Value)>,
    say: &'static str,
    /// The song's rating as it was, for when a new one isn't taken.
    was: Option<(String, String)>,
    /// Counts what was sent: an answer from before the last of it is not believed.
    turn: u64,
}

/// What a line of the menu does.
#[derive(Clone)]
enum Act {
    Post(Post),
    Rate(String, &'static str),
    Open(&'static str, String, String),
    Playlists(Vec<String>),
    /// A playlist's name is asked for, then made with these songs.
    NewPlaylist(Vec<String>),
    /// The same, once the name is there.
    Create(Vec<String>),
    Rename(String, String),
    /// A choice of the lyrics' controls.
    Lyrics(Value),
    /// The list's order, by the key it is kept under.
    /// The code in the question's box is of a jam to join.
    Join,
    /// A playlist pinned to the top of the side menu (true) or kept off it (false), and on or off.
    Pin(String, bool, bool),
    FindSetting,
    Name,
    /// The text in the question's box is posted: where to, and what it answers.
    Write(&'static str, String),
    /// Looks up whether it is pinned to Listen again, then does the other.
    PinAgain(&'static str, String, bool),
    Link(String),
    /// A question first: what, what it means, the word for yes, and what yes does.
    Ask(String, String, &'static str, Box<Act>),
    Section(String),
    Sort(String, &'static str),
    /// With the page's whole list: next, queue or download.
    Whole(&'static str),
    /// As a post, but it takes its time: a download, a list saved to the account.
    Slow(&'static str, Value, String),
    Country(String),
    /// Asks first, then does the action of its own: the id and title of a playlist to delete.
    Delete(String, String),
    /// Another version of the playing song: its id and codec, and the song it takes over from.
    Swap(String, Option<&'static str>, String),
    /// A setting, or something else whose answer Settings shows.
    Set(&'static str, Value),
    BitPerfect,
    /// It is so already.
    Nothing,
    /// Ends the kiosk: the service stays stopped after this status.
    Exit,
    /// A card of Home not to be recommended again: its id and kind.
    NotInterested(String, String),
}

#[derive(Clone, Default)]
struct Place {
    kind: String,
    /// For a search its filter, for the library its tab.
    id: String,
    title: String,
    y: f32,
}

/// A menu that shows something the player may change while it is open.
#[derive(Clone, Copy, PartialEq)]
enum Open {
    None,
    Outputs,
}

/// A long list of which only the rows near the screen exist for the screen. Lengths in units.
#[derive(Default)]
struct List {
    rows: Vec<Row>,
    near: Rc<VecModel<Row>>,
    range: Range<usize>,
    y: f32,
    h: f32,
}

impl List {
    fn total(&self) -> f32 {
        self.rows.last().map_or(0.0, |r| r.y + r.h)
    }

    /// Those on the screen and half a screen above and below it.
    fn wanted(&self) -> Range<usize> {
        let first = self.rows.partition_point(|r| r.y + r.h < self.y - self.h / 2.0);
        let end = self.rows.partition_point(|r| r.y < self.y + self.h * 1.5);
        first..end.max(first)
    }

    /// Whether the song `id` is on the screen.
    fn shows(&self, id: &str) -> bool {
        self.rows[self.range.clone()].iter().any(|r| r.y + r.h > self.y && r.y < self.y + self.h && r.cells.iter().any(|c| c.id == id))
    }
}

/// The place in the song, for the time between two answers of the player.
struct Clock {
    position: f64,
    duration: f64,
    running: bool,
    asked: Instant,
    /// When each lyric line starts; empty without times.
    lines: Vec<f64>,
}

impl Clock {
    fn now(&self) -> f64 {
        let since = if self.running { self.asked.elapsed().as_secs_f64() } else { 0.0 };
        (self.position + since).min(self.duration.max(self.position))
    }
}

/// How far the backdrop has drifted `seconds` into the music: there and back, 48 s each way.
fn drift_at(seconds: f64) -> f32 {
    let t = (seconds / 48.0).rem_euclid(2.0);
    let t = if t > 1.0 { 2.0 - t } else { t };
    // Slow at both ends.
    (0.5 - 0.5 * (t * std::f64::consts::PI).cos()) as f32
}

/// The state without its place in the song, which changes each second, and that place.
fn apart(state: &[u8]) -> (Vec<u8>, Option<f64>) {
    const NAME: &[u8] = b"\"position\":";
    let Some(at) = state.windows(NAME.len()).position(|w| w == NAME).map(|i| i + NAME.len()) else { return (state.to_vec(), None) };
    let end = state[at..].iter().position(|b| b",}".contains(b)).map_or(state.len(), |i| at + i);
    let position = std::str::from_utf8(&state[at..end]).ok().and_then(|n| n.trim().parse().ok());
    ([&state[..at], &state[end..]].concat(), position)
}

/// Rows of `new` that are as they were stay the ones the screen already has, covers and all.
fn keep(old: &[Row], new: &mut [Row]) {
    let bare = |c: Cell| Cell { cover: Image::default(), liked: false, disliked: false, ..c };
    for (new, old) in new.iter_mut().zip(old) {
        let same = new.cells.row_count() == old.cells.row_count() && new.cells.iter().zip(old.cells.iter()).all(|(a, b)| bare(a) == bare(b));
        if same {
            new.cells = old.cells.clone();
        }
    }
}

/// Makes `near` hold `rows`, touching only those that differ.
fn sync(near: &VecModel<Row>, rows: Vec<Row>) {
    while near.row_count() > rows.len() {
        near.remove(near.row_count() - 1);
    }
    for (i, row) in rows.into_iter().enumerate() {
        match near.row_data(i) {
            Some(old) if old == row => {}
            Some(_) => near.set_row_data(i, row),
            None => near.push(row),
        }
    }
}

/// What a press on Mute sets: the loudness from before, or a middling one when that isn't known.
fn muted(now: f32, loud: f32) -> f32 {
    if now > 0.0 { 0.0 } else if loud > 0.0 { loud } else { 0.6 }
}

/// The line being sung at `now`: the last that has started, the first before any has, -1 without times.
fn line_at(starts: &[f64], now: f64) -> i32 {
    if starts.is_empty() { -1 } else { starts.partition_point(|&s| s <= now).saturating_sub(1) as i32 }
}

/// The word being sung: where it begins and ends in the line's text, and how far it is lit, in
/// eighths, so that the screen is only drawn again when that shows.
fn sweep(marks: &[(f64, usize, f64)], now: f64) -> (usize, usize, f32) {
    let Some(i) = marks.iter().rposition(|m| m.0 <= now) else { return (0, 0, 1.0) };
    let (start, to, end) = marks[i];
    let lit = if end > start { ((now - start) / (end - start)).min(1.0) } else { 1.0 };
    (i.checked_sub(1).map_or(0, |i| marks[i].1), to, ((lit * 8.0).ceil() / 8.0) as f32)
}

/// Where each timed word of a line begins and ends in time, and where it ends in the line's text (web/app.js, lyricLine).
fn word_marks(text: &str, words: &Value, offset: f64) -> Vec<(f64, usize, f64)> {
    let mut done = 0;
    words.as_array().into_iter().flatten().filter_map(|w| {
        let word = w[2].as_str()?.trim();
        let end = done + text.get(done..)?.find(word).filter(|_| !word.is_empty())? + word.len();
        done = end;
        Some((w[0].as_f64()? + offset, end, w[1].as_f64().unwrap_or(0.0) + offset))
    }).collect()
}

pub struct App {
    ui: Kiosk,
    api: Api,
    posts: Sender<Post>,
    covers: Covers,
    lists: [List; 5],
    places: Vec<Place>,
    /// Those gone back from, for Forward.
    ahead: Vec<Place>,
    page: Page,
    /// Home and Explore, kept while another page is open.
    kept: HashMap<String, (Page, Instant)>,
    /// Settings lies over the page while this is on.
    sheet: bool,
    set_page: Page,
    /// Which page was asked for last: an answer to an older question is dropped.
    load: Arc<AtomicU64>,
    fetching: bool,
    ratings: HashMap<String, String>,
    /// Songs put into the library here, or taken out: the lists were asked for before.
    saved: HashMap<String, bool>,
    /// What to do with the whole list once its last song is here.
    waits: Option<&'static str>,
    /// The song the open list was left at.
    left: String,
    clock: Clock,
    tick: Timer,
    fade: Timer,
    current: Cell,
    playing: bool,
    queue: Vec<String>,
    signed_in: Option<bool>,
    error: String,
    /// The song and the size the background was last made for.
    look: (String, u32, u32, u32),
    /// How often the song's cover was asked for again.
    looked: u32,
    /// The playing title's color on the pages, and in Now playing.
    lit: [Color; 2],
    knows_cover: bool,
    /// The song and the revision of the lyrics shown.
    lyrics: (String, u64),
    lyrics_rev: u64,
    /// The timed words of each lyric line, where the source has them.
    word_times: Vec<Vec<(f64, usize, f64)>>,
    /// What the player said of the lyrics besides their lines.
    about_lyrics: Value,
    menu: Vec<Act>,
    recent: Vec<String>,
    typing: Timer,
    fading: Timer,
    loud: f32,
    /// How much was sent to the player.
    sent: u64,
    /// Seconds of music so far, for what moves with it.
    music: f64,
    beaten: Instant,
    /// Which question the last menu or page answers: a late answer opens nothing anymore.
    step: u64,
    open: Open,
    /// The song a file of My files took over from, and the file: the way back.
    swapped: Option<(String, String)>,
    /// How often each setting was changed here: an older answer about it is not believed.
    changed: HashMap<&'static str, u64>,
    /// What is being asked right now, so that a slow player isn't asked twice.
    asking: HashSet<&'static str>,
    saves: Sender<(&'static str, Value, u64)>,
    /// Covers that didn't come get another try.
    covering: Timer,
    /// Where the keys are, and all they could reach when that was last asked.
    ring: Option<Spot>,
    spots: Vec<Spot>,
    way: String,
    /// A slider is held by the keys.
    held: bool,
    /// Where the keys were in the layers under this one.
    rings: HashMap<i32, Spot>,
    ringing: Timer,
    /// When the keys last scrolled or pressed something themselves.
    walked: Instant,
    /// The player's settings by where they were asked, as far as they were needed.
    prefs: Prefs,
    live: Live,
    category: String,
    /// Asks again while Settings is open: they may change on the web page too.
    watch: Timer,
    /// The settings from before Bit-perfect.
    before: Value,
    /// What went wrong last was the internet's doing.
    offline: bool,
    /// The page didn't load because the player wasn't there, and is asked again once it is.
    stuck: bool,
    retry: Timer,
    /// Whether a screen or TV on HDMI takes sound, as the player sees it.
    hdmi: Value,
    /// The last thing the player told every screen.
    notice: Option<u64>,
    /// The orders picked for lists, kept on this Pi.
    sorts: HashMap<String, String>,
    downloading: bool,
    /// What the queue says besides its songs: who added them, and which the player passes over.
    queue_said: String,
    /// The Comments page as the player gave it, with what has been opened since.
    comments: Value,
    /// The songs under "Suggested songs", which can go into the playlist of the page.
    suggested: HashSet<String>,
    skipped: std::collections::HashSet<String>,
    side: side::Side,
    /// Songs of the queue being picked, and the one picked last.
    queue_picks: Option<HashSet<usize>>,
    last_pick: usize,
    carry: Option<tools::Carry>,
    /// Looks whether it has been quiet long enough for the screen saver, and runs it.
    idle: Timer,
    saving: Timer,
    saver_minute: u64,
    scrolling: Timer,
    /// While the picture's size is being set: how it was.
    fit_was: Option<Fit>,
    /// Closes the adjustment that opened by itself, where nobody can press anything.
    alone: Timer,
    /// The mixes the radio offers.
    chips: Value,
    /// Asks for the playing song's bars until they are measured.
    waves: Timer,
}

pub fn start(ui: &Kiosk) {
    let api = Api::new();
    let (tx, rx) = channel();
    let (saves, to_save) = channel::<(&'static str, Value, u64)>();
    let lists: [List; 5] = Default::default();
    ui.set_page(ModelRc::from(lists[PAGE].near.clone()));
    ui.set_queue(ModelRc::from(lists[QUEUE].near.clone()));
    ui.set_side(ModelRc::from(lists[SIDE].near.clone()));
    ui.set_found(ModelRc::from(lists[FOUND].near.clone()));
    ui.set_prefs(ModelRc::from(lists[SET].near.clone()));
    let covers = Covers::new(&api, |key, pixels| on_ui(move |a| a.cover(key, pixels)));
    let mut app = App {
        ui: ui.clone_strong(),
        api: api.clone(),
        posts: tx,
        covers,
        lists,
        places: vec![Place { kind: "home".into(), ..Default::default() }],
        ahead: Vec::new(),
        page: Page::default(),
        kept: HashMap::new(),
        sheet: false,
        set_page: Page::default(),
        load: Arc::default(),
        fetching: false,
        ratings: HashMap::new(),
        clock: Clock { position: 0.0, duration: 0.0, running: false, asked: Instant::now(), lines: Vec::new() },
        tick: Timer::default(),
        fade: Timer::default(),
        current: Cell::default(),
        playing: false,
        queue: Vec::new(),
        signed_in: None,
        error: String::new(),
        look: Default::default(),
        looked: 0,
        lit: [Color::from_rgb_u8(255, 48, 72); 2],
        knows_cover: false,
        lyrics: Default::default(),
        lyrics_rev: 0,
        word_times: Vec::new(),
        about_lyrics: Value::Null,
        menu: Vec::new(),
        recent: Vec::new(),
        typing: Timer::default(),
        fading: Timer::default(),
        loud: 1.0,
        sent: 0,
        music: 0.0,
        beaten: Instant::now(),
        step: 0,
        open: Open::None,
        saved: HashMap::new(),
        waits: None,
        left: String::new(),
        swapped: None,
        changed: HashMap::new(),
        asking: HashSet::new(),
        saves,
        covering: Timer::default(),
        ring: None,
        spots: Vec::new(),
        way: String::new(),
        held: false,
        rings: HashMap::new(),
        ringing: Timer::default(),
        walked: Instant::now(),
        prefs: Prefs::new(),
        live: Live::default(),
        category: "account".into(),
        watch: Timer::default(),
        before: Value::Null,
        stuck: false,
        offline: false,
        retry: Timer::default(),
        hdmi: Value::Null,
        notice: None,
        fit_was: None,
        sorts: tools::sorts(),
        downloading: false,
        queue_said: String::new(),
        comments: Value::Null,
        suggested: Default::default(),
        skipped: Default::default(),
        side: side::Side::read(),
        queue_picks: None,
        last_pick: 0,
        carry: None,
        idle: Timer::default(),
        saving: Timer::default(),
        saver_minute: 0,
        scrolling: Timer::default(),
        alone: Timer::default(),
        chips: Value::Null,
        waves: Timer::default(),
    };
    app.live.own = screen::own();
    app.live.saver = saver::minutes();
    app.live.wave = app.side.wave;
    (app.live.home_hidden, app.live.name) = (app.side.home_hidden.clone(), app.side.name.clone());
    app.watch_saver();
    let kept = Fit::load();
    app.fit(kept.unwrap_or_default());
    app.open_page(false);
    if kept.is_none() && app.live.own == Own::Silent {
        app.fit_by("open");
        app.wait_alone();
    }
    APP.set(Some(app));
    std::thread::spawn({
        let api = api.clone();
        // One after another, or two quick presses could arrive the wrong way around.
        move || {
            while let Ok((path, body, turn)) = to_save.recv() {
                let answer = api.ask(path, Some(&body));
                on_ui(move |a| a.saved(path, &body, turn, answer));
            }
        }
    });
    std::thread::spawn(move || follow(&api, &rx));
}

/// Asks the player how it is each second, and tells it what to do in between.
fn follow(api: &Api, rx: &Receiver<Post>) {
    let mut last = (Vec::new(), None);
    let mut away = 0;
    // How much of what was sent the player has heard.
    let mut heard = 0;
    let mut next: Option<Post> = None;
    loop {
        if let Some(post) = next.take() {
            let mut done = api.ask(&post.path, Some(&post.body));
            if let (Err(Failed::Said(_)), Some((path, body))) = (&done, &post.or) {
                done = api.ask(path, Some(body));
            }
            heard = post.turn;
            match done {
                Ok(state) => on_ui(move |a| {
                    // One that says nothing leaves what stands there, a download under way say.
                    if !post.say.is_empty() {
                        a.say(post.say);
                    }
                    if state["queue"].is_array() {
                        a.state(&state, heard);
                    }
                }),
                Err(why) => on_ui(move |a| {
                    if let Some((id, rating)) = post.was {
                        a.ratings.insert(id, rating);
                        a.rated();
                    }
                    a.say(&why.text());
                }),
            }
            last.0.clear();
        }
        let mut wait = Duration::from_secs(1);
        match api.bytes("state", None).map(|bytes| (apart(&bytes), bytes)) {
            // Nothing new (paused, say): the screen isn't even told.
            Ok((now, _)) if now == last => {}
            // A long queue takes a Pi long to read, and mostly only the time has changed.
            Ok((now, _)) if now.0 == last.0 => {
                last.1 = now.1;
                on_ui(move |a| a.moved(now.1.unwrap_or(0.0), heard));
            }
            Ok((now, bytes)) => {
                let state: Value = serde_json::from_slice(&bytes).unwrap_or_default();
                last = now;
                // Quick while a song is on its way, so that the bar doesn't trail behind it.
                if state["loading"] == true {
                    wait = Duration::from_millis(250);
                }
                let back = std::mem::take(&mut away) > 0;
                on_ui(move |a| {
                    a.state(&state, heard);
                    if back {
                        a.ui.set_trouble(SharedString::new());
                        a.again();
                    }
                });
            }
            Err(why) => {
                away += 1;
                last.0.clear();
                wait = Duration::from_secs(if matches!(why, Failed::Key) { 5 } else { 2 });
                on_ui(move |a| a.trouble(&why, away));
            }
        }
        next = match rx.recv_timeout(wait) {
            Ok(post) => Some(post),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        // Of a dragged volume or several seeks, only the last matters.
        while let Some(path) = next.as_ref().map(|p| p.path.clone()).filter(|p| ["volume", "seek"].contains(&p.as_str())) {
            let Ok(later) = rx.try_recv() else { break };
            if later.path != path
                && let Some(post) = next.take()
            {
                let _ = api.ask(&post.path, Some(&post.body));
            }
            next = Some(later);
        }
    }
}

impl App {
    /// Runs `ask` on another thread, then `done` with what it got here.
    fn away<T: Send + 'static>(&self, ask: impl FnOnce(&Api) -> T + Send + 'static, done: impl FnOnce(&mut App, T) + Send + 'static) {
        let api = self.api.clone();
        std::thread::spawn(move || {
            let answer = ask(&api);
            on_ui(move |a| done(a, answer));
        });
    }

    fn send(&mut self, post: Post) {
        self.sent += 1;
        let _ = self.posts.send(Post { turn: self.sent, ..post });
    }

    fn post(&mut self, path: &str, body: Value) {
        self.send(Post { path: path.into(), body, ..Default::default() });
    }

    pub fn say(&mut self, text: &str) {
        self.ui.set_message(text.into());
        self.fading.stop();
        // Progress stays until something replaces it.
        if !text.is_empty() && !text.ends_with('…') {
            self.fading.start(TimerMode::SingleShot, Duration::from_secs(if text.len() > 40 { 8 } else { 4 }), || with(|a| a.ui.set_message(SharedString::new())));
        }
    }

    /// What was going on is over: nothing else would take its message away.
    fn unsay(&mut self) {
        if self.ui.get_message().ends_with('…') {
            self.say("");
        }
    }

    /// The screen's length of a unit, as the page works it out; its own copy follows a moment later.
    fn u(&self) -> f32 {
        self.ui.get_u()
    }

    /// Screen pixels to a unit.
    fn unit(&self) -> f32 {
        self.u() * self.ui.window().scale_factor()
    }

    fn page_width(&self) -> f32 {
        let pane = !self.ui.get_pane().is_empty();
        (if pane { self.ui.get_pane_w() } else { self.ui.get_page_w() }) / self.u()
    }

    fn gpu(&self) -> bool {
        self.ui.global::<G>().get_gpu()
    }

    // Lists.

    /// The size a row's cover is drawn at. None: that cell has no picture.
    fn key(&self, list: usize, row: &Row, n: usize, cell: &Cell) -> Option<Key> {
        // Of a shelf, those in view and one step to either side.
        if row.deep > 0 && matches!(row.kind, Kind::Cards | Kind::Grid) {
            let width = self.page_width();
            let columns = if row.kind == Kind::Grid { pages::grid(width) / 4 } else { pages::cards(width) } as i32;
            if !(row.at - columns..row.at + 2 * columns).contains(&(n as i32 / row.deep)) {
                return None;
            }
        }
        let (width, height, radius) = match row.kind {
            Kind::Cards => (180.0, 180.0, 8.0),
            Kind::Song if !cell.number.is_empty() => return None,
            Kind::Song | Kind::Grid => if list == SIDE { (36.0, 36.0, 5.0) } else { (40.0, 40.0, 5.0) },
            Kind::Top => if n == 0 { (110.0, 110.0, 8.0) } else { (40.0, 40.0, 5.0) },
            Kind::Album if n == 0 => (232.0, 232.0, 10.0),
            Kind::Who => (44.0, 44.0, 22.0),
            Kind::Local if n == 0 => (148.0, 148.0, 10.0),
            Kind::Artist if n == 0 => (self.page_width(), row.h - if (row.deep as usize) < row.cells.row_count() { 110.0 } else { 62.0 }, 14.0),
            _ => return None,
        };
        if cell.id.is_empty() {
            return None;
        }
        let px = |v: f32| (v * self.unit()).round() as u32;
        Some(Key { id: cell.id.to_string(), width: px(width), height: px(height), radius: px(if cell.round { width / 2.0 } else { radius }), shade: row.kind == Kind::Artist })
    }

    /// Other rows for a list; those that are as they were stay.
    fn fill(&mut self, list: usize, mut rows: Vec<Row>) {
        keep(&self.lists[list].rows, &mut rows);
        self.lists[list].rows = rows;
        let total = self.lists[list].total();
        match list {
            PAGE => self.ui.set_page_total(total + 24.0),
            QUEUE => self.ui.set_queue_total(total + 14.0),
            SIDE => self.ui.set_side_total(total),
            SET => self.ui.set_prefs_total(total + 24.0),
            _ => self.ui.set_found_total(total),
        }
        let l = &mut self.lists[list];
        l.range = l.wanted();
        let near = l.rows[l.range.clone()].to_vec();
        self.dress(list, &near);
        sync(&self.lists[list].near, near);
        self.want();
    }

    pub fn scrolled(&mut self, list: usize, y: f32, h: f32) {
        let u = self.u();
        (self.lists[list].y, self.lists[list].h) = (y / u, h / u);
        self.near(list);
        if list == PAGE {
            self.fetch_more();
        }
        // Scrolled by hand: the ring would stay behind.
        if self.walked.elapsed() > Duration::from_millis(500) && self.ring.as_ref().is_some_and(|r| r.list == list as i32) {
            self.hide_ring();
        }
    }

    /// Brings the rows the screen has up to where the list was scrolled to.
    fn near(&mut self, list: usize) {
        let l = &mut self.lists[list];
        let (old, mut new) = (l.range.clone(), l.wanted());
        // The row being carried must stay, or the mouse loses it.
        if let Some(c) = self.carry.as_ref().filter(|c| c.list == list && c.from < l.rows.len()) {
            new = new.start.min(c.from)..new.end.max(c.from + 1);
        }
        if old == new {
            return;
        }
        l.range = new.clone();
        // A picture out of sight is only kept by the cache, which has a limit.
        for n in old.clone().filter(|n| !new.contains(n)) {
            let cells = &l.rows[n].cells;
            for (i, mut c) in cells.iter().enumerate().filter(|(_, c)| c.cover != Image::default()) {
                c.cover = Image::default();
                cells.set_row_data(i, c);
            }
        }
        if new.start >= old.end || new.end <= old.start {
            let rows = l.rows[new].to_vec();
            self.dress(list, &rows);
            self.lists[list].near.set_vec(rows);
        } else {
            let (before, after) = (l.rows[new.start..old.start.max(new.start)].to_vec(), l.rows[old.end.min(new.end)..new.end].to_vec());
            self.dress(list, &before);
            self.dress(list, &after);
            let near = &self.lists[list].near;
            for _ in old.start..new.start {
                near.remove(0);
            }
            for _ in new.end..old.end {
                near.remove(near.row_count() - 1);
            }
            for (i, row) in before.into_iter().enumerate() {
                near.insert(i, row);
            }
            near.extend(after);
        }
        self.want();
    }

    /// Hearts, and the covers that are there already.
    fn dress(&mut self, list: usize, rows: &[Row]) {
        for row in rows {
            for (i, mut c) in row.cells.iter().enumerate() {
                let before = c.clone();
                let rating = self.ratings.get(c.id.as_str()).map_or("", String::as_str);
                (c.liked, c.disliked) = (rating == "like", rating == "dislike");
                c.skipped = c.kind == "queue" && (self.skipped.contains(c.id.as_str()) || self.song_hidden(&c.id) || !c.artist_id.is_empty() && self.is_hidden(&c.artist_id));
                if let Some(key) = self.key(list, row, i, &c) {
                    c.cover = self.covers.get(&key).unwrap_or_default();
                }
                if c != before {
                    row.cells.set_row_data(i, c);
                }
            }
        }
    }

    /// Asks for the covers of the rows near the screen, those on it first.
    fn want(&mut self) {
        // Every step of the adjustment has other sizes: only the last one's are fetched.
        if self.fit_was.is_some() {
            return;
        }
        let mut keys = Vec::new();
        for (list, l) in self.lists.iter().enumerate() {
            for row in &l.rows[l.range.clone()] {
                let off = (l.y - row.y - row.h).max(row.y - l.y - l.h).max(0.0);
                for (i, c) in row.cells.iter().enumerate() {
                    keys.extend(self.key(list, row, i, &c).map(|k| (off as u32, k)));
                }
            }
        }
        keys.sort_by_key(|(off, _)| *off);
        if self.covers.want(keys.into_iter().map(|(_, k)| k).collect()) {
            self.want_later();
        }
    }

    fn want_later(&self) {
        if !self.covering.running() {
            self.covering.start(TimerMode::SingleShot, covers::AGAIN + Duration::from_secs(1), || with(|a| {
                // It still counts as running in here, and has to start once more.
                a.covering.stop();
                a.want();
            }));
        }
    }

    fn cover(&mut self, key: Key, pixels: Option<Pixels>) {
        let Some(image) = self.covers.put(key.clone(), pixels) else { return self.want_later() };
        for list in 0..self.lists.len() {
            let l = &self.lists[list];
            for row in &l.rows[l.range.clone()] {
                for (i, mut c) in row.cells.iter().enumerate() {
                    if key.id == c.id.as_str() && self.key(list, row, i, &c).as_ref() == Some(&key) {
                        c.cover = image.clone();
                        row.cells.set_row_data(i, c);
                    }
                }
            }
        }
    }

    fn fit(&mut self, fit: Fit) {
        self.live.fit = fit;
        self.ui.set_fit_w(fit.w);
        self.ui.set_fit_h(fit.h);
        self.ui.set_fit_x(fit.x);
        self.ui.set_fit_y(fit.y);
    }

    /// The picture's size and place on this screen. Any change opens the adjustment, whose frame
    /// shows what it does; kept when that is closed.
    pub fn fit_by(&mut self, what: &str) {
        let now = self.live.fit;
        let by_itself = self.alone.running();
        self.alone.stop();
        match what {
            "reset" => {
                self.fit(Fit::default());
                self.keep_fit();
            }
            "done" | "cancel" | "later" => {
                let Some(was) = self.fit_was.take() else { return };
                if what == "cancel" {
                    self.fit(was);
                }
                self.ui.set_fitting(false);
                // Nobody was there: asked again at the next start.
                if what != "later" || was != now {
                    self.keep_fit();
                }
                self.resized();
            }
            _ => {
                if self.fit_was.is_none() {
                    self.fit_was = Some(now);
                    self.ui.set_menu(false);
                    self.ui.invoke_leave();
                    self.ui.set_fitting(true);
                }
                self.fit(now.by(what));
                if by_itself {
                    self.wait_alone();
                }
            }
        }
        self.redraw();
    }

    fn wait_alone(&self) {
        self.alone.start(TimerMode::SingleShot, ALONE, || with(|a| a.fit_by("later")));
    }

    fn keep_fit(&mut self) {
        if let Err(why) = self.live.fit.save() {
            self.say(&format!("The picture’s size could not be saved, and lasts until the next start. {why}"));
        }
    }

    pub fn resized(&mut self) {
        let size = self.ui.window().size();
        self.live.size = (size.width, size.height);
        self.layout();
        self.redraw();
        for list in [QUEUE, SIDE, FOUND] {
            let rows = std::mem::take(&mut self.lists[list].rows);
            self.fill(list, rows);
        }
        self.show_current();
        self.repaint();
    }

    /// The page's rows for the width there is now.
    fn layout(&mut self) {
        let rows = self.page.rows(self.page_width());
        self.waiting();
        self.fill(PAGE, rows);
        self.picks_bar();
    }

    /// The light over what still loads only moves while something does.
    fn waiting(&self) {
        let waits = |page: &Page| page.blocks.iter().any(|b| matches!(b, Block::Wait(_)));
        self.ui.global::<G>().set_waiting(if self.sheet { waits(&self.set_page) } else { waits(&self.page) });
    }

    pub fn arrow(&mut self, row: usize, way: i32) {
        let Some(block) = self.lists[PAGE].rows.get(row).map(|r| r.block as usize) else { return };
        let width = self.page_width();
        if !self.page.turn(block, way, width) {
            return;
        }
        // Only where this shelf stands changes: its cards stay, and slide.
        for new in self.page.rows(width).into_iter().filter(|r| r.block as usize == block) {
            let n = new.n as usize;
            let l = &mut self.lists[PAGE];
            let row = Row { cells: l.rows[n].cells.clone(), ..new };
            l.rows[n] = row.clone();
            if l.range.contains(&n) {
                l.near.set_row_data(n - l.range.start, row.clone());
                self.dress(PAGE, &[row]);
            }
        }
        self.want();
    }

    // Pages.

    fn place(&self) -> &Place {
        self.places.last().expect("there is always one")
    }

    /// Keeps the page being left: where it was, and Home and Explore whole.
    fn leave(&mut self) {
        self.covers.forgive();
        self.mark();
        let Some(place) = self.places.last() else { return };
        let whole = matches!(place.kind.as_str(), "home" | "explore") && place.id.is_empty() && self.page.blocks.iter().any(|b| matches!(b, Block::Shelf { .. }));
        if whole {
            self.kept.insert(place.kind.clone(), (std::mem::take(&mut self.page), Instant::now()));
        }
    }

    /// Where the page stands. One still loading is at its top, and says nothing about where it was.
    fn mark(&mut self) {
        let y = -self.ui.get_page_y() / self.u();
        // My files and Listen together begin with a line of their own: only what failed has nothing but that.
        if self.page.blocks.iter().all(|b| matches!(b, Block::Wait(_) | Block::Note(_) | Block::Chips(_))) || self.page.blocks.iter().any(|b| matches!(b, Block::Wait(_))) {
            return;
        }
        if let Some(place) = self.places.last_mut() {
            place.y = y;
        }
    }

    /// A page of the side menu. Pressed while it is open, it loads again.
    /// Takes the page of a tab of Now playing off the history: it is no place to go back to.
    fn drop_pane(&mut self) -> bool {
        let pane = PANES.iter().any(|(kind, _)| *kind == self.place().kind);
        if pane {
            self.places.pop();
            self.ahead.clear();
            self.ui.set_pane(SharedString::new());
        }
        pane
    }

    /// The tab was left: the page that was under Now playing comes back.
    pub fn pane_closed(&mut self) {
        if self.drop_pane() {
            self.open_page(false);
        }
    }

    pub fn go(&mut self, tab: &str) {
        self.drop_pane();
        self.ui.set_now(false);
        if tab == "settings" {
            return self.settings_sheet(true);
        }
        self.settings_sheet(false);
        if self.place().kind == tab {
            self.kept.remove(tab);
            self.covers.forgive();
        } else {
            self.leave();
        }
        let id = if tab == "library" { "playlists" } else { "" };
        // Home stays under the others, for Back.
        self.places.truncate(1);
        self.places.retain(|p| p.kind == "home" && tab != "home");
        self.places.push(Place { kind: tab.into(), id: id.into(), ..Default::default() });
        self.ahead.clear();
        self.open_page(false);
    }

    fn open(&mut self, kind: &str, id: &str, title: &str) {
        self.settings_sheet(false);
        // From a tab of Now playing there is no scroll to remember.
        if !self.drop_pane() {
            self.leave();
        }
        self.ui.set_now(false);
        self.places.push(Place { kind: kind.into(), id: id.into(), title: title.into(), y: 0.0 });
        self.ahead.clear();
        self.open_page(false);
    }

    pub fn back(&mut self) {
        if self.sheet {
            return self.settings_sheet(false);
        }
        if self.places.len() > 1 {
            self.leave();
            self.ahead.extend(self.places.pop());
            self.open_page(false);
        }
    }

    pub fn forward(&mut self) {
        if let Some(place) = self.ahead.pop() {
            self.leave();
            self.places.push(place);
            self.open_page(false);
        }
    }

    /// The button beside the search box: the page as it is now, from its top.
    pub fn refresh(&mut self) {
        self.covers.forgive();
        if let Some(place) = self.places.last_mut() {
            place.y = 0.0;
        }
        let kind = self.place().kind.clone();
        self.kept.remove(&kind);
        self.open_page(false);
    }

    /// Settings over the page, which stays as it is.
    fn settings_sheet(&mut self, open: bool) {
        if self.sheet == open {
            return;
        }
        self.sheet = open;
        self.step += 1;
        self.ui.set_settings(open);
        if open {
            self.show_category();
        } else {
            self.watch.stop();
            self.set_page = Page::default();
            self.fill(SET, Vec::new());
            self.waiting();
        }
    }

    fn show_category(&mut self) {
        let name = self.category.clone();
        self.ui.set_category(name.as_str().into());
        self.ui.set_category_name(settings::name(&name).into());
        self.lists[SET].y = 0.0;
        self.ui.set_prefs_y(0.0);
        self.redraw();
        self.load_prefs(true);
        self.watch.start(TimerMode::Repeated, Duration::from_secs(4), || with(|a| a.load_prefs(false)));
    }

    /// The same page with another filter, mood or tab.
    fn change(&mut self, id: &str) {
        if let Some(place) = self.places.last_mut() {
            (place.id, place.y) = (id.into(), 0.0);
        }
        self.open_page(false);
    }

    /// The player is back after it was away: it only knows songs it has listed since.
    fn again(&mut self) {
        self.kept.clear();
        self.covers.forgive();
        self.say("");
        self.open_page(false);
        self.sidebar();
        self.settings();
    }

    /// `quietly`: what is there stays until the answer comes, for a page asked for again by itself.
    fn open_page(&mut self, quietly: bool) {
        let load = self.load.fetch_add(1, Ordering::Relaxed) + 1;
        self.fetching = false;
        if self.waits.take().is_some() {
            self.unsay();
        }
        self.left.clear();
        self.stuck = false;
        self.drop_carry();
        self.ui.global::<G>().set_find(SharedString::new());
        self.step += 1;
        self.retry.stop();
        let place = self.place().clone();
        // A page of its own lights none of them, but Liked Music in the side menu is the Library's.
        let listed = ["LM", "FEmusic_liked_videos"].contains(&place.id.as_str());
        self.ui.set_tab(if listed { "library" } else { &place.kind }.into());
        self.ui.set_can_back(self.places.len() > 1);
        // Back at an earlier search: the box says what this page is of.
        if place.kind == "search" {
            self.ui.set_words(place.title.as_str().into());
        }
        self.ui.set_can_forward(!self.ahead.is_empty());
        let kept = if place.id.is_empty() { self.kept.remove(&place.kind).filter(|(_, at)| at.elapsed() < OLD) } else { None };
        if let Some((page, _)) = kept {
            self.page = page;
            return self.shown(place.y);
        }
        if place.kind == "together" {
            self.page = settings::together(&self.live.jam, &self.live.address, &self.live.name);
            return self.shown(place.y);
        }
        if place.kind == "library" && !["downloads", "cached"].contains(&place.id.as_str()) && self.signed_in == Some(false) {
            self.page = pages::page("library", &place.id, "", &json!({ "podcasts": self.podcasts(), "note": format!("Your library shows here once you are signed in. {}", settings::sign_in_at(&self.live.address)) }));
            return self.shown(0.0);
        }
        if !quietly {
            // The chips stay where they are while what they pick loads.
            let mut head: Vec<Block> = std::mem::take(&mut self.page.blocks).into_iter().take(1).filter(|b| matches!(b, Block::Chips(_)) && place.kind == "home").collect();
            if place.kind == "library" {
                head = pages::library(&place.id, self.podcasts() == true);
            }
            let waiting = pages::waiting(&place.kind, &place.id, &place.title, !head.is_empty());
            self.page = Page { blocks: head.into_iter().chain(waiting).collect(), more: More::None, ..Default::default() };
            self.shown(0.0);
        }
        let path = match place.kind.as_str() {
            "home" if place.id.is_empty() => "home".into(),
            "home" => format!("home?params={}", enc(&place.id)),
            "explore" => "home?explore=1".into(),
            "search" => format!("search?q={}&filter={}", enc(&place.title), enc(&place.id)),
            "library" => match place.id.as_str() {
                "playlists" => "library".into(),
                "songs" => "playlist?id=FEmusic_liked_videos".into(),
                "liked" => "playlist?id=LM".into(),
                "history" | "downloads" | "cached" => place.id.clone(),
                tab => format!("shelf?tab={}", enc(tab)),
            },
            "listenagain" => format!("listenagain?params={}", enc(&place.id)),
            "local" | "newreleases" | "related" | "comments" | "credits" => place.kind.clone(),
            kind => format!("{kind}?id={}", enc(&place.id)),
        };
        self.away(
            move |api| api.ask(&path, None),
            move |a, answer| {
                if a.load.load(Ordering::Relaxed) != load {
                    return;
                }
                match answer {
                    Ok(mut data) => {
                        if place.kind == "library" {
                            data["podcasts"] = a.podcasts();
                        }
                        if place.kind == "credits" {
                            let c = &a.current;
                            data["song"] = json!([["Title", c.title.as_str()], ["Artists", c.artists.as_str()], ["Album", c.album.as_str()], ["Length", c.time.as_str()]]);
                        }
                        if place.kind == "home" {
                            a.side.drop_hidden(&mut data);
                        }
                        if place.kind == "comments" {
                            data["signed_in"] = json!(a.signed_in == Some(true));
                            a.comments = data.clone();
                        }
                        a.page = pages::page(&place.kind, &place.id, &place.title, &data);
                        if place.kind == "home" {
                            side::section_menus(&mut a.page.blocks);
                        }
                        a.add_tools(&place, &data);
                        if place.kind == "credits" && !place.id.starts_with("local-") {
                            a.upload_date(&place.id);
                        }
                        a.add_buttons(&place, &data);
                        a.suggested.clear();
                        if place.kind == "playlist" && a.signed_in == Some(true) && !["LM", "FEmusic_liked_videos"].contains(&place.id.as_str()) {
                            a.suggest_songs(place.id.clone());
                        }
                        a.left = data["resume"].as_str().unwrap_or_default().to_owned();
                        a.page.resume(&a.left, &a.current.id);
                    }
                    Err(why) => {
                        a.stuck = !matches!(why, Failed::Said(_));
                        a.page = a.failed(why);
                    }
                }
                let y = if quietly { -a.ui.get_page_y() / a.u() } else { place.y };
                a.shown(y);
                a.hear_ratings();
                if let More::Playlist(id) = a.page.more {
                    a.rest(load, id);
                }
            },
        );
    }

    fn podcasts(&self) -> Value {
        self.prefs.get("libsettings").map(|l| l["podcasts"].clone()).unwrap_or_default()
    }

    /// The player's own files need no internet, and the page comes by itself when that is back.
    fn failed(&mut self, why: Failed) -> Page {
        // The Library's other tabs may well be there: the downloads need no internet.
        let place = self.place();
        let mut blocks = if place.kind == "library" { pages::library(&place.id, self.podcasts() == true) } else { Vec::new() };
        self.offline = matches!(&why, Failed::Said(text) if ["internet", "network", "connect", "reach", "timed out"].iter().any(|w| text.contains(w)));
        if matches!(why, Failed::Said(_)) {
            self.retry.start(TimerMode::SingleShot, Duration::from_secs(20), || with(|a| a.open_page(true)));
            blocks.push(Block::Note(format!("{} Trying again every 20 seconds.", why.text())));
            if self.place().kind != "local" && self.offline {
                blocks.push(Block::Note("Songs in My files play without the internet.".into()));
            }
            blocks.push(Block::Chips(vec![cell("retry", "", "Try again"), cell("tab", "local", "My files")]));
        } else {
            blocks.push(Block::Note(why.text()));
        }
        Page { blocks, more: More::None, ..Default::default() }
    }

    /// The page that is open, asked for again and left where it was.
    fn reload(&mut self) {
        self.mark();
        self.open_page(false);
    }

    /// The player can't be reached: said at once, and over everything when it lasts.
    fn trouble(&mut self, why: &Failed, times: u32) {
        self.clock.running = false;
        self.run_clock();
        if times == 1 && !self.current.id.is_empty() {
            return self.say("Waiting for the player…");
        }
        self.say("");
        self.close_menu();
        self.ui.set_trouble("Waiting for the player…".into());
        self.ui.set_remedy(match why {
            Failed::Key => "The music player on this Pi isn’t running yet, or hasn’t let this screen in. If this stays, check that both run as the same user: only the player’s own can read its key.",
            _ => "The music player on this Pi isn’t running yet. This screen goes on by itself as soon as it is.",
        }.into());
    }

    /// `page` on the screen, scrolled to `y`.
    fn shown(&mut self, y: f32) {
        self.lists[PAGE].y = y;
        self.layout();
        // It may be shorter than it was.
        let l = &mut self.lists[PAGE];
        l.y = y.min(l.total() + 24.0 - l.h).max(0.0);
        let y = l.y;
        self.near(PAGE);
        self.ui.set_page_y(-y * self.u());
        if self.gpu() {
            self.ui.invoke_page_in();
        }
        self.fetch_more();
    }

    /// A long playlist's later songs, added as the player gets them.
    fn rest(&self, load: u64, id: u64) {
        let (api, now) = (self.api.clone(), self.load.clone());
        std::thread::spawn(move || {
            let (mut from, mut failed) = (0, 0);
            while now.load(Ordering::Relaxed) == load {
                std::thread::sleep(Duration::from_secs(1));
                let Ok(data) = api.ask(&format!("playlist_more?load={id}&from={from}"), None) else {
                    failed += 1;
                    if failed < 10 {
                        continue;
                    }
                    // What waits for the end goes on with the songs that are here.
                    return on_ui(move |a| {
                        if a.load.load(Ordering::Relaxed) == load {
                            a.add_songs(&Value::Null, true);
                        }
                    });
                };
                failed = 0;
                let (count, done) = (data["tracks"].as_array().map_or(0, Vec::len), data["done"] == true);
                from += count;
                if count > 0 || done {
                    on_ui(move |a| {
                        if a.load.load(Ordering::Relaxed) == load {
                            a.add_songs(&data["tracks"], done);
                        }
                    });
                }
                if done {
                    return;
                }
            }
        });
    }

    /// `done`: every one is here.
    fn add_songs(&mut self, tracks: &Value, done: bool) {
        for block in &mut self.page.blocks {
            if let Block::Songs(cells) = block {
                cells.extend(tracks.as_array().into_iter().flatten().map(|t| pages::song(t, "track")));
            }
        }
        self.page.resume(&self.left, &self.current.id);
        if done {
            self.page.more = More::None;
            // Only now is it known how long it all plays.
            let songs = self.page.songs().to_vec();
            if let Some(Block::Album { cells, .. }) = self.page.blocks.first_mut() {
                cells[0].by = pages::length(&songs, cells[0].on).into();
            }
        }
        self.layout();
        if done && let Some(what) = self.waits.take() {
            self.whole_list(what);
        }
    }

    /// The next part of Home or of Listen again, a screen before its end is reached.
    fn fetch_more(&mut self) {
        let l = &self.lists[PAGE];
        if self.fetching || l.h <= 0.0 || l.y + l.h * 2.0 < l.total() {
            return;
        }
        let path = match &self.page.more {
            More::Home(token) => format!("home?more={}", enc(token)),
            More::Again(token) => format!("listenagain?more={}", enc(token)),
            More::History(token) => format!("history?more={}", enc(token)),
            _ => return,
        };
        self.fetching = true;
        let load = self.load.load(Ordering::Relaxed);
        self.away(
            move |api| api.ask(&path, None),
            move |a, answer| {
                if a.load.load(Ordering::Relaxed) != load {
                    return;
                }
                a.fetching = false;
                // One that didn't come is asked for again by the next scroll.
                let Ok(mut data) = answer else { return };
                a.side.drop_hidden(&mut data);
                if let More::History(token) = &a.page.more {
                    // A token that comes back again ends the list too.
                    let next = data["continuation"].as_str().filter(|t| !t.is_empty() && t != token).map(str::to_owned);
                    a.add_songs(&data["tracks"], next.is_none());
                    if let Some(next) = next {
                        a.page.more = More::History(next);
                    }
                    a.hear_ratings();
                    return a.fetch_more();
                }
                let old = std::mem::take(&mut a.page.more);
                let token = data["more"].as_str().unwrap_or_default().to_owned();
                match &old {
                    More::Home(_) => {
                        let mut new = pages::shelves(&data["sections"]);
                        side::section_menus(&mut new);
                        a.page.blocks.extend(new);
                    }
                    _ => {
                        let new = pages::page("listenagain", "", "", &data);
                        let cells = new.blocks.into_iter().find_map(|b| if let Block::Wrap(c) = b { Some(c) } else { None }).unwrap_or_default();
                        if let Some(Block::Wrap(all)) = a.page.blocks.last_mut() {
                            all.extend(cells);
                        }
                    }
                }
                let more = if matches!(old, More::Home(_)) { More::Home(token.clone()) } else { More::Again(token.clone()) };
                // A token that comes back again ends the list too.
                if !token.is_empty() && more != old {
                    a.page.more = more;
                }
                a.layout();
                a.hear_ratings();
                a.fetch_more();
            },
        );
    }

    /// The ratings the player knows for the songs it has just listed.
    fn hear_ratings(&self) {
        self.away(
            |api| api.ask("ratings", None),
            |a, answer| {
                let Ok(Value::Object(all)) = answer else { return };
                a.ratings.extend(all.into_iter().filter_map(|(id, r)| Some((id, r.as_str()?.to_owned()))));
                a.rated();
            },
        );
    }

    /// The hearts, after a rating changed.
    fn rated(&mut self) {
        for list in 0..self.lists.len() {
            let l = &self.lists[list];
            let rows = l.rows[l.range.clone()].to_vec();
            self.dress(list, &rows);
        }
        self.ui.set_rating(self.ratings.get(self.current.id.as_str()).cloned().unwrap_or_default().into());
    }

    fn sidebar(&mut self) {
        if self.signed_in != Some(true) {
            self.side.lists.clear();
            return self.fill_side();
        }
        self.away(
            |api| api.ask("library", None),
            |a, answer| {
                // Library says what went wrong when it is opened.
                let Ok(data) = answer else {
                    Timer::single_shot(Duration::from_secs(60), || with(|a| if a.lists[SIDE].rows.is_empty() { a.sidebar() }));
                    return;
                };
                let cells = data["playlists"].as_array().into_iter().flatten().map(|v| Cell { by: pages::text(&v["subtitle"]), ..cell("playlist", v["id"].as_str().unwrap_or_default(), v["title"].as_str().unwrap_or_default()) });
                a.side.lists = cells.collect();
                a.fill_side();
            },
        );
    }

    fn settings(&mut self) {
        self.load_pref("settings", false);
        self.load_pref("outputs", false);
        self.load_pref("libsettings", false);
        self.photo();
        self.address();
    }

    /// Another network may have given the Pi another one.
    fn address(&self) {
        self.away(|api| api.address(), |a, address| {
            a.live.address = address.unwrap_or_default();
            a.redraw();
        });
    }

    // Settings.

    fn load_pref(&mut self, path: &'static str, tell: bool) {
        if !self.asking.insert(path) {
            return;
        }
        let changed = self.changed.get(path).copied();
        self.away(move |api| api.ask(path, None), move |a, answer| {
            a.asking.remove(path);
            match answer {
                // Changed here meanwhile: this is from before.
                Ok(_) if a.changed.get(path).copied() != changed => {}
                Ok(data) => a.learn(path, data),
                Err(why) if tell => a.say(&why.text()),
                Err(_) => {}
            }
        });
    }

    /// `opened`: also those that take the player long, or rarely change.
    fn load_prefs(&mut self, opened: bool) {
        let category = self.category.clone();
        for path in settings::needs(&category) {
            // Spotify's library comes in after its sign-in.
            let waits = *path == "spotify" && self.prefs.get(path).is_some_and(|s| s["account"]["state"] == "loading");
            // An older player has no such list.
            if *path == "song_sounds" && self.live.own_sound.is_null() {
                continue;
            }
            if opened || waits || !["account", "speaker", "sources", "spotify"].contains(path) {
                self.load_pref(path, opened);
            }
        }
        if opened && category == "account" {
            self.photo();
            self.address();
        }
    }

    /// The player gets the account's picture ready when asked, then has it among the covers.
    fn photo(&self) {
        let side = (36.0 * self.unit()).round() as u32;
        self.away(
            move |api| {
                let there = api.ask("photo", None).is_ok_and(|p| p["photo"] == true);
                there.then(|| api.bytes("cover/account", None).ok()).flatten().and_then(|b| covers::cut(&b, &Key { id: String::new(), width: side, height: side, radius: side / 2, shade: false }))
            },
            |a, picture| {
                if picture.is_some() {
                    a.live.photo += 1;
                    a.redraw();
                }
                a.ui.set_photo(picture.map(Image::from_rgba8_premultiplied).unwrap_or_default());
            },
        );
    }

    /// What the player answered about its settings.
    fn learn(&mut self, path: &'static str, data: Value) {
        if self.prefs.get(path) == Some(&data) {
            return;
        }
        match path {
            "settings" => {
                self.ui.set_autoplay(data["autoplay"] == true);
                let lyrics = data["lyrics"] != false;
                self.ui.set_has_lyrics(lyrics);
                if !lyrics {
                    self.ui.set_lyrics(false);
                }
            }
            "outputs" => self.output_lit(&data),
            _ => {}
        }
        self.prefs.insert(path, data);
        // A place that came or went shows in the open menu too.
        if self.open == Open::Outputs && self.ui.get_menu() && ["outputs", "settings"].contains(&path) {
            self.outputs_menu();
        }
        self.redraw();
    }

    /// Settings as they are now, each row in its place.
    fn redraw(&mut self) {
        if !self.sheet {
            return;
        }
        self.set_page = settings::page(&self.category, &self.prefs, &self.live);
        self.waiting();
        let rows = self.set_page.rows(self.ui.get_set_w() / self.u());
        self.fill(SET, rows);
    }

    pub fn category(&mut self, name: &str) {
        if name == "search" {
            return self.ask_for("Search settings", &self.live.search.clone(), "Search", Act::FindSetting);
        }
        self.category = name.into();
        self.show_category();
        if self.gpu() {
            self.ui.invoke_page_in();
        }
    }

    /// Which row of its card a row of the page is, and the card.
    fn setting(&mut self, row: usize) -> Option<&mut settings::Item> {
        // Listen together has such rows on a page of its own.
        let (rows, page) = if self.sheet { (&self.lists[SET].rows, &mut self.set_page) } else { (&self.lists[PAGE].rows, &mut self.page) };
        let block = rows.get(row)?.block;
        let first = rows.iter().position(|r| r.block == block)?;
        match page.blocks.get_mut(block as usize)? {
            Block::Set(items) => items.get_mut(row - first),
            _ => None,
        }
    }

    pub fn set(&mut self, row: usize, n: usize, x: f32, y: f32) {
        let Some(item) = self.setting(row) else { return };
        let title = item.title.clone();
        let Some((_, act)) = item.controls.get(n).cloned() else { return };
        match act {
            Do::Send { path: "jam/start", .. } => self.save("jam/start", json!({ "name": self.live.name })),
            Do::Send { path, body, ask: None } => self.save(path, body),
            Do::Send { path, body, ask: Some([question, meaning, yes]) } => {
                self.ask(&question, &meaning, &yes, Act::Set(path, body));
            }
            Do::Pick { path, options } => {
                let lines = options.into_iter().map(|(label, on, body)| (on, "", label, if on && path != "outputs" { Act::Nothing } else { Act::Set(path, body) })).collect();
                self.open_menu(&title, "", lines, x, y);
            }
            Do::BitPerfect => self.bit_perfect(),
            Do::Fit(what) => self.fit_by(what),
            Do::Saver => self.saver_on(),
            Do::Join => self.ask_for("Room code", "", "Join", Act::Join),
            Do::Name => self.ask_for("Your name", &self.live.name.clone(), "Save", Act::Name),
            Do::ShowSection(title) => self.hide_section(&title, false),
            Do::Comment(what) => self.comment(what),
            Do::Exit => {
                let meaning = settings::exit_meaning(std::env::var_os("WAYLAND_DISPLAY").is_some());
                self.ask("Exit the kiosk?", &meaning, "Exit", Act::Exit);
            }
            Do::Slide { .. } | Do::Band => {}
        }
    }

    /// A slider at `at`; kept once it is let go. -1: a scroll took the finger over.
    pub fn slide(&mut self, row: usize, n: usize, at: f32, done: bool) {
        if at < 0.0 {
            return self.redraw();
        }
        let Some(item) = self.setting(row) else { return };
        let Some((cell, act)) = item.controls.get_mut(n) else { return };
        let (path, key, scale) = match act {
            Do::Slide { path, key, scale } => (*path, *key, *scale),
            Do::Band => ("settings", "eq", settings::BAND),
            _ => return,
        };
        let value = scale.value(at);
        (cell.value, cell.time) = (scale.at(value), settings::shown(key, value).into());
        let cell = cell.clone();
        self.lists[SET].rows[row].cells.set_row_data(n, cell);
        if done {
            let body = if key == "eq" {
                // The other bands as the player has them: a preset's may lie between two steps.
                let mut gains = self.prefs.get("settings").map(|s| s["eq"].clone()).unwrap_or_default();
                gains[n] = settings::number(value);
                json!({ "eq": gains, "equalizer": true })
            } else {
                json!({ key: settings::number(value) })
            };
            self.save(path, body);
        }
    }

    fn bit_perfect(&mut self) {
        let now = self.prefs.get("settings").cloned().unwrap_or_default();
        let neutral = settings::neutral();
        if !settings::bit_perfect(&now) {
            self.before = neutral.keys().map(|k| (k.clone(), now[k].clone())).collect();
            return self.save("settings", Value::Object(neutral));
        }
        // Switched on elsewhere, or before this screen started: only there are they known.
        match self.before.take() {
            Value::Null => self.say("Your settings from before aren’t known on this screen. Set them again in Settings, Sound."),
            before => self.save("settings", before),
        }
    }

    /// Tells the player, and shows what it makes of it.
    fn save(&mut self, path: &'static str, body: Value) {
        // The kiosk's own, kept on this Pi.
        if path == "saver" {
            return self.keep_saver(body["minutes"].as_u64().unwrap_or(0) as u32);
        }
        if path == "wave" {
            self.side.keep_wave(body["on"] == true);
            self.live.wave = self.side.wave;
            self.wave_later();
            return self.redraw();
        }
        if ["channel", "speaker", "spotify/signout"].contains(&path) {
            self.say("Working on it…");
        }
        let turn = self.changed.entry(path).or_default();
        *turn += 1;
        let turn = *turn;
        // Shown at once: the next change starts from this one, not from what the player said last.
        if ["settings", "playback", "libsettings", "extras"].contains(&path) && let Some(now) = self.prefs.get_mut(path) {
            settings::merge(now, &body);
            if let Some(on) = body["autoplay"].as_bool() {
                self.ui.set_autoplay(on);
            }
            self.redraw();
        }
        let _ = self.saves.send((path, body, turn));
    }

    /// The player's answer to a change.
    fn saved(&mut self, path: &'static str, body: &Value, turn: u64, answer: Result<Value, Failed>) {
        let last = self.changed.get(path) == Some(&turn);
        let data = match answer {
            Ok(data) => data,
            Err(why) => {
                self.say(&why.text());
                // As the player has it, not as it was wished.
                if last {
                    self.load_pref(path_of(path), false);
                    self.redraw();
                }
                return;
            }
        };
        self.unsay();
        match path {
            "channel" => {
                self.forget_account();
                self.photo();
                self.sidebar();
                self.load_pref("account", true);
                self.open_page(true);
            }
            "lastfm" | "listenbrainz" | "discord" => self.load_pref("account", true),
            "spotify/signout" => self.learn("spotify", data),
            "song_sound/forget" => self.learn("song_sounds", data),
            "hide_artist" | "hide_song" | "song_sound" | "playback/sleep" | "jam/start" | "jam/control" | "jam/leave" | "shuffle" => {
                // It may be older than a press since.
                self.state(&data, 0);
                let name = |key: &str| body[key].as_str().unwrap_or_default().to_owned();
                match path {
                    "hide_artist" if body["on"] == true => self.say(&format!("{} is hidden. Bring them back in Settings, Content & ratings.", name("name"))),
                    "hide_song" if body["on"] == true => self.say(&format!("{} is hidden. Bring it back in Settings, Content & ratings.", name("title"))),
                    _ => {}
                }
            }
            _ => {
                if ["hide_explicit", "restricted", "podcasts"].iter().any(|key| body.get(key).is_some()) {
                    self.kept.clear();
                    self.open_page(true);
                }
                if last {
                    self.learn(path, data);
                }
            }
        }
    }

    /// Another account has other pages, likes and songs in its library.
    fn forget_account(&mut self) {
        self.kept.clear();
        self.ratings.clear();
        self.saved.clear();
    }

    fn song_hidden(&self, id: &str) -> bool {
        self.live.hidden_songs.as_array().into_iter().flatten().any(|s| s["id"] == id)
    }

    fn is_hidden(&self, id: &str) -> bool {
        self.live.hidden.as_array().into_iter().flatten().filter_map(|a| a["ids"].as_array()).flatten().any(|i| i == id)
    }

    /// What an artist's, an album's or a playlist's page offers besides playing, as far as the
    /// account can.
    fn add_buttons(&mut self, place: &Place, data: &Value) {
        let signed = self.signed_in == Some(true);
        let hide = if self.is_hidden(&place.id) { "Unhide artist" } else { "Hide artist" };
        let saved = self.lists[SIDE].rows.iter().any(|r| r.cells.iter().any(|c| c.id == place.id.as_str()));
        match self.page.blocks.first_mut() {
            Some(Block::Artist { cells, .. }) => {
                if let Some(channel) = data["channel"].as_str().filter(|_| signed) {
                    cells.push(cell("subscribe", channel, if data["subscribed"] == true { "Subscribed" } else { "Subscribe" }));
                }
                cells.push(cell("hide", &place.id, hide));
            }
            Some(Block::Album { cells, .. }) if cells.len() > 1 => {
                cells.push(cell("select", "", "Select"));
                let own = ["LM", "FEmusic_liked_videos"].contains(&place.id.as_str());
                if signed && !own && data["owned"] != true {
                    // Only of playlists is it known whether they are in it.
                    cells.push(if saved { cell("save", "off", "Remove from library") } else { cell("save", "on", "Save to library") });
                }
                cells.push(cell("download", "", "Download"));
                cells.push(cell("options", "", "More options"));
            }
            _ => {}
        }
    }

    /// More options of an album's or a playlist's page.
    fn list_menu(&mut self) {
        let place = self.place().clone();
        let mut lines = vec![(false, "\u{e23f}", "Play next".to_owned(), Act::Whole("next")), (false, "\u{e2e0}", "Add to queue".to_owned(), Act::Whole("queue"))];
        if self.signed_in == Some(true) && place.kind == "album" {
            lines.push((false, "\u{e1b2}", "Remove from library".to_owned(), self.save_list(&place, false)));
        } else if self.signed_in == Some(true) && place.id != "FEmusic_liked_videos" {
            let lib = self.prefs.get("libsettings");
            let liked = place.id == "LM";
            let on = if liked { lib.is_some_and(|l| l["download_liked"] == true) } else { lib.and_then(|l| l["kept"].as_array()).is_some_and(|k| k.iter().any(|id| *id == place.id.as_str())) };
            lines.push((on, if on { "\u{e06c}" } else { "\u{e0b2}" }, "Keep downloaded".to_owned(), Act::Set("libsettings", if liked { json!({ "download_liked": !on }) } else { json!({ "keep": place.id, "on": !on }) })));
        }
        if self.signed_in == Some(true) && place.kind == "playlist" {
            lines.extend(self.side.choices(&place.id));
        }
        if let Some(Block::Album { owned: true, title, .. }) = self.page.blocks.first() && place.kind == "playlist" {
            lines.push((false, "", "Rename".to_owned(), Act::Rename(place.id.clone(), title.to_string())));
            lines.push((false, "", "Delete playlist".to_owned(), Act::Delete(place.id.clone(), title.to_string())));
        }
        let kind = match place.kind.as_str() {
            "album" => Some("album"),
            "playlist" if !["LM", "FEmusic_liked_videos"].contains(&place.id.as_str()) => Some("playlist"),
            _ => None,
        };
        if kind.is_some() {
            let id = place.id.trim_start_matches("VL");
            let path = if place.kind == "album" { "browse/" } else { "playlist?list=" };
            lines.push((false, "", "Show link".to_owned(), Act::Link(format!("https://music.youtube.com/{path}{id}"))));
        }
        let g = self.ui.global::<G>();
        let (x, y) = (g.get_press_x(), g.get_press_y());
        self.open_menu(&place.title, "", lines, x, y);
        if let Some(kind) = kind {
            self.offer_pin(kind, place.id);
        }
    }

    /// Something with all songs of the page's list: a long one may still be coming in.
    fn whole_list(&mut self, what: &'static str) {
        if matches!(self.page.more, More::Playlist(_)) {
            self.waits = Some(what);
            return self.say("Loading the whole list…");
        }
        let place = self.place();
        // The player takes so many at once.
        let ids: Vec<&str> = self.page.songs().iter().map(|s| s.id.as_str()).take(5000).collect();
        let (path, body, say) = match what {
            "download" => {
                let title = match self.page.blocks.first() { Some(Block::Album { title, .. }) => title.as_str(), _ => "" };
                ("download_list", json!({ "ids": ids, "title": title, "id": place.id, "album": place.kind == "album" }), "Downloading. The songs play from the Pi once they are here.")
            }
            what => ("queue", json!({ "ids": ids, "next": what == "next" }), if what == "next" { "Playing next" } else { "Added to queue" }),
        };
        self.send(Post { path: path.into(), body, say, ..Default::default() });
    }

    /// This page's list went into the library, or out of it.
    fn kept_list(&mut self, id: &str, on: bool) {
        if self.place().kind == "playlist" && self.place().id == id && let Some(Block::Album { cells, .. }) = self.page.blocks.first_mut() {
            for c in cells.iter_mut().filter(|c| c.kind == "save") {
                *c = if on { cell("save", "off", "Remove from library") } else { cell("save", "on", "Save to library") };
            }
            self.layout();
        }
        self.sidebar();
    }

    fn save_list(&self, place: &Place, on: bool) -> Act {
        Act::Slow("save_library", json!({ "id": place.id, "kind": place.kind, "on": on }), if on { "Saved to your library" } else { "Removed from your library" }.into())
    }

    fn subscribe(&mut self, channel: String, on: bool) {
        let load = self.load.load(Ordering::Relaxed);
        self.away(move |api| api.ask("subscribe", Some(&json!({ "id": channel, "on": on }))), move |a, answer| {
            if let Err(why) = answer {
                return a.say(&why.text());
            }
            if a.load.load(Ordering::Relaxed) == load && let Some(Block::Artist { cells, .. }) = a.page.blocks.first_mut() {
                for c in cells.iter_mut().filter(|c| c.kind == "subscribe") {
                    c.title = if on { "Subscribed" } else { "Subscribe" }.into();
                }
                a.layout();
            }
        });
    }

    /// More of an artist's albums or singles.
    fn releases(&mut self, shelf: String) {
        for block in &mut self.page.blocks {
            if let Block::Shelf { pills, .. } = block && let Some(p) = pills.iter_mut().find(|p| p.kind == "releases" && p.id == shelf.as_str()) {
                // Pressed already.
                if p.title == "Loading…" {
                    return;
                }
                p.title = "Loading…".into();
            }
        }
        self.layout();
        let load = self.load.load(Ordering::Relaxed);
        let body = json!({ "id": self.place().id, "shelf": shelf.parse::<u64>().unwrap_or(0) });
        self.away(move |api| api.ask("artist/releases", Some(&body)), move |a, answer| {
            if a.load.load(Ordering::Relaxed) != load {
                return;
            }
            let new = answer.map_err(|why| a.say(&why.text())).ok();
            let width = a.page_width();
            a.page.more_releases(&shelf, new.as_ref(), width);
            a.layout();
        });
    }

    /// The button on a card: a song starts, or pauses if it is the one playing; an album, a
    /// playlist or an artist plays from its first song.
    pub fn play_card(&mut self, list: usize, row: usize, n: usize) {
        let Some(c) = self.cell_at(list, row, n) else { return };
        if c.kind == "song" {
            return if c.id == self.current.id { self.toggle() } else { self.post("radio", json!({ "id": c.id.as_str() })) };
        }
        self.step += 1;
        let step = self.step;
        self.say("Loading…");
        let path = format!("{}?id={}", c.kind, enc(&c.id));
        self.away(move |api| api.ask(&path, None), move |a, answer| {
            if a.step != step {
                return a.unsay();
            }
            match answer {
                Ok(data) => match first_song(&data) {
                    Some(id) => {
                        a.say("");
                        a.play(id);
                    }
                    None => a.say("No songs here."),
                },
                Err(why) => a.say(&why.text()),
            }
        });
    }

    /// Back to all a search found, from the page of one kind.
    pub fn whole(&mut self) {
        let words = &self.place().title;
        if self.places.iter().rev().nth(1).is_some_and(|p| p.kind == "search" && p.id == "all" && p.title == *words) {
            self.back();
        } else {
            self.change("all");
        }
    }

    fn hide(&self, id: &str, name: &str) -> Act {
        Act::Set("hide_artist", json!({ "ids": [id], "on": !self.is_hidden(id), "name": name }))
    }

    // What is pressed.

    fn cell_at(&self, list: usize, row: usize, n: usize) -> Option<Cell> {
        self.lists[list].rows.get(row)?.cells.row_data(n)
    }

    pub fn tap(&mut self, list: usize, row: usize, n: usize) {
        let Some(c) = self.cell_at(list, row, n) else { return };
        let (id, title) = (c.id.to_string(), c.title.to_string());
        self.by_hand();
        self.step += 1;
        if list == FOUND {
            self.ui.invoke_leave();
        }
        match c.kind.as_str() {
            "queue" if self.queue_picks.is_some() => self.pick_queued(row),
            "queue" if row as i32 == self.ui.global::<G>().get_at() => self.toggle(),
            "queue" => self.post("play", json!({ "index": row, "is": id })),
            "track" if c.pick != 0 => self.pick_song(c.at as usize),
            "track" => self.start(&id),
            "resume" => self.start(&id),
            "select" => self.select(),
            "sort" => self.sort_menu(),
            "newlist" => self.new_playlist(Vec::new()),
            "releases" => self.releases(id),
            "song" => self.post("radio", json!({ "id": id })),
            "chip" => {
                let id = if c.on { "" } else { &id };
                self.change(id);
            }
            "shelf" => self.change(&id),
            "found" => {
                let words = self.place().title.clone();
                self.open("search", &id, &words);
            }
            "history" => self.open("library", "history", ""),
            "play" => {
                if let Some(first) = self.ordered().first().cloned() {
                    self.start(&first);
                }
            }
            "shuffle" => {
                let songs = self.ordered();
                let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.subsec_nanos() as usize);
                if let Some(song) = songs.get(now / 1000 % songs.len().max(1)) {
                    self.start(song);
                    self.post("shuffle", json!({}));
                }
            }
            "radio" => {
                if let Some(first) = self.page.songs().first() {
                    self.post("radio", json!({ "id": first.id.as_str() }));
                }
            }
            "all" => {
                let block = self.lists[list].rows[row].block as usize;
                if let Some(Block::Shelf { cells, .. }) = self.page.blocks.get(block) {
                    self.post("play_list", json!({ "ids": cells.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), "index": 0 }));
                }
            }
            "countries" => {
                let all: Value = serde_json::from_str(&id).unwrap_or_default();
                let lines = all.as_array().into_iter().flatten().map(|c| (c["on"] == true, "", c["name"].as_str().unwrap_or_default().to_owned(), Act::Country(c["code"].as_str().unwrap_or_default().into())));
                let lines = lines.collect();
                let g = self.ui.global::<G>();
                let (x, y) = (g.get_press_x(), g.get_press_y());
                self.open_menu("Charts by country", "", lines, x, y);
            }
            "suggest" => {
                self.ui.set_words(title.into());
                self.submit();
            }
            "newreleases" => self.open("newreleases", "", &id),
            "listenagain" => self.open("listenagain", &id, "Listen again"),
            "download" => self.whole_list("download"),
            "again-shuffle" => self.shuffle_again(),
            "save" => {
                let act = self.save_list(&self.place().clone(), id == "on");
                self.act(act);
            }
            "options" if id.is_empty() => self.list_menu(),
            "options" => {
                let g = self.ui.global::<G>();
                let (x, y) = (g.get_press_x(), g.get_press_y());
                self.open_menu(&id, "", vec![(false, "\u{e1b2}", "Hide this section".to_owned(), Act::Section(id.clone()))], x, y);
            }
            "suggested" => self.suggest_songs(self.place().id.clone()),
            "subscribe" => self.subscribe(id, title == "Subscribe"),
            "retry" => {
                self.covers.forgive();
                self.reload();
            }
            "tab" => self.go(&id),
            "hide" => {
                let name = self.lists[list].rows[row].title.to_string();
                if let Act::Set(path, body) = self.hide(&id, &name) {
                    self.save(path, body);
                }
            }
            "" => {}
            kind => self.open(kind, &id, &title),
        }
    }

    /// A song of a list, with the list after it; a mix when the player has listed another since.
    fn play(&mut self, id: &str) {
        self.send(Post { path: "play".into(), body: json!({ "id": id }), or: Some(("radio", json!({ "id": id }))), ..Default::default() });
    }

    pub fn toggle(&mut self) {
        if self.current.id.is_empty() {
            return;
        }
        // Shown at once; the player's next answer has the last word.
        self.playing = !self.playing;
        self.ui.set_playing(self.playing);
        self.clock = Clock { position: self.clock.now(), running: self.playing, asked: Instant::now(), duration: self.clock.duration, lines: std::mem::take(&mut self.clock.lines) };
        self.run_clock();
        self.post(if self.playing { "resume" } else { "pause" }, json!({}));
    }

    pub fn transport(&mut self, path: &str) {
        self.post(path, json!({}));
    }

    pub fn seek(&mut self, to: f64) {
        if self.clock.duration > 0.0 {
            self.seek_to(to * self.clock.duration);
        }
    }

    pub fn sing_from(&mut self, line: i32) {
        // Back to the line being sung: nothing to seek.
        if line < 0 {
            let now = self.ui.get_line_next();
            self.ui.set_line_next(-1);
            self.ui.set_line_next(now);
        } else if let Some(&at) = self.clock.lines.get(line as usize) {
            self.seek_to(at.max(0.0));
        }
    }

    fn seek_to(&mut self, position: f64) {
        (self.clock.position, self.clock.asked) = (position, Instant::now());
        self.run_clock();
        self.post("seek", json!({ "position": position }));
    }

    pub fn volume(&mut self, to: f32) {
        self.ui.set_volume(to);
        self.post("volume", json!({ "volume": to }));
    }

    pub fn mute(&mut self) {
        let now = self.ui.get_volume();
        if now > 0.0 {
            self.loud = now;
        }
        self.volume(muted(now, self.loud));
    }

    pub fn rate_current(&mut self, rating: &str) {
        let id = self.current.id.to_string();
        let same = self.ratings.get(&id).is_some_and(|r| r == rating);
        self.rate(id, if same { "none" } else if rating == "like" { "like" } else { "dislike" });
    }

    /// The heart or the thumb of a song in a list.
    pub fn rate_cell(&mut self, list: usize, row: usize, n: usize, rating: &str) {
        let Some(c) = self.cell_at(list, row, n) else { return };
        let same = self.ratings.get(c.id.as_str()).is_some_and(|r| r == rating);
        self.rate(c.id.to_string(), if same { "none" } else if rating == "like" { "like" } else { "dislike" });
    }

    fn rate(&mut self, id: String, rating: &'static str) {
        if self.signed_in != Some(true) {
            return self.say("Sign in on your phone or computer to rate songs.");
        }
        let was = self.ratings.insert(id.clone(), rating.into()).unwrap_or_else(|| "none".into());
        self.rated();
        let say = match rating {
            "like" => "Liked",
            "dislike" => "Disliked",
            _ => "Rating removed",
        };
        self.send(Post { path: "like".into(), body: json!({ "id": id, "rating": rating }), say, was: Some((id, was)), ..Default::default() });
    }

    pub fn autoplay(&mut self) {
        let on = !self.ui.get_autoplay();
        self.ui.set_autoplay(on);
        self.save("settings", json!({ "autoplay": on }));
    }

    pub fn song_page(&mut self, kind: &str) {
        let c = self.current.clone();
        if kind == "artist" && !c.artist_id.is_empty() {
            self.open("artist", &c.artist_id, &c.artists);
        }
        if kind == "album" && !c.album_id.is_empty() {
            self.open("album", &c.album_id, &c.album);
        }
        if let Some(&(_, title)) = PANES.iter().find(|(k, _)| *k == kind) {
            self.open_pane(kind, &c.id, title);
        }
    }

    /// Of the song by its id, so that another song's page is not brought back.
    fn open_pane(&mut self, kind: &str, id: &str, title: &str) {
        if !self.drop_pane() {
            self.leave();
        }
        self.places.push(Place { kind: kind.into(), id: id.into(), title: title.into(), y: 0.0 });
        self.ahead.clear();
        self.ui.set_pane(kind.into());
        self.open_page(false);
    }

    // The menu.

    fn open_menu(&mut self, title: &str, text: &str, lines: Vec<(bool, &str, String, Act)>, x: f32, y: f32) {
        self.show_menu(title, text, lines, "");
        self.ui.set_menu_x(x);
        self.ui.set_menu_y(y);
        self.ui.set_question(false);
        self.ui.set_menu(true);
    }

    /// `about`: the last line is a switch, and this is what it does.
    fn show_menu(&mut self, title: &str, text: &str, lines: Vec<(bool, &str, String, Act)>, about: &str) {
        self.step += 1;
        self.open = Open::None;
        let end = lines.len();
        let choices: Vec<Choice> = lines.iter().enumerate().map(|(n, (on, _, label, _))| {
            // What plays it and where it leads are parts of their own.
            let part = |n: usize| lines.get(n).is_some_and(|l| l.2 == "Play next" || l.2.starts_with("Go to")) && lines.get(n.wrapping_sub(1)).is_some_and(|l| !l.2.starts_with("Go to"));
            let rule = part(n);
            let y = n as f32 * 38.0 + (0..=n).filter(|n| part(*n)).count() as f32 * 11.0;
            // The like heart and dislike thumb are outlines until pressed, filled once they are (mark 3 and 4).
            let mark = match (label.as_str(), *on) {
                ("Like song" | "Remove like", false) => 1,
                ("Like song" | "Remove like", true) => 3,
                ("Dislike song", false) => 2,
                ("Dislike song", true) => 4,
                _ => 0,
            };
            Choice { on: *on, icon: crate::icons::of(label).into(), label: label.into(), about: if n + 1 == end { about.into() } else { Default::default() }, y, rule, mark, head: false }
        }).collect();
        self.menu = lines.into_iter().map(|(.., act)| act).collect();
        self.ui.set_choices(ModelRc::from(Rc::new(VecModel::from(choices))));
        self.ui.set_menu_title(title.into());
        self.ui.set_menu_text(text.into());
        self.ui.set_menu_switch(!about.is_empty());
    }

    /// A question in the middle of the screen; `yes` does `act`.
    fn ask(&mut self, question: &str, meaning: &str, yes: &str, act: Act) {
        self.show_menu(question, meaning, vec![(false, "", yes.into(), act)], "");
        self.ui.set_asks(false);
        self.ui.set_yes(yes.into());
        self.ui.set_menu(false);
        self.ui.set_question(true);
    }

    /// A question for a name; `value` is what stands there.
    fn ask_for(&mut self, question: &str, value: &str, yes: &str, act: Act) {
        self.ask(question, "", yes, act);
        self.ui.set_question(false);
        self.ui.set_answer(value.into());
        self.ui.set_asks(true);
        self.ui.set_question(true);
    }

    fn close_menu(&mut self) {
        self.open = Open::None;
        self.ui.set_menu(false);
        self.ui.set_question(false);
    }

    pub fn more(&mut self, list: usize, row: usize, n: usize, x: f32, y: f32) {
        if let Some(c) = self.cell_at(list, row, n) {
            self.song_menu(&c, (list == QUEUE && row as i32 != self.ui.global::<G>().get_at()).then_some(row), x, y);
        }
    }

    pub fn current_menu(&mut self, x: f32, y: f32) {
        self.song_menu(&self.current.clone(), None, x, y);
    }

    /// `queued`: its place in the queue, from where it can be taken off.
    fn song_menu(&mut self, c: &Cell, queued: Option<usize>, x: f32, y: f32) {
        if c.id.is_empty() {
            return;
        }
        let id = c.id.to_string();
        let unwanted = || (false, "\u{e189}", "Not interested".to_owned(), Act::NotInterested(id.clone(), if c.kind == "track" { "song".into() } else { c.kind.to_string() }));
        // Of a card that isn't a song, that is all there is to do.
        if c.unwanted && !["song", "track", "queue"].contains(&c.kind.as_str()) {
            return self.open_menu(&c.title, &c.artists, vec![unwanted()], x, y);
        }
        let rating = self.ratings.get(&id).cloned().unwrap_or_default();
        let post = |path: &str, body: Value, say| Act::Post(Post { path: path.into(), body, say, ..Default::default() });
        let (liked, disliked) = (rating == "like", rating == "dislike");
        let icon = |hidden: bool| if hidden { "\u{e23f}" } else { "\u{e23e}" };
        // As song_actions in src/ui/widgets.rs.
        let mut lines = vec![
            (liked, "\u{e0f2}", if liked { "Remove like" } else { "Like song" }.to_owned(), Act::Rate(id.clone(), if liked { "none" } else { "like" })),
            (disliked, "\u{e189}", "Dislike song".to_owned(), Act::Rate(id.clone(), if disliked { "none" } else { "dislike" })),
        ];
        // An older player knows of no hidden songs.
        if self.live.hidden_songs.is_array() {
            let hidden = self.song_hidden(&id);
            lines.push((false, icon(hidden), if hidden { "Unhide song" } else { "Hide song" }.to_owned(), Act::Set("hide_song", json!({ "id": id, "title": c.title.as_str(), "on": !hidden }))));
        }
        if !c.artist_id.is_empty() {
            let hidden = self.is_hidden(&c.artist_id);
            // The first of them is the one the id is of.
            lines.push((false, icon(hidden), if hidden { "Unhide artist" } else { "Hide artist" }.to_owned(), self.hide(&c.artist_id, c.artists.split(", ").next().unwrap_or_default())));
        }
        if self.signed_in == Some(true) {
            lines.push((false, "\u{e23f}", "Add to playlist".to_owned(), Act::Playlists(vec![id.clone()])));
        }
        // In one's own playlist: out of it, or to another place in it (as the web's listActions).
        // Sorted, a song's neighbors aren't the playlist's.
        if let Some(Block::Album { owned: true, .. }) = self.page.blocks.first()
            && self.place().kind == "playlist"
            && !matches!(self.page.more, More::Playlist(_))
            && !c.set_id.is_empty()
            && let Some(at) = self.page.songs().iter().position(|s| s.set_id == c.set_id)
        {
            let list = self.place().id.clone();
            let songs = self.page.songs();
            // Inserted before the song that comes after it, as the server wants it.
            let moved = |to: usize| {
                let before = if to < at { to } else { to + 1 };
                json!({ "id": list, "set_id": c.set_id.as_str(), "before": songs.get(before).map(|s| s.set_id.to_string()) })
            };
            lines.push((false, "", "Remove from playlist".to_owned(), Act::Slow("playlist/remove", json!({ "id": list, "song": id, "set_id": c.set_id.as_str() }), "Saved".into())));
            let sorted = !self.page.sort.is_empty();
            if at > 0 && !sorted {
                lines.push((false, "", "Move up".to_owned(), Act::Slow("playlist/move", moved(at - 1), "Saved".into())));
            }
            if at + 1 < songs.len() && !sorted {
                lines.push((false, "", "Move down".to_owned(), Act::Slow("playlist/move", moved(at + 1), "Saved".into())));
            }
        }
        if let Some(index) = queued {
            lines.push((false, "\u{e1b2}", "Remove from queue".to_owned(), remove(index, &id)));
        }
        if let Some(saved) = self.saved.get(&id).copied().or((c.saved > 0).then_some(c.saved == 2)) {
            let (label, done) = if saved { ("Remove from library", "Removed from your library") } else { ("Save to library", "Saved to your library") };
            lines.push((false, "\u{e100}", label.to_owned(), Act::Slow("save_library", json!({ "kind": "song", "id": id, "on": !saved }), done.into())));
        }
        // A file of the Pi is there already, and so are the downloads.
        if self.in_downloads() && self.page.songs().iter().any(|s| s.id == c.id) {
            lines.push((false, "\u{e18e}", "Delete from downloads folder".to_owned(), Act::Slow("delete_download", json!({ "id": id }), "Deleted from the downloads folder".into())));
        } else if !id.starts_with("local-") {
            lines.push((false, "\u{e0b2}", "Download".to_owned(), Act::Slow("download", json!({ "id": id }), format!("Downloaded {}", c.title))));
        }
        lines.push((false, "\u{e23f}", "Play next".to_owned(), post("queue", json!({ "id": id, "next": true }), "Playing next")));
        if c.kind != "queue" {
            lines.push((false, "\u{e2e0}", "Add to queue".to_owned(), post("queue", json!({ "id": id }), "Added to queue")));
        }
        lines.push((false, "\u{e142}", "Start radio".to_owned(), post("radio", json!({ "id": id }), "")));
        if !c.album_id.is_empty() {
            lines.push((false, "\u{e494}", "Go to album".to_owned(), Act::Open("album", c.album_id.to_string(), c.album.to_string())));
        }
        if !c.artist_id.is_empty() {
            lines.push((false, "\u{e19f}", "Go to artist".to_owned(), Act::Open("artist", c.artist_id.to_string(), c.artists.to_string())));
        }
        if self.ui.get_hide_dislike() {
            lines.retain(|(.., act)| !matches!(act, Act::Rate(_, "dislike")));
        }
        if self.suggested.contains(&id) && self.place().kind == "playlist" {
            lines.push((false, "\u{e23f}", "Add to this playlist".to_owned(), Act::Slow("add_to_playlist", json!({ "playlist": self.place().id, "id": id }), "Added to the playlist".into())));
        }
        if c.upload {
            let meaning = format!("“{}” is deleted from your YouTube Music uploads. This can't be undone.", c.title);
            lines.push((false, "\u{e18e}", "Delete upload".to_owned(), Act::Ask("Delete upload?".into(), meaning, "Delete", Box::new(Act::Slow("upload/delete", json!({ "id": id }), "Deleted".into())))));
        }
        // There is nothing to copy to on a TV: the address is shown.
        if !id.starts_with("local-") {
            lines.push((false, "", "Show link".to_owned(), Act::Link(format!("https://music.youtube.com/watch?v={id}"))));
        }
        if c.unwanted {
            lines.push(unwanted());
        }
        self.open_menu(&c.title, &c.artists, lines, x, y);
        if !id.starts_with("local-") {
            self.offer_pin("song", id);
        }
    }

    fn in_downloads(&self) -> bool {
        !self.sheet && self.place().kind == "library" && self.place().id == "downloads"
    }

    pub fn unqueue(&mut self, index: usize) {
        if let Some(id) = self.queue.get(index).cloned() {
            self.act(remove(index, &id));
        }
    }

    pub fn clear_queue(&mut self) {
        let clear = Act::Post(Post { path: "queue/clear".into(), body: json!({}), ..Default::default() });
        self.ask("Clear the queue?", "The song playing stays.", "Clear", clear);
    }

    pub fn outputs(&mut self, x: f32, y: f32) {
        self.step += 1;
        let step = self.step;
        // What is known shows at once, and follows when the player has looked again.
        if self.prefs.contains_key("outputs") {
            self.ui.set_menu_x(x);
            self.ui.set_menu_y(y);
            self.outputs_menu();
            self.ui.set_menu(true);
            return self.load_pref("outputs", true);
        }
        self.away(
            |api| api.ask("outputs", None),
            move |a, answer| match answer {
                Ok(data) => {
                    a.learn("outputs", data);
                    if a.step == step {
                        a.outputs(x, y);
                    }
                }
                Err(why) => a.say(&why.text()),
            },
        );
    }

    /// The places for the sound, as the player told them last.
    fn outputs_menu(&mut self) {
        let Some(data) = self.prefs.get("outputs") else { return };
        let list = settings::outputs_list(data);
        let text = if ["failed", "unplugged"].iter().any(|s| data["state"] == *s) { data["error"].as_str().unwrap_or_default().to_owned() } else { String::new() };
        let mut lines: Vec<_> = list.into_iter().map(|(name, on, body)| (on, "", name, Act::Set("outputs", body))).collect();
        // As on the web page: YouTube's songs are lossy, so there is nothing to keep exact.
        let exact = self.prefs.get("settings").filter(|_| self.live.lossless).map(settings::bit_perfect);
        if let Some(on) = exact {
            lines.push((on, "", "Bit-perfect".into(), Act::BitPerfect));
        }
        self.show_menu("Audio output", &text, lines, if exact.is_some() { settings::BIT_PERFECT } else { "" });
        self.open = Open::Outputs;
    }

    /// The playing song's other versions, as the web page's menu on its quality.
    pub fn versions(&mut self, x: f32, y: f32) {
        self.step += 1;
        let step = self.step;
        self.away(
            |api| api.ask("state", None).and_then(|state| Ok((state, api.ask("local", None)?))),
            move |a, answer| match answer {
                Ok(_) if a.step != step => {}
                Ok((state, local)) => {
                    let back = a.swapped.as_ref().filter(|(_, file)| a.current.id == file.as_str()).map(|(song, _)| song.as_str());
                    let list = pages::versions(&state, &local, back);
                    if list.len() < 2 {
                        return;
                    }
                    let now = a.current.id.to_string();
                    let lines = list.into_iter().map(|v| (v.on, "", v.label, if v.on { Act::Nothing } else { Act::Swap(v.id, v.codec, now.clone()) })).collect();
                    a.open_menu("Audio quality", "", lines, x, y);
                }
                Err(why) => a.say(&why.text()),
            },
        );
    }

    /// Lit while the sound goes to a speaker of the network.
    fn output_lit(&self, data: &Value) {
        let now = data["list"].as_array().into_iter().flatten().find(|o| o["key"] == data["current"]);
        self.ui.set_output_lit(now.is_some_and(|o| o["kind"] != "local") && (data["state"] == "connecting" || data["state"] == "playing"));
    }

    pub fn choose(&mut self, n: usize) {
        let act = self.menu.get(n).cloned();
        // A switch shows what it did.
        if !matches!(act, Some(Act::BitPerfect)) {
            self.close_menu();
        }
        if let Some(act) = act {
            self.act(act);
        }
    }

    fn act(&mut self, act: Act) {
        self.step += 1;
        let step = self.step;
        match act {
            Act::Post(post) => self.send(post),
            Act::Rate(id, rating) => self.rate(id, rating),
            Act::Set(path, body) => self.save(path, body),
            Act::BitPerfect => self.bit_perfect(),
            Act::Nothing => {}
            Act::NotInterested(id, kind) => self.not_interested(id, kind),
            Act::Exit => std::process::exit(EXIT),
            Act::Swap(id, codec, from) => {
                self.post("swap", json!({ "id": id, "is": from, "position": self.clock.now(), "codec": codec }));
                self.swapped = id.starts_with("local-").then_some((from, id));
            }
            Act::Open(kind, id, title) => self.open(kind, &id, &title),
            Act::Playlists(songs) => self.playlists(songs, step),
            Act::NewPlaylist(songs) => self.new_playlist(songs),
            Act::Create(songs) => self.create_playlist(songs),
            Act::Rename(id, title) => {
                let name = self.ui.get_answer().trim().to_owned();
                if self.ui.get_asks() {
                    self.ui.set_asks(false);
                    self.act(Act::Slow("playlist/rename", json!({ "id": id, "title": name, "description": self.page.description }), "Saved".into()));
                } else {
                    self.ask_for("New name", &title, "Rename", Act::Rename(id, title.clone()));
                }
            }
            Act::Sort(key, sort) => self.sort(key, sort),
            Act::Section(title) => self.hide_section(&title, true),
            Act::Link(url) => self.ask("Link", &url, "OK", Act::Nothing),
            Act::Ask(question, meaning, yes, then) => self.ask(&question, &meaning, yes, *then),
            Act::FindSetting => {
                self.ui.set_asks(false);
                self.live.search = self.ui.get_answer().trim().to_owned();
                self.category = "search".into();
                self.show_category();
            }
            Act::Name => {
                self.ui.set_asks(false);
                self.keep_name(self.ui.get_answer().trim().to_owned());
            }
            Act::Write(path, params) => {
                self.ui.set_asks(false);
                self.write_comment(path, params, self.ui.get_answer().trim().to_owned());
            }
            Act::PinAgain(kind, id, pin) => self.pin_again(kind, id, pin),
            Act::Join => {
                self.ui.set_asks(false);
                let code = self.ui.get_answer().trim().to_owned();
                self.post("jam/join", json!({ "code": code, "name": self.live.name }));
            }
            Act::Pin(id, pin, on) => self.pin(id, pin, on),
            Act::Lyrics(change) => self.post("lyrics", change),
            Act::Whole(what) => self.whole_list(what),
            Act::Delete(id, title) => self.ask(&format!("Delete {title} from your YouTube Music account?"), "", "Delete", Act::Slow("playlist/delete", json!({ "id": id }), "Deleted".into())),
            Act::Slow(path, body, done) => {
                let (id, kind, on) = (body["id"].as_str().unwrap_or_default().to_owned(), body["kind"].clone(), body["on"] == true);
                self.say(if path.starts_with("playlist/") { "Saving…" } else { "Working on it…" });
                self.away(move |api| api.ask(path, Some(&body)), move |a, answer| match answer {
                    Ok(_) => {
                        a.say(&done);
                        // Beside the pages, and on the button that did it.
                        if path == "save_library" && kind == "song" {
                            a.saved.insert(id.clone(), on);
                        } else if path == "save_library" {
                            a.kept_list(&id, on);
                        }
                        if path == "upload/delete" && a.place().kind == "library" && a.place().id == "uploads" || path == "delete_download" && a.in_downloads() {
                            a.open_page(true);
                        }
                        // A playlist changed: its songs and the sidebar are loaded again; a deleted one is left.
                        if path == "playlist/delete" {
                            a.sidebar();
                            a.back();
                        } else if path.starts_with("playlist/") {
                            a.sidebar();
                            a.open_page(true);
                        }
                    }
                    Err(why) => {
                        a.say(&why.text());
                        // Shown moved already: as the player has it again.
                        if path == "playlist/move" {
                            a.open_page(true);
                        }
                    }
                });
            }
            Act::Country(code) => {
                let load = self.load.load(Ordering::Relaxed);
                self.say("Loading…");
                self.away(
                    move |api| api.ask("charts", Some(&json!({ "country": code }))),
                    move |a, answer| match answer {
                        Ok(data) if a.load.load(Ordering::Relaxed) == load => {
                            a.say("");
                            a.page = pages::page("explore", "", "", &data);
                            a.layout();
                        }
                        Ok(_) => a.say(""),
                        Err(why) => a.say(&why.text()),
                    },
                );
            }
        }
    }

    // The search box.

    /// The keyboard on the screen, unless a real one is plugged in.
    pub fn keyboard(&mut self) {
        self.away(|api| api.ask("keyboard", None), |a, answer| {
            let real = answer.is_ok_and(|a| a["physical"] == true);
            a.ui.set_keyboard(!real && (a.ui.get_searching() || a.ui.global::<G>().get_finding() || a.ui.get_question() && a.ui.get_asks()));
        });
    }

    pub fn typed(&mut self) {
        self.by_hand();
        let words = self.ui.get_words().trim().to_owned();
        if words.is_empty() {
            self.typing.stop();
            let cells = self.recent.iter().map(|w| Cell { on: true, ..cell("suggest", "", w) });
            let rows = uniform(cells, Kind::Suggest, 44.0);
            return self.fill(FOUND, rows);
        }
        self.typing.start(TimerMode::SingleShot, Duration::from_millis(250), move || {
            let words = words.clone();
            with(|a| {
                let path = format!("suggest?q={}", enc(&words));
                // Suggestions are a convenience: searching still works without them.
                a.away(move |api| api.ask(&path, None), move |a, answer| {
                    if let Ok(data) = answer.as_ref()
                        && a.ui.get_words().trim() == words
                    {
                        a.suggest(data);
                    }
                });
            });
        });
    }

    /// As YouTube Music: two searches, then the songs and albums it finds, then the rest.
    fn suggest(&mut self, data: &Value) {
        let mut terms = data["suggestions"].as_array().into_iter().flatten().filter_map(Value::as_str).take(8).map(|w| cell("suggest", "", w));
        let hits = data["hits"].as_array().into_iter().flatten().map(|h| Cell { by: pages::text(&h["subtitle"]), round: h["kind"] == "artist", ..cell(h["kind"].as_str().unwrap_or_default(), h["id"].as_str().unwrap_or_default(), h["title"].as_str().unwrap_or_default()) });
        let mut rows = uniform(terms.by_ref().take(2), Kind::Suggest, 44.0);
        rows.extend(uniform(hits, Kind::Song, 58.0));
        rows.extend(uniform(terms, Kind::Suggest, 44.0));
        place(&mut rows);
        self.fill(FOUND, rows);
    }

    pub fn submit(&mut self) {
        let words = self.ui.get_words().trim().to_owned();
        if words.is_empty() {
            return;
        }
        self.typing.stop();
        self.ui.invoke_leave();
        self.recent.retain(|w| *w != words);
        self.recent.insert(0, words.clone());
        self.recent.truncate(8);
        if self.place().kind == "search" {
            if let Some(place) = self.places.last_mut() {
                (place.id, place.title, place.y) = ("all".into(), words, 0.0);
            }
            self.settings_sheet(false);
            self.ui.set_now(false);
            self.open_page(false);
        } else {
            self.open("search", "all", &words);
        }
    }

    // The player's answer.

    /// `heard`: how much of what was sent here the player knew of.
    fn state(&mut self, s: &Value, heard: u64) {
        // An answer from before the last press would undo what that shows already.
        let fresh = heard >= self.sent;
        let track = &s["track"];
        let id = track["id"].as_str().unwrap_or_default().to_owned();
        let changed = self.current.id != id.as_str();
        if changed {
            self.clock.lines.clear();
            self.ui.set_lines(ModelRc::default());
        }
        let loading = s["loading"] == true;
        let duration = s["duration"].as_f64().filter(|d| *d > 0.0).or_else(|| track["duration"].as_f64()).unwrap_or(0.0);
        if fresh || changed {
            self.playing = s["playing"] == true;
            let running = self.playing && !loading;
            let position = s["position"].as_f64().unwrap_or(0.0);
            // The answer took its time to come: a small difference is only that.
            let near = !changed && running == self.clock.running && (position - self.clock.now()).abs() < 0.3;
            let position = if near { self.clock.now() } else { position };
            self.clock = Clock { position, duration, running, asked: Instant::now(), lines: std::mem::take(&mut self.clock.lines) };
        }
        if self.live.jam != s["jam"] {
            self.live.jam = s["jam"].clone();
            if self.place().kind == "together" {
                self.page = settings::together(&self.live.jam, &self.live.address, &self.live.name);
                self.layout();
            }
        }
        self.lyrics_rev = s["lyrics_rev"].as_u64().unwrap_or(0);
        if self.chips != s["chips"] {
            self.chips = s["chips"].clone();
            self.ui.set_has_mixes(self.chips.as_array().is_some_and(|c| !c.is_empty()));
        }

        if let Some(rating) = s["rating"].as_str().filter(|_| fresh) {
            self.ratings.insert(id.clone(), rating.to_owned());
        }
        let signed_in = Some(s["signed_in"] == true);
        if self.signed_in != signed_in {
            let first = self.signed_in.is_none();
            self.signed_in = signed_in;
            self.ui.set_signed_in(s["signed_in"] == true);
            self.sidebar();
            if first {
                self.settings();
            } else {
                self.photo();
            }
            // Home, Explore and the library differ by account.
            if !first || self.place().kind == "library" {
                self.forget_account();
                self.open_page(false);
            }
        }

        if changed {
            let mut song = pages::song(track, "song");
            if !song.album.is_empty() {
                song.by = format!("{} • {}", song.artists, song.album).into();
            }
            self.current = song.clone();
            self.looked = 0;
            self.ui.set_song(song);
            self.new_song();
            self.ui.global::<G>().set_current(id.as_str().into());
            if id.is_empty() {
                self.ui.set_now(false);
            }
            self.repaint();
            self.rated();
            self.live.playing = self.current.title.to_string();
            self.redraw();
            let pane = self.ui.get_pane();
            if let Some(&(_, title)) = PANES.iter().find(|(k, _)| *k == pane.as_str()).filter(|_| !id.is_empty()) {
                self.open_pane(&pane, &id, title);
            }
        }
        self.ui.set_rating(self.ratings.get(&id).cloned().unwrap_or_default().into());
        self.ui.set_playing(self.playing);
        self.ui.set_loading(loading);
        self.ui.set_repeat(pages::text(&s["repeat"]));
        self.ui.set_lossless(s["quality"]["lossless"] == true);
        self.ui.set_quality_pick(s["jam"]["code"].is_null() && (!id.starts_with("local-") || self.swapped.as_ref().is_some_and(|(_, file)| *file == id)));
        self.ui.set_quality(if loading { SharedString::new() } else { pages::text(&s["quality"]["text"]) });
        let social = &s["social"];
        self.ui.set_hide_dislike(social["hide_dislike"] == true);
        self.ui.global::<G>().set_no_dislike(social["hide_dislike"] == true);
        self.ui.set_lyric_size(social["lyrics_scale"].as_f64().unwrap_or(1.0) as f32);
        self.ui.set_step(s["volume_step"].as_f64().unwrap_or(5.0) as f32 / 100.0);
        if let Some(n) = social["notice"][0].as_u64() {
            // Not one from before this screen started.
            if self.notice.replace(n).is_some_and(|old| old != n) {
                self.say(social["notice"][1].as_str().unwrap_or_default());
            }
        }
        let lossless = s["quality"]["lossless"] == true;
        if self.live.hidden != s["hidden_artists"] {
            let first = self.live.hidden.is_null();
            self.live.hidden = s["hidden_artists"].clone();
            // The lists the player gave before still have them, or miss them.
            if !first {
                self.kept.clear();
                self.open_page(true);
                self.rated();
            }
            self.redraw();
        }
        if self.live.hidden_songs != s["hidden_songs"] {
            let first = self.live.hidden_songs.is_null();
            self.live.hidden_songs = s["hidden_songs"].clone();
            if !first {
                self.rated();
            }
            self.redraw();
        }
        if self.live.own_sound != s["song_sound"] {
            let before = std::mem::replace(&mut self.live.own_sound, s["song_sound"].clone());
            // Another song's own sound is on, or the usual one again: the settings are other ones.
            if !before.is_null() && before["rev"] != self.live.own_sound["rev"] {
                self.load_pref("settings", false);
                if self.sheet && self.category == "playback" {
                    self.load_pref("song_sounds", false);
                }
            }
            self.redraw();
        }
        if self.live.sleep != s["sleep"] || self.live.lossless != lossless {
            (self.live.sleep, self.live.lossless) = (s["sleep"].clone(), lossless);
            self.redraw();
        }
        // The HDMI cable came or went: the list of places for the sound has changed.
        if self.hdmi != s["hdmi"] {
            let first = self.hdmi.is_null();
            self.hdmi = s["hdmi"].clone();
            if !first {
                *self.changed.entry("outputs").or_default() += 1;
                self.asking.remove("outputs");
                self.load_pref("outputs", false);
            }
        }
        if std::mem::take(&mut self.stuck) {
            self.open_page(true);
        }
        if fresh {
            self.ui.set_volume(s["volume"].as_f64().unwrap_or(1.0) as f32);
        }

        let queue = s["queue"].as_array().map_or(&[][..], Vec::as_slice);
        let at = s["index"].as_i64().unwrap_or(0) as i32;
        self.ui.global::<G>().set_at(at);
        let said: String = queue.iter().map(|t| format!("{}{};", t["by"].as_str().unwrap_or_default(), t["skipped"] == true)).collect();
        if said != self.queue_said || queue.len() != self.queue.len() || queue.iter().zip(&self.queue).any(|(t, id)| t["id"] != id.as_str()) {
            self.queue_said = said;
            self.skipped = queue.iter().filter(|t| t["skipped"] == true).filter_map(|t| t["id"].as_str().map(str::to_owned)).collect();
            self.queue = queue.iter().map(|t| t["id"].as_str().unwrap_or_default().to_owned()).collect();
            let rows = uniform(queue.iter().map(pages::queued), Kind::Song, 62.0);
            // Their places are other songs' now.
            if let Some(picks) = &mut self.queue_picks {
                picks.clear();
            }
            self.drop_carry();
            self.fill(QUEUE, rows);
            self.ui.set_queue_length(queue.len() as i32);
            self.queue_marks();
        }
        // Not when only its place changed: a song taken out above it would make the list jump.
        if changed {
            self.show_current();
        }

        // Once, or each answer would keep it up for good.
        let error = s["error"].as_str().unwrap_or_default();
        if error != self.error {
            self.error = error.to_owned();
            if !error.is_empty() {
                self.say(error);
            }
        }
        // Up for as long as it goes on, so not by say(), which lets a message fade.
        if let Some(progress) = s["downloading"].as_str() {
            self.downloading = true;
            self.fading.stop();
            self.ui.set_message(progress.into());
        } else if std::mem::take(&mut self.downloading) {
            self.say("Downloads finished");
        }
        self.panels();
        self.run_clock();
    }

    /// Only the time has changed.
    fn moved(&mut self, position: f64, heard: u64) {
        if heard >= self.sent && (position - self.clock.now()).abs() >= 0.3 {
            (self.clock.position, self.clock.asked) = (position, Instant::now());
            self.run_clock();
        }
    }

    /// The playing song at the top of the queue, what has played above it.
    fn show_current(&mut self) {
        let u = self.u();
        let l = &mut self.lists[QUEUE];
        l.y = (self.ui.global::<G>().get_at() as f32 * 62.0).min(l.total() + 14.0 - l.h).max(0.0);
        let y = l.y;
        self.near(QUEUE);
        self.ui.set_queue_y(-y * u);
    }

    /// Now playing was opened, or its lyrics.
    pub fn panels(&mut self) {
        self.ui.global::<G>().set_lit(self.lit[usize::from(self.ui.get_now())]);
        // Out of sight, nothing of the queue stays picked.
        if self.queue_picks.is_some() && !self.ui.get_now() && !self.ui.get_drawer() {
            self.queue_select();
        }
        let wanted = (self.current.id.to_string(), self.lyrics_rev);
        if !(self.ui.get_now() && self.ui.get_lyrics()) || wanted.0.is_empty() || wanted == self.lyrics {
            return self.run_clock();
        }
        if self.ui.get_lines().row_count() == 0 {
            self.ui.set_no_lyrics("Loading lyrics…".into());
        }
        // Another song's choices are not this one's.
        if self.lyrics.0 != wanted.0 {
            self.lyric_tools(Value::Null);
        }
        self.lyrics = wanted.clone();
        self.away(
            |api| api.ask("lyrics", None),
            move |a, answer| {
                if a.lyrics != wanted {
                    return;
                }
                let body = match answer {
                    Ok(body) => body,
                    Err(why) => {
                        a.ui.set_no_lyrics(why.text().into());
                        // Asked again a little later, not with every answer of the player.
                        Timer::single_shot(Duration::from_secs(10), move || with(|a| if a.lyrics == wanted && a.ui.get_lines().row_count() == 0 {
                            a.lyrics = Default::default();
                            a.panels();
                        }));
                        return;
                    }
                };
                a.ui.set_no_lyrics(body["note"].as_str().unwrap_or("No lyrics for this song.").into());
                if body["id"].as_str().is_some_and(|id| id != wanted.0) {
                    // The player has moved on: asked again with its next answer.
                    a.lyrics = Default::default();
                    return;
                }
                let lines = body["lines"].as_array().map_or(&[][..], Vec::as_slice);
                // A line without words is a break in the singing.
                let words: Vec<SharedString> = lines.iter().map(|l| l["text"].as_str().filter(|t| !t.trim().is_empty()).unwrap_or("♪").into()).collect();
                let offset = body["offset"].as_f64().unwrap_or(0.0);
                let mut last = 0.0;
                a.clock.lines = if body["synced"] == true { lines.iter().map(|l| { last = l["time"].as_f64().unwrap_or(last); last + offset }).collect() } else { Vec::new() };
                let subs: Vec<SharedString> = lines.iter().map(|l| [l["roman"].as_str(), l["trans"].as_str()].into_iter().flatten().collect::<Vec<_>>().join("\n").into()).collect();
                a.ui.set_line_subs(ModelRc::from(Rc::new(VecModel::from(subs))));
                a.word_times = lines.iter().zip(&words).map(|(l, text)| if body["synced"] == true { word_marks(text, &l["words"], offset) } else { Vec::new() }).collect();
                a.ui.set_lines(ModelRc::from(Rc::new(VecModel::from(words))));
                a.lyric_tools(body.clone());
                a.run_clock();
            },
        );
    }

    /// The controls under the lyrics show what the player has.
    fn lyric_tools(&mut self, body: Value) {
        let name = |list: &str, key: &str| body[list].as_array().into_iter().flatten().find(|s| s["key"] == body[key]).and_then(|s| s["name"].as_str()).unwrap_or_default().to_owned();
        self.ui.set_lyric_source(name("sources", "source").into());
        let offset = body["offset"].as_f64().unwrap_or(0.0);
        self.ui.set_lyric_offset(format!("{}{offset:.1} s", if offset > 0.0 { "+" } else { "" }).into());
        self.ui.set_lyric_roman(body["roman"] == true);
        self.ui.set_lyric_trans(body["trans"] == true);
        let target = body["target"].as_str().unwrap_or("en");
        let language = body["languages"].as_array().into_iter().flatten().find(|l| l[0] == target).and_then(|l| l[1].as_str()).unwrap_or_default();
        self.ui.set_lyric_language(language.into());
        self.about_lyrics = body;
    }

    pub fn lyric(&mut self, what: &str) {
        let about = self.about_lyrics.clone();
        let change = match what {
            "earlier" => json!({ "shift": -0.5 }),
            "later" => json!({ "shift": 0.5 }),
            "reset" => json!({ "reset": true }),
            "roman" => json!({ "roman": about["roman"] != true }),
            "trans" => json!({ "trans": about["trans"] != true }),
            _ => {
                let lines: Vec<_> = if what == "source" {
                    about["sources"].as_array().into_iter().flatten().map(|s| (s["key"] == about["source"], "", s["name"].as_str().unwrap_or_default().to_owned(), Act::Lyrics(json!({ "source": s["key"] })))).collect()
                } else {
                    about["languages"].as_array().into_iter().flatten().map(|l| (l[0] == about["target"], "", l[1].as_str().unwrap_or_default().to_owned(), Act::Lyrics(json!({ "target": l[0] })))).collect()
                };
                let g = self.ui.global::<G>();
                let (x, y) = (g.get_press_x(), g.get_press_y());
                return self.open_menu(if what == "source" { "Lyrics source" } else { "Translation language" }, "", lines, x, y);
            }
        };
        self.post("lyrics", change);
    }

    /// Awake only while there is something to move: the time, or the line being sung. Each step
    /// sets the next, so that a line lights up when it is sung and not at the next round moment.
    fn run_clock(&mut self) {
        self.show_time();
        if !self.clock.running {
            return self.tick.stop();
        }
        let now = self.clock.now();
        let mut wait = 1.0 - now.fract();
        if self.gpu() && !self.ui.get_saver() {
            let (now, id) = (self.ui.get_now(), self.current.id.as_str());
            let queue = if now { !self.ui.get_lyrics() } else { self.ui.get_drawer() };
            let bars = queue && self.lists[QUEUE].shows(id) || !now && self.lists[PAGE].shows(id);
            wait = wait.min(if bars { BEAT } else { DRIFT }.as_secs_f64());
        }
        if self.ui.get_now() && self.ui.get_lyrics() {
            // The lines begin to glide a little before the next one is sung.
            let soon = |ahead: f64| self.clock.lines.get(self.clock.lines.partition_point(|&s| s <= now + ahead)).map(|s| s - now - ahead);
            wait = [soon(0.0), soon(GLIDE)].into_iter().flatten().fold(wait, f64::min);
            let line = line_at(&self.clock.lines, now);
            if let Some(marks) = usize::try_from(line).ok().and_then(|i| self.word_times.get(i)) {
                wait = marks.iter().filter(|m| m.0 > now).map(|m| m.0 - now).fold(wait, f64::min);
                // While a word is being lit, and the lines can be seen.
                if self.gpu() && !self.ui.get_art_only() && self.ui.get_pane().is_empty() && !self.ui.get_saver() && sweep(marks, now).2 < 1.0 {
                    wait = wait.min(WORD);
                }
            }
        }
        self.tick.start(TimerMode::SingleShot, Duration::from_secs_f64(wait.max(0.02)), || with(Self::beat));
    }

    fn beat(&mut self) {
        if self.gpu() && self.clock.running && !self.ui.get_saver() {
            // Not all that has passed: it stood still while paused.
            self.music += std::mem::replace(&mut self.beaten, Instant::now()).elapsed().min(DRIFT).as_secs_f64();
            self.ui.set_drift(drift_at(self.music));
            let g = self.ui.global::<G>();
            g.set_beat(g.get_beat() + 1);
        }
        self.run_clock();
    }

    /// Only what changed is drawn again: the time once a second, a lyric line when it starts.
    fn show_time(&mut self) {
        let (now, length) = (self.clock.now(), self.clock.duration);
        self.ui.set_line(line_at(&self.clock.lines, now));
        // Word by word: the part of the line that has been sung is drawn bright over the rest.
        let line = line_at(&self.clock.lines, now);
        let marks = usize::try_from(line).ok().and_then(|i| self.word_times.get(i)).filter(|m| !m.is_empty());
        let (from, to, lit) = marks.map_or((0, 0, 0.0), |m| sweep(m, now));
        let text = self.ui.get_lines().row_data(line.max(0) as usize).unwrap_or_default();
        self.ui.set_by_word(marks.is_some());
        self.ui.set_sung(text.get(..from).unwrap_or_default().into());
        self.ui.set_singing(text.get(..to).unwrap_or_default().into());
        self.ui.set_word_lit(lit);
        self.ui.set_line_next(line_at(&self.clock.lines, now + if self.gpu() { GLIDE } else { 0.0 }));
        self.ui.set_elapsed(time(now).into());
        self.ui.set_left(time((length.round() - now.floor()).max(0.0)).into());
        self.ui.set_length(time(length).into());
        // By whole pixels: less than that can't be seen.
        let to = if length > 0.0 { (now / length) as f32 } else { 0.0 };
        let wide = self.ui.window().size().width.max(1) as f32;
        if (to - self.ui.get_progress()).abs() * wide >= 1.0 || !self.clock.running {
            self.ui.set_progress(to);
        }
    }

    /// The covers of the playing song and the background, for the song and the size there are now.
    fn repaint(&mut self) {
        let size = self.ui.window().size();
        let art = (self.ui.get_art_w() * self.ui.window().scale_factor()).round() as u32;
        let wanted = (self.current.id.to_string(), size.width, size.height, art);
        if self.look == wanted || size.width == 0 || self.fit_was.is_some() {
            return;
        }
        let same = self.look.0 == wanted.0 && self.looked == 0 && self.knows_cover;
        self.look = wanted.clone();
        let small = (60.0 * self.unit()).round() as u32;
        let round = (12.0 * self.unit()).round() as u32;
        let screen = (!self.gpu()).then_some((size.width, size.height));
        type Drawn = (Look, Option<Pixels>, Option<Pixels>);
        self.away(
            {
                let id = wanted.0.clone();
                move |api| -> Drawn {
                    let bytes = if id.is_empty() { None } else { api.bytes(&covers::path(&id, art), None).or_else(|_| api.bytes(&covers::path(&id, small), None)).ok() };
                    let cut = |side: u32, radius: u32| covers::cut(bytes.as_ref()?, &Key { id: String::new(), width: side, height: side, radius, shade: false });
                    (covers::look(bytes.as_deref(), screen), cut(small, small / 10), cut(art, round))
                }
            },
            move |a, (look, small, large)| {
                if a.look != wanted {
                    return;
                }
                a.knows_cover = large.is_some();
                if !a.knows_cover && !wanted.0.is_empty() && a.looked < 4 {
                    // The network may only have been away for a moment.
                    a.looked += 1;
                    let id = wanted.0.clone();
                    Timer::single_shot(Duration::from_secs(5 * 3u64.pow(a.looked - 1)), move || with(|a| if a.look.0 == id && !a.knows_cover {
                        a.look = Default::default();
                        a.repaint();
                    }));
                }
                let image = |p: Option<Pixels>| p.map(Image::from_rgba8_premultiplied).unwrap_or_default();
                let color = |c: [u8; 3]| Color::from_rgb_u8(c[0], c[1], c[2]);
                let ui = &a.ui;
                if !same {
                    ui.set_cover_before(ui.get_cover());
                    ui.set_backdrop_before(ui.get_backdrop());
                    ui.set_dim_page_before(ui.get_dim_page());
                    ui.set_dim_now_before(ui.get_dim_now());
                }
                ui.set_cover(image(large));
                a.current.cover = image(small);
                ui.set_song(a.current.clone());
                ui.set_backdrop(look.backdrop.map(Image::from_rgb8).unwrap_or_default());
                ui.set_dim_page(look.dims[0]);
                ui.set_dim_now(look.dims[1]);
                let g = ui.global::<G>();
                g.set_accent(color(look.accent));
                g.set_on_accent(color(look.on_accent));
                g.set_knob(color(look.knob));
                a.lit = look.lit.map(color);
                g.set_lit(a.lit[usize::from(ui.get_now())]);
                if !same && a.gpu() {
                    a.ui.invoke_song_in();
                    // The one before is let go once it has faded.
                    a.fade.start(TimerMode::SingleShot, Duration::from_millis(1600), || with(|a| {
                        a.ui.set_cover_before(Image::default());
                        a.ui.set_backdrop_before(Image::default());
                    }));
                }
            },
        );
    }

    // Keys and a remote.

    /// Something to press says where it is, or a list where its frame is. All of them come at once;
    /// the step is made when the last has told.
    pub fn here(&mut self, spot: Spot) {
        if self.spots.is_empty() {
            Timer::single_shot(Duration::ZERO, || with(Self::stepped));
        }
        self.spots.push(spot);
    }

    /// A key that goes `way`, or presses.
    pub fn walk(&mut self, way: &str) {
        let list = match self.ui.get_layer() {
            1 if !self.ui.get_pane().is_empty() => PAGE,
            1 if self.ui.get_lyrics() => LYRICS,
            1 => QUEUE,
            2 => MENU,
            3 => FOUND,
            5 => SET,
            _ => PAGE,
        };
        let page = 0.9 * self.lists.get(list).map_or(400.0, |l| l.h);
        let far = match way {
            "page-up" => -page,
            "page-down" => page,
            "top" => -1e6,
            "end" => 1e6,
            _ => 0.0,
        };
        if far != 0.0 {
            return self.push(list as i32, far * self.u());
        }
        if self.held && let Some(r) = self.ring.clone() {
            return match way {
                "press" => self.hold(false),
                // The lyrics, taken as a slider is: a few lines on or back.
                _ if r.list == LYRICS as i32 => {
                    self.push(r.list, if ["left", "up"].contains(&way) { -0.4 } else { 0.4 } * r.h);
                    self.show_ring();
                }
                _ => self.slide_ring(&r, if ["right", "up"].contains(&way) { 0.05 } else { -0.05 }),
            };
        }
        self.way = way.into();
        self.look_around();
    }

    fn look_around(&mut self) {
        self.spots.clear();
        self.walked = Instant::now();
        let g = self.ui.global::<G>();
        g.set_probe(g.get_probe() + 1);
    }

    fn stepped(&mut self) {
        let layer = self.ui.get_layer();
        let spots = std::mem::take(&mut self.spots);
        let way = std::mem::take(&mut self.way);
        let from = self.ring.clone().filter(|r| r.layer == layer || r.layer == 9 && layer < 2 || r.layer == 6 && layer == 3);
        if way == "press" && let Some(r) = &from {
            return self.press(r.clone());
        }
        let u = self.u();
        // Back from a menu: where it was before.
        let from = from.or_else(|| self.rings.remove(&layer).filter(|_| way == "stay"));
        let to = match &from {
            Some(from) => walk::next(&spots, from, &way, layer),
            None => walk::first(&spots, layer),
        };
        let Some(to) = to else {
            // Nothing more to press in Settings, but maybe to read.
            if layer == 5 && way == "down" {
                self.push(SET as i32, 62.0 * u);
            }
            return;
        };
        self.ring = Some(to.clone());
        // Out of its list's frame: the list follows. Asked once: at its end a list stays where it is.
        let frame = spots.iter().find(|s| s.layer == -1 && s.list == to.list).cloned();
        if let Some(by) = frame.map(|f| walk::beyond(&to, &f, 12.0 * u)).filter(|by| by.abs() >= 1.0 && way != "stay") {
            self.push(to.list, by);
            self.way = "stay".into();
            if let Some(r) = &mut self.ring {
                r.y -= by;
            }
            Timer::single_shot(Duration::from_millis(30), || with(|a| {
                a.way = "stay".into();
                a.look_around();
            }));
        }
        self.show_ring();
    }

    fn push(&mut self, list: i32, by: f32) {
        self.walked = Instant::now();
        let g = self.ui.global::<G>();
        // The menu's own list isn't one of the pages'.
        g.set_push_list(list);
        g.set_push(by);
        g.set_pushes(g.get_pushes() + 1);
    }

    fn show_ring(&mut self) {
        let Some(r) = &self.ring else { return };
        self.ui.set_ring_x(r.x);
        self.ui.set_ring_y(r.y);
        self.ui.set_ring_w(r.w);
        self.ui.set_ring_h(r.h);
        self.ui.set_ring(true);
        self.ui.global::<G>().set_keyed(true);
        self.ringing.start(TimerMode::SingleShot, RING, || with(Self::hide_ring));
    }

    /// Something was pressed, but not by a key: the ring has no more to say.
    pub fn by_hand(&mut self) {
        saver::touched();
        if self.walked.elapsed() > Duration::from_millis(500) {
            self.hide_ring();
        }
    }

    fn hide_ring(&mut self) {
        self.hold(false);
        if self.ring.take().is_some() {
            self.ui.set_ring(false);
            self.ui.global::<G>().set_keyed(false);
        }
        self.rings.clear();
        self.ringing.stop();
    }

    /// A slider is taken by Enter, moved by the arrows, and let go by Enter.
    fn hold(&mut self, on: bool) {
        self.held = on;
        self.ui.set_ring_held(on);
        self.show_ring();
    }

    fn slide_ring(&mut self, r: &Spot, by: f32) {
        let to = (r.value + by).clamp(0.0, 1.0);
        if let Some(r) = &mut self.ring {
            r.value = to;
        }
        self.show_ring();
        let (x, y) = r.at(to);
        self.click(x, y);
    }

    fn press(&mut self, r: Spot) {
        if r.value >= 0.0 {
            return self.hold(true);
        }
        self.rings.insert(self.ui.get_layer(), r.clone());
        self.click(r.x + r.w / 2.0, r.y + r.h / 2.0);
        // What it opened has its own things to press; what it changed may have moved.
        Timer::single_shot(Duration::from_millis(420), || with(|a| if a.ring.is_some() {
            a.way = "stay".into();
            a.look_around();
        }));
    }

    /// As if a finger had pressed there. Not from within: what it presses comes back here.
    fn click(&mut self, x: f32, y: f32) {
        self.walked = Instant::now();
        let ui = self.ui.as_weak();
        Timer::single_shot(Duration::ZERO, move || {
            let Some(ui) = ui.upgrade() else { return };
            let position = LogicalPosition::new(x, y);
            for event in [
                WindowEvent::PointerMoved { position },
                WindowEvent::PointerPressed { position, button: PointerEventButton::Left },
                WindowEvent::PointerReleased { position, button: PointerEventButton::Left },
                WindowEvent::PointerExited,
            ] {
                ui.window().dispatch_event(event);
            }
        });
    }
}

/// Takes the song `id` out of the queue at `index`, if it still is there: the list may have changed.
fn remove(index: usize, id: &str) -> Act {
    Act::Post(Post { path: "queue/remove".into(), body: json!({ "items": [{ "index": index, "id": id }] }), ..Default::default() })
}

/// The first song of an album, a playlist or an artist's page.
fn first_song(data: &Value) -> Option<&str> {
    let sections = data["sections"].as_array().into_iter().flatten().filter_map(|s| s["items"].as_array()).flatten().filter(|i| i["kind"] == "song");
    data["tracks"].as_array().into_iter().flatten().chain(sections).find_map(|s| s["id"].as_str())
}

/// Where the state of what `path` changes is asked.
fn path_of(path: &'static str) -> &'static str {
    match path {
        "channel" | "lastfm" | "listenbrainz" | "discord" => "account",
        "spotify/signout" => "spotify",
        "playback/sleep" | "hide_artist" | "hide_song" | "song_sound" => "playback",
        "song_sound/forget" => "song_sounds",
        path => path,
    }
}

/// Rows of one cell, all `h` high.
fn uniform(cells: impl Iterator<Item = Cell>, kind: Kind, h: f32) -> Vec<Row> {
    let mut rows: Vec<Row> = cells.map(|c| Row { kind, h, cells: ModelRc::from(Rc::new(VecModel::from(vec![c]))), ..Default::default() }).collect();
    place(&mut rows);
    rows
}

/// One under the other.
fn place(rows: &mut [Row]) {
    let mut y = 0.0;
    for (n, row) in rows.iter_mut().enumerate() {
        (row.n, row.y) = (n as i32, y);
        y += row.h;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_line_being_sung() {
        let words = serde_json::json!([[1.0, 2.0, "la "], [2.0, 3.0, "la"], [3.0, 4.0, "gone"]]);
        let marks = word_marks("la la", &words, 0.5);
        assert_eq!(marks, [(1.5, 2, 2.5), (2.5, 5, 3.5)]);
        assert_eq!([1.0, 2.0, 3.0, 9.0].map(|t| sweep(&marks, t)), [(0, 0, 1.0), (0, 2, 0.5), (2, 5, 0.5), (2, 5, 1.0)]);
        assert_eq!(line_at(&[], 5.0), -1);
        let starts = [2.0, 4.0, 4.0, 9.0];
        assert_eq!([0.0, 2.0, 4.5, 99.0].map(|t| line_at(&starts, t)), [0, 0, 2, 3]);
    }

    #[test]
    fn a_song_leaves_the_queue_by_its_name_too() {
        let Act::Post(post) = remove(4, "abc") else { panic!() };
        assert_eq!((post.path.as_str(), post.body), ("queue/remove", json!({ "items": [{ "index": 4, "id": "abc" }] })));
    }

    #[test]
    fn a_card_plays_its_first_song() {
        assert_eq!(first_song(&json!({ "tracks": [{ "id": "a" }, { "id": "b" }] })), Some("a"));
        assert_eq!(first_song(&json!({ "sections": [{ "items": [{ "kind": "album", "id": "x" }] }, { "items": [{ "kind": "song", "id": "s" }] }] })), Some("s"));
        assert_eq!(first_song(&json!({ "tracks": [] })), None);
    }

    #[test]
    fn mute_gives_back_a_sound_that_is_not_the_loudest() {
        assert_eq!([muted(0.4, 1.0), muted(0.0, 0.4), muted(0.0, 0.0)], [0.0, 0.4, 0.6]);
    }

    #[test]
    fn a_state_is_only_new_when_more_than_the_time_changed() {
        let (rest, at) = apart(br#"{"playing":true,"position":12.5,"queue":["\"position\":9"]}"#);
        assert_eq!((String::from_utf8(rest).unwrap().as_str(), at), (r#"{"playing":true,"position":,"queue":["\"position\":9"]}"#, Some(12.5)));
        assert_eq!(apart(b"{}"), (b"{}".to_vec(), None));
        assert_eq!(apart(br#"{"position":3}"#).1, Some(3.0));
    }

    #[test]
    fn the_backdrop_drifts_there_and_back() {
        assert_eq!([0.0, 48.0, 96.0].map(|t| (drift_at(t) * 100.0).round()), [0.0, 100.0, 0.0]);
        assert!((drift_at(24.0) - 0.5).abs() < 0.01 && drift_at(47.8) - drift_at(48.0) < 0.001);
    }

    #[test]
    fn rows_that_stay_as_they_are_keep_what_the_screen_has() {
        let list = |ids: &[&str]| uniform(ids.iter().map(|id| cell("track", id, id)), Kind::Song, 62.0);
        let old = list(&["a", "b", "c"]);
        old[0].cells.set_row_data(0, Cell { liked: true, ..old[0].cells.row_data(0).unwrap() });
        let near = VecModel::from(old.clone());
        let mut new = list(&["a", "x", "c", "d"]);
        keep(&old, &mut new);
        assert!(new[0] == old[0] && new[1] != old[1] && new[2] == old[2]);
        sync(&near, new.clone());
        assert!(near.iter().eq(new.iter().cloned()));
        sync(&near, new[..1].to_vec());
        assert_eq!(near.row_count(), 1);
    }

    #[test]
    fn only_rows_near_the_screen_exist() {
        let rows = uniform((0..1000).map(|i| cell("track", &i.to_string(), "")), Kind::Song, 62.0);
        let mut list = List { rows, h: 620.0, ..Default::default() };
        assert_eq!(list.wanted(), 0..15);
        list.range = 0..15;
        // Row 12 is there, but below the screen.
        assert!(list.shows("9") && !list.shows("12"));
        list.y = 6200.0;
        assert_eq!(list.wanted(), 94..115);
        list.y = 1e6;
        assert!(list.wanted().is_empty() && List::default().wanted().is_empty());
        assert_eq!(list.total(), 62_000.0);
    }
}
