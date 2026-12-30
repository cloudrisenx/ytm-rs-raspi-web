//! A page as blocks (what the player's answer has) and as rows (what fits the screen's width).
//! Lengths are in the web page's pixels: `ui` multiplies them by the screen's size.

use std::collections::HashSet;
use std::rc::Rc;

use serde_json::Value;
use slint::{ModelRc, SharedString, VecModel};

use crate::settings;
use crate::lists::{self, Tools};
use crate::settings::Item;
use crate::{Cell, Kind, Row};

pub enum Block {
    Title(String),
    Chips(Vec<Cell>),
    /// A shelf of cards, or of songs four to a column, from its card `at` on. `dial`: in two rows
    /// where there are enough.
    Shelf { title: String, over: String, pills: Vec<Cell>, cells: Vec<Cell>, songs: bool, dial: bool, at: usize },
    Moods(String, Vec<Cell>),
    /// All cards, in lines.
    Wrap(Vec<Cell>),
    Songs(Vec<Cell>),
    /// Search's best answer, then a few songs.
    Top(Vec<Cell>),
    /// The heading of what a search found, its buttons, and whether it leads back to all of it.
    Found(String, Vec<Cell>, bool),
    /// The cover and its buttons.
    Album { kind: String, title: String, about: String, cells: Vec<Cell>, owned: bool },
    Artist { title: String, about: String, cells: Vec<Cell> },
    Local { title: String, about: String, cells: Vec<Cell> },
    Note(String),
    /// A heading of Settings, and a card of its rows.
    Label(String),
    Set(Vec<Item>),
    /// Rows still loading, by the shape of what comes in their place.
    Wait(&'static [&'static str]),
}

/// What a page has more of than it was first given.
#[derive(Clone, Default, PartialEq, Debug)]
pub enum More {
    #[default]
    None,
    Home(String),
    /// Listen again's next page.
    Again(String),
    /// Older listens.
    History(String),
    /// A long playlist still coming in: its load.
    Playlist(u64),
}

#[derive(Default)]
pub struct Page {
    pub blocks: Vec<Block>,
    pub more: More,
    /// What its list is sorted and searched with, where it has one.
    pub tools: Option<Tools>,
    pub sort: String,
    pub find: String,
    /// While songs are being picked: their places in the list.
    pub picked: Option<HashSet<usize>>,
    /// A playlist's description, which renaming it must send along.
    pub description: String,
}

/// How many cards of 180 fit beside each other, 18 apart.
pub fn cards(width: f32) -> usize {
    (((width + 18.0) / 198.0) as usize).max(1)
}

/// And of a page of cards, 20 apart.
pub fn wraps(width: f32) -> usize {
    (((width + 20.0) / 200.0) as usize).max(1)
}

/// How many cards lie under each other: Listen again has two rows where they reach the page's
/// edge (speed_dial_rows in src/ui/pages.rs).
fn deep(cards: usize, songs: bool, dial: bool, visible: usize) -> usize {
    if songs { 4 } else if dial && cards.div_ceil(2) >= visible { 2 } else { 1 }
}

/// How many songs one step of a shelf of songs shows.
pub fn grid(width: f32) -> usize {
    (((width + 16.0) / 376.0).round() as usize).max(1) * 4
}

/// How wide Inter's letters are, from the space to ~, in thousandths of their size.
const WIDTHS: [u16; 95] = [
    281, 288, 466, 633, 642, 982, 644, 300, 365, 365, 501, 662, 288, 460, 288, 360, 631, 407, 610, 618, 646,
    593, 620, 566, 619, 620, 288, 302, 662, 662, 662, 511, 966, 690, 654, 730, 722, 601, 590, 746, 743, 269,
    571, 672, 565, 903, 753, 765, 639, 765, 644, 642, 646, 744, 690, 985, 682, 679, 629, 365, 360, 365, 471,
    456, 323, 562, 612, 571, 612, 583, 370, 613, 591, 242, 242, 549, 242, 876, 591, 600, 612, 612, 376, 528,
    327, 591, 562, 818, 546, 562, 552, 426, 333, 426, 662,
];

/// How many lines `text` of `size` takes in `room`: a row's place is set before the screen measures it.
fn lines(text: &str, size: f32, room: f32) -> usize {
    let wide = |word: &str| word.chars().map(|c| f32::from(*(c as usize).checked_sub(32).and_then(|i| WIDTHS.get(i)).unwrap_or(&620))).sum::<f32>() / 1000.0 * size;
    let (mut lines, mut at) = (usize::from(!text.is_empty()), 0.0);
    for word in text.split_whitespace() {
        let w = wide(word);
        if at > 0.0 && at + wide(" ") + w > room {
            lines += 1;
            at = w;
        } else {
            at += w + if at > 0.0 { wide(" ") } else { 0.0 };
        }
    }
    lines
}

/// How high a row of Settings is: its hint may take a few lines beside its controls, which have at
/// least the room the app gives them (setting_row in src/ui/pages.rs).
fn item_height(item: &Item, width: f32) -> f32 {
    // A little more than the letters take, since only the screen measures them.
    let controls: f32 = item.controls.iter().map(|(c, _)| if c.kind == "switch" { 62.0 } else if c.kind == "button" { c.title.chars().count() as f32 * 8.0 + 46.0 } else { (c.title.chars().count() as f32 * 8.0 + 50.0).max(120.0) }).sum();
    match item.kind {
        Kind::Bands => 236.0,
        Kind::Code => 126.0,
        Kind::Person => 40.0,
        kind => {
            let beside = match kind {
                Kind::Range => 330.0,
                Kind::Who => 60.0,
                _ if item.controls.is_empty() => 0.0,
                _ => controls.max(210.0) + 20.0,
            };
            // A hair less than there is: letters are set to whole pixels there.
            let n = lines(&item.hint, 12.5, (width - 42.0 - beside).max(120.0) * 0.985) as f32;
            (n * 15.2 + if item.title.is_empty() { 26.0 } else { 47.0 }).max(58.0)
        }
    }
}

pub fn text(v: &Value) -> SharedString {
    v.as_str().unwrap_or_default().into()
}

pub fn time(seconds: f64) -> String {
    let s = seconds.max(0.0) as u64;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

/// A name without what recordings of the same song differ in: brackets, case and marks.
fn same_name(name: &str) -> String {
    let mut depth = 0;
    let bare: String = name.to_lowercase().chars().filter(|c| {
        depth += i32::from("([".contains(*c));
        let keep = depth == 0;
        depth = (depth - i32::from(")]".contains(*c))).max(0);
        keep
    }).collect();
    bare.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}

/// One of the ways to hear the playing song.
#[derive(Clone, Debug, PartialEq)]
pub struct Version {
    pub id: String,
    pub codec: Option<&'static str>,
    pub label: String,
    pub on: bool,
}

/// The versions of the song playing, as `versions` in the web page's app.js: YouTube Music's, and
/// those of My files (`local`). `back`: the song of YouTube Music that a file took over from.
pub fn versions(state: &Value, local: &Value, back: Option<&str>) -> Vec<Version> {
    let track = &state["track"];
    let Some(id) = track["id"].as_str() else { return Vec::new() };
    // In a jam everyone hears YouTube's recording.
    if !state["jam"]["code"].is_null() {
        return Vec::new();
    }
    let quality = state["quality"]["text"].as_str().unwrap_or_default();
    let text = if quality.is_empty() { String::new() } else { format!(" · {quality}") };
    let of = |id: &str, codec, label: String, on| Version { id: id.into(), codec, label, on };
    if id.starts_with("local-") {
        let mut list = vec![of(id, None, format!("My FLAC files{text}"), true)];
        list.extend(back.map(|yt| of(yt, None, "YouTube Music".into(), false)));
        return list;
    }
    if let Some(source) = state["quality"]["source"].as_str() {
        return vec![of(id, None, format!("{source}{text}"), true), of(id, Some("opus"), "YouTube Music · Opus".into(), false), of(id, Some("aac"), "YouTube Music · AAC".into(), false)];
    }
    let opus = quality.to_lowercase().contains("opus");
    let rest = |on: bool, name: &str| if !on { String::new() } else if quality.to_lowercase().starts_with(name) { quality[name.len()..].to_owned() } else { text.clone() };
    let mut list = vec![of(id, Some("opus"), format!("YouTube Music · Opus{}", rest(opus, "opus")), opus), of(id, Some("aac"), format!("YouTube Music · AAC{}", rest(!opus, "aac")), !opus)];
    let title = same_name(track["title"].as_str().unwrap_or_default());
    let artist = same_name(track["artists"].as_str().unwrap_or_default().split(',').next().unwrap_or_default());
    for file in local["tracks"].as_array().into_iter().flatten() {
        let word = |key: &str| file[key].as_str().unwrap_or_default();
        if !title.is_empty() && same_name(word("title")) == title && same_name(word("artist")).contains(&artist) {
            let long = |v: &Value| time(v.as_f64().or_else(|| v.as_str()?.parse().ok()).unwrap_or(0.0));
            let label = format!("My FLAC files · {} ({}, YouTube {})", word("quality").replace("-bit/", "-bit · "), long(&file["duration"]), long(&state["duration"]));
            list.push(of(&format!("local-{}", word("id")), None, label, false));
        }
    }
    list
}

/// 121M, 5.2K: as the web page's compact numbers.
pub fn compact(n: f64) -> String {
    let (value, unit) = if n >= 999_500_000.0 { (n / 1e9, "B") } else if n >= 999_500.0 { (n / 1e6, "M") } else if n >= 1000.0 { (n / 1e3, "K") } else { (n, "") };
    if value < 99.95 && !unit.is_empty() { format!("{value:.1}{unit}").replace(".0", "") } else { format!("{value:.0}{unit}") }
}

pub fn cell(kind: &str, id: &str, title: &str) -> Cell {
    Cell { kind: kind.into(), id: id.into(), title: title.into(), ..Default::default() }
}

fn plays(v: &Value) -> SharedString {
    v["plays"].as_f64().filter(|n| *n > 0.0).map(|n| compact(n) + " plays").unwrap_or_default().into()
}

fn join(a: &str, b: &str) -> SharedString {
    if a.is_empty() || b.is_empty() { format!("{a}{b}").into() } else { format!("{a} • {b}").into() }
}

/// A song of a list. `kind`: "track" plays the list from it, "song" starts a mix with it.
pub fn song(v: &Value, kind: &str) -> Cell {
    let artists = text(&v["artists"]);
    Cell {
        kind: kind.into(),
        id: text(&v["id"]),
        title: text(&v["title"]),
        by: artists.clone(),
        artists,
        artist_id: text(&v["artist_id"]),
        album: text(&v["album"]),
        album_id: text(&v["album_id"]),
        time: v["duration"].as_f64().filter(|d| *d > 0.0).map(time).unwrap_or_default().into(),
        plays: plays(v),
        explicit: v["explicit"] == true,
        upload: v["upload"] == true,
        saved: v["saved"].as_bool().map_or(0, |on| 1 + i32::from(on)),
        set_id: text(&v["set_id"]),
        ..Default::default()
    }
}

/// A song of the queue; in a jam it says who put it there.
pub fn queued(v: &Value) -> Cell {
    let mut cell = song(v, "queue");
    if let Some(who) = v["by"].as_str().filter(|w| !w.is_empty()) {
        cell.by = format!("{} (added by {who})", cell.artists).into();
    }
    cell
}

/// A card of a shelf: a song, an album, a playlist or an artist.
fn item(v: &Value) -> Cell {
    let kind = text(&v["kind"]);
    let subtitle = text(&v["subtitle"]);
    let mut cell = song(v, &kind);
    cell.by = join(&subtitle, &plays(v));
    if cell.artists.is_empty() {
        cell.artists = subtitle;
    }
    // A card's line has no room for these.
    (cell.album, cell.time, cell.plays) = Default::default();
    cell.round = kind == "artist";
    cell.unwanted = v["not_interested"] == true;
    cell
}

fn items(v: &Value) -> Vec<Cell> {
    v.as_array().into_iter().flatten().map(item).collect()
}

fn songs(v: &Value) -> Vec<Cell> {
    v.as_array().into_iter().flatten().map(|v| song(v, "track")).collect()
}

fn shelf(s: &Value) -> Block {
    let title = s["title"].as_str().unwrap_or_default().to_owned();
    if let Some(moods) = s["moods"].as_array() {
        let color = |c: &Value| {
            let n = c.as_str().and_then(|c| u32::from_str_radix(c.trim_start_matches('#'), 16).ok()).unwrap_or(0x82_7c_8c);
            slint::Color::from_argb_encoded(0xff00_0000 | n)
        };
        return Block::Moods(title, moods.iter().map(|m| Cell { kind: "mood".into(), id: text(&m["params"]), title: text(&m["title"]), color: color(&m["color"]), ..Default::default() }).collect());
    }
    if let Some(countries) = s["countries"].as_array() {
        let on = countries.iter().find(|c| c["on"] == true).map(|c| text(&c["name"])).unwrap_or_default();
        return Block::Chips(vec![Cell { by: title.into(), ..cell("countries", &s["countries"].to_string(), &on) }]);
    }
    let cells = items(&s["items"]);
    let rows = s["rows"].as_u64().is_some();
    let mut pills = Vec::new();
    if s["speed_dial"] == true {
        pills.push(cell("history", "", "History"));
        pills.push(cell("listenagain", s["more_params"].as_str().unwrap_or_default(), "More"));
    }
    if let Some(n) = s["shelf"].as_u64() {
        pills.push(cell("releases", &n.to_string(), "More releases"));
    }
    if rows && !cells.is_empty() && cells.iter().all(|c| c.kind == "song") {
        pills.push(cell("all", "", "Play all"));
    }
    Block::Shelf { title, over: s["strapline"].as_str().unwrap_or_default().to_owned(), pills, cells, songs: rows, dial: s["speed_dial"] == true, at: 0 }
}

pub fn shelves(sections: &Value) -> Vec<Block> {
    sections.as_array().into_iter().flatten().map(shelf).collect()
}

fn plain(title: &str, cells: Vec<Cell>) -> Block {
    Block::Shelf { title: title.into(), over: String::new(), pills: Vec::new(), cells, songs: false, dial: false, at: 0 }
}

/// How long the songs `list` play: "87 songs • 3 hr, 12 min". `counted`: another line says how many
/// there are.
pub fn length(list: &[Cell], counted: bool) -> String {
    let seconds = list.iter().map(|c| c.time.split(':').fold(0, |sum, part| sum * 60 + part.parse::<u64>().unwrap_or(0))).sum::<u64>();
    let long = match (seconds / 3600, seconds / 60 % 60, seconds % 60) {
        (0, 0, s) => format!("{s} sec"),
        (0, m, 0) => format!("{m} min"),
        (0, m, s) => format!("{m} min, {s} sec"),
        (h, 0, _) => format!("{h} hr"),
        (h, m, _) => format!("{h} hr, {m} min"),
    };
    if counted { long } else { join(&format!("{} song{}", list.len(), if list.len() == 1 { "" } else { "s" }), if seconds > 0 { &long } else { "" }).into() }
}

fn play_buttons() -> [Cell; 3] {
    let mut play = cell("play", "", "Play");
    play.on = true;
    [play, cell("shuffle", "", "Shuffle"), cell("radio", "", "Radio")]
}

/// The Library's name and its tabs. `podcasts`: the account shows them.
pub fn library(tab: &str, podcasts: bool) -> Vec<Block> {
    let tabs = [("playlists", "Playlists"), ("songs", "Songs"), ("liked", "Liked songs"), ("albums", "Albums"), ("artists", "Artists"), ("podcasts", "Podcasts"), ("history", "History"), ("uploads", "Uploads"), ("downloads", "Downloads"), ("cached", "Cached")];
    let tabs = tabs.into_iter().filter(|(name, _)| *name != "podcasts" || podcasts).map(|(name, label)| Cell { on: name == tab, ..cell("shelf", name, label) });
    vec![Block::Title("Library".into()), Block::Chips(tabs.collect())]
}

/// Those of a list in rows: Play and Shuffle.
fn plays_songs(cells: &[Cell]) -> bool {
    cells.iter().any(|c| c.kind == "shuffle")
}

/// What a search looks for, by the name of its filter.
fn found(id: &str) -> Block {
    let title = match id { "albums" => "Albums", "artists" => "Artists", "playlists" => "Playlists", _ => "Songs" };
    Block::Found(title.into(), Vec::new(), true)
}

fn all_of(id: &str) -> Cell {
    cell("found", id, "Show all")
}

/// The page of `kind` while its answer is awaited, as it will be laid out. `chips`: it has them already.
pub fn waiting(kind: &str, id: &str, title: &str, chips: bool) -> Vec<Block> {
    const SONGS: Block = Block::Wait(&["song"; 10]);
    let named = |title: &str| if title.is_empty() { Block::Wait(&["title"]) } else { Block::Title(title.into()) };
    let cards = Block::Wait(&["wrap", "wrap", "wrap"]);
    let shelves = Block::Wait(&["pills", "dial", "pills", "grid", "heading", "cards"]);
    match kind {
        "home" if chips => vec![shelves],
        "home" => vec![Block::Wait(&["chips"]), shelves],
        "explore" => vec![named("Explore"), Block::Wait(&["pills", "cards", "heading", "cards"])],
        "search" if id == "all" => vec![Block::Wait(&["top", "pills", "cards"])],
        "search" => vec![found(id), if id == "songs" { SONGS } else { cards }],
        // Under its tabs.
        "library" if ["songs", "liked", "history", "uploads", "downloads", "cached"].contains(&id) => vec![Block::Wait(&["pair"]), SONGS],
        "library" => vec![cards],
        "local" => vec![named("My files"), Block::Wait(&["line", "local", "local", "local"])],
        "playlist" | "album" => vec![Block::Wait(&["album"]), SONGS],
        "artist" => vec![Block::Wait(&["artist", "heading"]), SONGS],
        "listenagain" | "newreleases" => vec![named(title), cards],
        "related" | "comments" | "credits" => vec![SONGS],
        _ => vec![named(title), shelves],
    }
}

/// How high an artist's page starts: its picture, and its buttons 24 under it.
fn banner(width: f32) -> f32 {
    (width * 0.34).clamp(240.0, 380.0).round() + 62.0
}

/// How wide a button of `title` is, about.
fn button(c: &Cell) -> f32 {
    match c.kind.as_str() {
        "options" => 38.0,
        kind => c.title.chars().count() as f32 * 7.9 + if ["play", "resume", "shuffle", "radio", "download"].contains(&kind) { 58.0 } else { 36.0 },
    }
}

/// How many of a page's `cells` (itself, then its buttons) fit in the first line.
fn first_line(cells: &[Cell], width: f32) -> usize {
    let mut end = -10.0;
    cells.iter().skip(1).take_while(|c| { end += 10.0 + button(c); end <= width }).count() + 1
}

/// How high an album's or a playlist's page starts: beside its cover, a long name, what it is
/// about and its buttons may take more lines.
fn album_height(title: &str, about: &str, cells: &[Cell], width: f32) -> f32 {
    let room = (width - 266.0).max(120.0);
    let title = lines(title, 42.5, room).clamp(1, 2) as f32 * 48.0;
    let about = lines(about, 13.5, room.min(760.0)).min(2) as f32 * 19.0;
    let buttons = if first_line(cells, room) < cells.len() { 86.0 } else { 38.0 };
    (42.0 + 17.0 + 13.0 + title + 20.0 + if cells[0].by.is_empty() { 0.0 } else { 25.0 } + if about > 0.0 { about + 12.0 } else { 0.0 } + 16.0 + buttons + 26.0).max(276.0)
}

/// The page of `kind` from the player's answer.
pub fn page(kind: &str, id: &str, title: &str, data: &Value) -> Page {
    let mut blocks = Vec::new();
    let mut more = More::None;
    let token = |v: &Value| v.as_str().filter(|t| !t.is_empty()).map(str::to_owned);
    match kind {
        "related" => {
            blocks.extend(shelves(&data["sections"]));
            if blocks.is_empty() {
                blocks.push(Block::Note("Nothing related.".into()));
            }
        }
        "comments" => blocks = settings::comments(data),
        "credits" => {
            let credits = data["credits"].as_array().map_or(&[][..], Vec::as_slice);
            let named = credits.iter().map(|c| (c["role"].as_str().unwrap_or_default().to_owned(), c["names"].as_array().into_iter().flatten().filter_map(Value::as_str).collect::<Vec<_>>().join(", ")));
            let own = data["song"].as_array().into_iter().flatten().map(|r| (r[0].as_str().unwrap_or_default().to_owned(), r[1].as_str().unwrap_or_default().to_owned()));
            for (role, value) in own.chain(named).filter(|(_, v)| !v.is_empty()) {
                blocks.push(Block::Label(role));
                blocks.push(Block::Note(value));
            }
            if credits.is_empty() {
                blocks.push(Block::Note("YouTube Music has no credits for this one.".into()));
            }
        }
        "home" => {
            let chips: Vec<Cell> = data["chips"].as_array().into_iter().flatten().map(|c| Cell { on: c["selected"] == true, ..cell("chip", c["params"].as_str().unwrap_or_default(), c["title"].as_str().unwrap_or_default()) }).collect();
            if !chips.is_empty() {
                blocks.push(Block::Chips(chips));
            }
            blocks.extend(shelves(&data["sections"]));
            more = token(&data["more"]).map_or(More::None, More::Home);
        }
        "explore" => {
            blocks.push(Block::Title("Explore".into()));
            blocks.extend(shelves(&data["sections"]));
            // The first is a pick of the new releases.
            if let Some(Block::Shelf { pills, cells, .. }) = blocks.get_mut(1) && !cells.is_empty() {
                pills.push(cell("newreleases", "New albums and singles", "Show all"));
            }
        }
        "search" => {
            let tracks = songs(&data["tracks"]);
            let play = || Cell { on: true, ..cell("play", "", "Play") };
            if id == "all" {
                if data["top"].is_object() {
                    blocks.push(Block::Top(std::iter::once(item(&data["top"])).chain(tracks).collect()));
                } else if !tracks.is_empty() {
                    blocks.push(Block::Found("Songs".into(), vec![play(), all_of("songs")], false));
                    blocks.push(Block::Songs(tracks));
                }
                for (title, key) in [("Artists", "artists"), ("Albums", "albums"), ("Playlists", "playlists")] {
                    let cells = items(&data[key]);
                    if !cells.is_empty() {
                        blocks.push(Block::Shelf { title: title.into(), over: String::new(), pills: vec![all_of(key)], cells, songs: false, dial: false, at: 0 });
                    }
                }
            } else {
                blocks.push(found(id));
                let list = if data["tracks"].is_array() { Block::Songs(tracks) } else { Block::Wrap(items(&data["items"])) };
                match &list {
                    Block::Songs(cells) | Block::Wrap(cells) if cells.is_empty() => {}
                    Block::Songs(_) => {
                        if let Some(Block::Found(_, cells, _)) = blocks.last_mut() {
                            cells.push(play());
                        }
                        blocks.push(list);
                    }
                    _ => blocks.push(list),
                }
            }
            if blocks.is_empty() || matches!(blocks.last(), Some(Block::Found(..))) {
                blocks.push(Block::Note("Nothing found.".into()));
            }
        }
        "library" => {
            blocks = library(id, data["podcasts"] == true);
            let note = |text: &str| Block::Note(text.into());
            let about = "Songs saved on this Pi. They play from their files, so they work offline and without signing in.";
            let tracks = songs(&data["tracks"]);
            if !tracks.is_empty() {
                // The history has no order to play it in.
                let [play, shuffle, _] = play_buttons();
                blocks.push(Block::Chips(if id == "history" { vec![shuffle] } else { vec![play, shuffle] }));
                more = data["more"].as_u64().map_or(More::None, More::Playlist);
                if id == "history" {
                    more = token(&data["continuation"]).map_or(More::None, More::History);
                }
                if id == "downloads" {
                    blocks.push(note(about));
                }
                if id == "cached" {
                    blocks.push(note("Songs kept on this Pi as they played. The oldest make room for new ones."));
                }
                blocks.push(Block::Songs(tracks));
            } else {
                let playlists = data["playlists"].as_array().is_some();
                let cells = items(&data[if playlists { "playlists" } else { "items" }]);
                blocks.push(if !cells.is_empty() {
                    Block::Wrap(if playlists { cells.into_iter().map(|c| Cell { kind: "playlist".into(), ..c }).collect() } else { cells })
                } else {
                    note(data["note"].as_str().unwrap_or(match id {
                        "playlists" => "No playlists yet.",
                        "uploads" => "No uploads yet.",
                        "cached" => "Nothing kept yet. Turn on Keep played songs on disk in Settings, Advanced; songs you play then show here.",
                        "downloads" => "No downloads yet. Download a song from its \u{22ee} menu, or a whole album or playlist from its page.",
                        _ => "Nothing here yet.",
                    }))
                });
            }
        }
        "local" => {
            blocks.push(Block::Title("My files".into()));
            let tracks = data["tracks"].as_array().map_or(&[][..], Vec::as_slice);
            let roots: Vec<&str> = data["roots"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
            blocks.push(Block::Note(match (roots.is_empty(), tracks.len()) {
                (true, _) => "No music folder yet. Make a folder named hires in the Pi’s home folder and restart the player.".into(),
                (_, 0) => format!("No songs yet in {}.", roots.join(" and ")),
                (_, n) => format!("{n} song{} in {}.", if n == 1 { "" } else { "s" }, roots.join(" and ")),
            }));
            let mut albums: Vec<(&str, Vec<&Value>)> = Vec::new();
            for t in tracks {
                let album = t["album"].as_str().unwrap_or_default();
                match albums.iter_mut().find(|(name, _)| *name == album) {
                    Some((_, list)) => list.push(t),
                    None => albums.push((album, vec![t])),
                }
            }
            for (album, list) in albums {
                let by = list[0]["artist"].as_str().unwrap_or_default().split(';').next().unwrap_or_default().trim_start_matches('.');
                let about = format!("{by} · {} song{}", list.len(), if list.len() == 1 { "" } else { "s" });
                let cells = list.iter().enumerate().map(|(i, t)| {
                    let quality = t["quality"].as_str().unwrap_or_default().replace("FLAC ", "").replace("-bit/", "/").replace(" kHz", "");
                    let seconds = t["duration"].as_f64().or_else(|| t["duration"].as_str()?.parse().ok()).unwrap_or(0.0);
                    Cell { number: (i + 1).to_string().into(), plays: quality.into(), time: time(seconds).into(), ..cell("track", &format!("local-{}", t["id"].as_str().unwrap_or_default()), t["title"].as_str().unwrap_or_default()) }
                });
                blocks.push(Block::Local { title: album.into(), about, cells: cells.collect() });
            }
        }
        "playlist" | "album" => {
            let mut tracks = songs(&data["tracks"]);
            let first = tracks.first().map(|t| t.id.clone()).unwrap_or_default();
            if kind == "album" {
                for (i, t) in tracks.iter_mut().enumerate() {
                    t.number = (i + 1).to_string().into();
                    t.album = SharedString::new();
                    // The album names its own artists once, over the list.
                    if data["byline"].as_str().unwrap_or_default().split(" • ").any(|own| own == t.artists.as_str()) {
                        t.by = SharedString::new();
                    }
                }
            }
            let later = data["more"].as_u64();
            // A long list is still coming in: its length would be wrong.
            let counted = data["counted"] == true;
            let meta = if later.is_some() { String::new() } else { length(&tracks, counted) };
            // Its own cover, else its first song's.
            let head = Cell { by: meta.into(), artists: text(&data["byline"]), on: counted, ..cell("", &format!("{id}\n{first}"), "") };
            let buttons = if tracks.is_empty() { Vec::new() } else { play_buttons().into() };
            blocks.push(Block::Album {
                kind: kind.to_uppercase(),
                title: data["title"].as_str().unwrap_or(title).into(),
                about: data["description"].as_str().unwrap_or_default().replace('\n', " "),
                owned: data["owned"] == true,
                cells: std::iter::once(head).chain(buttons).collect(),
            });
            more = later.map_or(More::None, More::Playlist);
            blocks.push(if tracks.is_empty() { Block::Note("No songs here.".into()) } else { Block::Songs(tracks) });
        }
        "artist" => {
            let count = [("subscribers", " subscribers"), ("monthly", " monthly listeners")].iter().filter_map(|(key, what)| data[key].as_f64().filter(|n| *n > 0.0).map(|n| compact(n) + what)).collect::<Vec<_>>().join(" • ");
            let sections = data["sections"].as_array().map_or(&[][..], Vec::as_slice);
            let top = |s: &&Value| s["title"] == "Top songs";
            let list = sections.iter().find(top).map(|s| songs(&s["items"])).unwrap_or_default();
            let mut head = vec![cell("", &if data["banner"] == true { format!("banner-{id}") } else { String::new() }, "")];
            if !list.is_empty() {
                head.extend(play_buttons());
            }
            blocks.push(Block::Artist { title: data["title"].as_str().unwrap_or(title).into(), about: count, cells: head });
            if !list.is_empty() {
                let all = data["top_playlist"].as_str().map(|id| cell("playlist", id, "Show all"));
                blocks.push(Block::Shelf { title: "Top songs".into(), over: String::new(), pills: all.into_iter().collect(), cells: Vec::new(), songs: false, dial: false, at: 0 });
                blocks.push(Block::Songs(list));
            }
            blocks.extend(sections.iter().filter(|s| !top(s)).map(shelf));
            if let Some(about) = data["description"].as_str().filter(|t| !t.is_empty()) {
                blocks.push(plain("About", Vec::new()));
                blocks.push(Block::Note(about.replace('\n', " ")));
            }
        }
        "listenagain" => {
            blocks.push(Block::Title(title.into()));
            blocks.push(Block::Chips(vec![cell("again-shuffle", "", "Shuffle")]));
            blocks.push(Block::Wrap(items(&data["items"])));
            more = token(&data["more"]).map_or(More::None, More::Again);
        }
        // A mood, all new releases.
        _ => {
            blocks.push(Block::Title(data["title"].as_str().filter(|t| !t.is_empty()).unwrap_or(title).into()));
            let before = blocks.len();
            if kind == "newreleases" {
                blocks.extend(data["sections"].as_array().into_iter().flatten().map(|s| Block::Wrap(items(&s["items"]))));
            } else {
                blocks.extend(shelves(&data["sections"]));
            }
            let tracks = songs(&data["tracks"]);
            if !tracks.is_empty() {
                blocks.push(Block::Songs(tracks));
            }
            if blocks.len() == before {
                blocks.push(Block::Note("Nothing here yet.".into()));
            }
        }
    }
    Page { blocks, more, ..Default::default() }
}

impl Page {
    /// Everything on it for a page `width` wide.
    pub fn rows(&self, width: f32) -> Vec<Row> {
        let mut rows: Vec<Row> = Vec::new();
        // The first card of Settings has no heading over it.
        let top = if matches!(self.blocks.first(), Some(Block::Set(_) | Block::Wait(["set", ..]))) { 24.0 } else { 4.0 };
        let mut add = |kind: Kind, h: f32, block: usize, cells: &[Cell]| -> usize {
            let y = rows.last().map_or(top, |r| r.y + r.h);
            rows.push(Row { kind, n: rows.len() as i32, block: block as i32, y, h, cells: ModelRc::from(Rc::new(VecModel::from(cells.to_vec()))), ..Default::default() });
            rows.len() - 1
        };
        // Titles are filled in afterwards: `add` holds the rows.
        let mut titles: Vec<(usize, String, String, String)> = Vec::new();
        let mut arrows: Vec<(usize, bool, bool)> = Vec::new();
        let mut ends: Vec<(usize, bool, bool, bool)> = Vec::new();
        // Of a shelf, how many cards lie under each other and the column in front. Of buttons, how many
        // the first line has. Of a heading or chips, how far down they lie.
        let mut shelves: Vec<(usize, i32, i32)> = Vec::new();
        for (b, block) in self.blocks.iter().enumerate() {
            // A heading brings its own distance: 32 over it, 18 under. Less where the row over it
            // ends in some of its own.
            let headed = |next: Option<&Block>| matches!(next, Some(Block::Shelf { .. } | Block::Moods(..) | Block::Wait(["heading" | "pills", ..])));
            let own = match b.checked_sub(1).map(|i| &self.blocks[i]) {
                Some(Block::Songs(_)) => 6.0,
                Some(Block::Moods(..)) => 14.0,
                Some(Block::Wrap(_)) => 22.0,
                _ => 0.0,
            };
            match block {
                Block::Title(title) => titles.push((add(Kind::Title, if matches!(self.blocks.get(b + 1), Some(Block::Note(_))) { 57.0 } else if headed(self.blocks.get(b + 1)) { 55.0 } else if matches!(self.blocks.get(b + 1), Some(Block::Wrap(_))) { 75.5 } else { 67.0 }, b, &[]), title.clone(), String::new(), String::new())),
                Block::Note(note) => titles.push((add(Kind::Note, lines(note, 13.5, width) as f32 * 16.3 + match self.blocks.get(b + 1) { Some(Block::Label(_) | Block::Set(_)) => 13.0, Some(Block::Songs(_)) => 11.0, _ => 27.0 }, b, &[]), note.clone(), String::new(), String::new())),
                Block::Chips(cells) if self.tools.is_some() && plays_songs(cells) => {
                    // The Library's lists: Select and Sort on the buttons' line.
                    let mut all = cells.clone();
                    let tools = self.tools.as_ref().expect("asked above");
                    // The history has no order to pick from.
                    if tools.key != "library-history" {
                        all.push(self.select_chip());
                    }
                    let deep = all.len();
                    all.push(self.sort_chip(tools));
                    let h = if matches!(self.blocks.get(b + 1), Some(Block::Note(_))) { 50.0 } else { 54.0 };
                    let row = add(Kind::Tools, h, b, &all);
                    shelves.push((row, deep as i32, 1));
                    ends.push((row, false, true, false));
                    self.find_field(row, &mut titles, &mut arrows);
                }
                Block::Chips(cells) => {
                    // The country of the charts lies among the shelves.
                    let (h, at) = if cells.first().is_some_and(|c| c.kind == "countries") { (68.0 - own, 28 - own as i32) } else if b == 0 { (if headed(self.blocks.get(1)) { 39.0 } else { 57.0 }, 0) } else if plays_songs(cells) {
                        (if matches!(self.blocks.get(b + 1), Some(Block::Note(_))) { 50.0 } else { 54.0 }, 1)
                    } else {
                        // Closer where a list's own buttons follow.
                        (if matches!(self.blocks.get(b + 1), Some(Block::Wait(["pair", ..]))) || matches!(self.blocks.get(b + 1), Some(Block::Chips(c)) if plays_songs(c)) { 50.0 } else { 58.0 }, 1)
                    };
                    let row = add(Kind::Chips, h, b, cells);
                    shelves.push((row, 0, at));
                }
                Block::Shelf { title, over, pills, cells, songs, dial, at } => {
                    let visible = cards(width);
                    let deep = deep(cells.len(), *songs, *dial, visible);
                    let step = if *songs { grid(width) } else { visible * deep };
                    let end = (at + step).min(cells.len());
                    let (left, right) = (*at > 0, end < cells.len());
                    let h = if !over.is_empty() { 98.0 } else if !pills.is_empty() { 88.0 } else if cells.is_empty() { 79.0 } else { 84.0 };
                    let head = add(Kind::Heading, h - own, b, pills);
                    shelves.push((head, 0, if over.is_empty() { 32 } else { 52 } - own as i32));
                    titles.push((head, title.clone(), over.clone(), String::new()));
                    arrows.push((head, left, right));
                    if !cells.is_empty() {
                        // A shelf of songs keeps its height on its last, shorter step.
                        let h = if *songs { cells.len().min(4) as f32 * 62.0 - 6.0 } else { deep as f32 * 256.0 - 18.0 };
                        let row = add(if *songs { Kind::Grid } else { Kind::Cards }, h, b, cells);
                        arrows.push((row, left, right));
                        shelves.push((row, deep as i32, (at / deep) as i32));
                    }
                }
                Block::Moods(title, cells) => {
                    let head = add(Kind::Heading, 79.0 - own, b, &[]);
                    titles.push((head, title.clone(), String::new(), String::new()));
                    shelves.push((head, 0, 32 - own as i32));
                    for line in cells.chunks((((width + 14.0) / 204.0) as usize).max(1)) {
                        add(Kind::Moods, 62.0, b, line);
                    }
                }
                Block::Wrap(cells) => {
                    let mut cells = cells.clone();
                    if let Some(tools) = self.tools.as_ref().filter(|t| t.cards) {
                        let mut all: Vec<Cell> = (tools.key == "playlists").then(|| Cell { by: "\u{e13d}".into(), ..cell("newlist", "", "New playlist") }).into_iter().collect();
                        let deep = all.len();
                        all.push(self.sort_chip(tools));
                        let row = add(Kind::Tools, 54.0, b, &all);
                        shelves.push((row, deep as i32, 1));
                        ends.push((row, false, true, false));
                        // Recent is the order they came in.
                        if !self.sort.is_empty() {
                            cells.sort_by_cached_key(|c| lists::fold(&c.title));
                            if self.sort == "za" {
                                cells.reverse();
                            }
                        }
                    }
                    for line in cells.chunks(wraps(width)) {
                        add(Kind::Cards, 260.0, b, line);
                    }
                }
                Block::Songs(cells) => {
                    // A column one song has, the others keep free.
                    let has = |of: fn(&Cell) -> &SharedString| cells.iter().any(|c| !of(c).is_empty());
                    let (album, plays, time) = (has(|c| &c.album), has(|c| &c.plays), has(|c| &c.time));
                    let fill = |value: &SharedString, there: bool| if there && value.is_empty() { " ".into() } else { value.clone() };
                    for i in lists::shown(cells, &self.sort, &self.find) {
                        let song = &cells[i];
                        let pick = self.picked.as_ref().map_or(0, |p| 1 + i32::from(p.contains(&i)));
                        let song = &[Cell { album: fill(&song.album, album), plays: fill(&song.plays, plays), time: fill(&song.time, time), pick, at: i as i32, ..song.clone() }];
                        add(Kind::Song, 62.0, b, song);
                    }
                }
                Block::Label(title) => {
                    // As section_label in src/ui/pages.rs; how many people listen stands at its end.
                    let row = add(Kind::Label, 64.0, b, &[]);
                    let people = match self.blocks.get(b + 1) {
                        Some(Block::Set(items)) if items.first().is_some_and(|i| i.kind == Kind::Person) => format!("Listening: {}", items.len()),
                        _ => String::new(),
                    };
                    titles.push((row, title.clone(), people, String::new()));
                },
                Block::Set(items) => {
                    for (i, item) in items.iter().enumerate() {
                        let cells: Vec<Cell> = item.controls.iter().map(|c| c.0.clone()).collect();
                        let last = i + 1 == items.len();
                        // The card's own edges, the 13 between its rows, and the distance to the next.
                        let between = if item.kind == Kind::Person { 0.0 } else { 6.5 };
                        let row = add(item.kind, item_height(item, width) + if i == 0 { 6.0 } else { between } + if last { 18.0 } else { between }, b, &cells);
                        titles.push((row, item.title.clone(), item.hint.clone(), String::new()));
                        ends.push((row, i == 0, last, item.off));
                    }
                }
                Block::Top(cells) => {
                    // Beside each other where there is room for both.
                    let beside = width >= 760.0;
                    let pills = [Cell { on: true, ..cell("play", "", "Play") }, all_of("songs")];
                    let head = add(Kind::Heading, 50.0, b, if beside && cells.len() > 1 { &pills } else { &[] });
                    titles.push((head, "Top result".into(), String::new(), if beside && cells.len() > 1 { "Songs".into() } else { String::new() }));
                    shelves.push((head, 0, 8));
                    add(Kind::Top, if beside { (4.0 + 62.0 * (cells.len() as f32 - 1.0)).max(236.0) } else { 236.0 }, b, if beside { cells } else { &cells[..1] });
                    if !beside && cells.len() > 1 {
                        let head = add(Kind::Heading, 88.0, b, &pills);
                        titles.push((head, "Songs".into(), String::new(), String::new()));
                        shelves.push((head, 0, 32));
                        for song in cells[1..].chunks(1) {
                            add(Kind::Song, 62.0, b, song);
                        }
                    }
                }
                Block::Found(title, cells, back) => {
                    let row = add(Kind::Heading, 60.0, b, cells);
                    titles.push((row, title.clone(), String::new(), String::new()));
                    shelves.push((row, if *back { 1 } else { 2 }, 14));
                }
                Block::Wait(shapes) => {
                    for (i, &shape) in shapes.iter().enumerate() {
                        let (shape, h) = match shape {
                            "title" => (shape, if headed(self.blocks.get(b + 1)) { 55.0 } else { 67.0 }),
                            "line" => (shape, 44.0),
                            "pair" => (shape, 54.0),
                            "top" => (shape, 302.0),
                            "pills" => ("heading", 88.0),
                            // Right after songs, which have a little distance of their own.
                            "heading" => (shape, if i > 0 && shapes[i - 1] == "song" { 78.0 } else { 84.0 }),
                            "chips" if headed(self.blocks.get(b + 1)) => (shape, 39.0),
                            "chips" => (shape, if b == 0 { 57.0 } else { 58.0 }),
                            "cards" => (shape, 238.0),
                            "dial" if width >= 378.0 => (shape, 494.0),
                            "dial" => ("cards", 238.0),
                            "wrap" => (shape, 260.0),
                            "grid" => (shape, 242.0),
                            "album" => (shape, 276.0),
                            "artist" => (shape, banner(width)),
                            "local" => (shape, 190.0),
                            "set" => (shape, 302.0),
                            _ => (shape, 62.0),
                        };
                        titles.push((add(Kind::Wait, h, b, &[]), shape.to_owned(), String::new(), String::new()));
                    }
                }
                Block::Album { kind, title, about, cells, .. } => {
                    let mut cells = cells.clone();
                    for c in cells.iter_mut().filter(|c| c.kind == "select") {
                        *c = self.select_chip();
                    }
                    let row = add(Kind::Album, album_height(title, about, &cells, width), b, &cells);
                    titles.push((row, title.clone(), kind.clone(), about.clone()));
                    shelves.push((row, first_line(&cells, width - 266.0) as i32, 0));
                    // Sort and "Find in this list", under the buttons.
                    if let Some(tools) = &self.tools {
                        // Sorted once all of it is here.
                        let sort: Vec<Cell> = (!tools.key.is_empty() && !matches!(self.more, More::Playlist(_))).then(|| self.sort_chip(tools)).into_iter().collect();
                        if !sort.is_empty() || self.can_find() {
                            let row = add(Kind::Tools, 54.0, b, &sort);
                            self.find_field(row, &mut titles, &mut arrows);
                        }
                    }
                }
                Block::Artist { title, about, cells } => {
                    let first = first_line(cells, width);
                    let row = add(Kind::Artist, banner(width) + if first < cells.len() { 48.0 } else { 0.0 }, b, cells);
                    titles.push((row, title.clone(), about.clone(), String::new()));
                    shelves.push((row, first as i32, 0));
                }
                Block::Local { title, about, cells } => {
                    // The first two beside the cover, the others on their own: an album can be long.
                    let (beside, below) = cells.split_at(cells.len().min(2));
                    titles.push((add(Kind::Local, if below.is_empty() { 190.0 } else { 168.0 }, b, beside), title.clone(), about.clone(), String::new()));
                    for song in below.chunks(1) {
                        add(Kind::File, 44.0, b, song);
                    }
                }
            }
        }
        for (row, title, text, about) in titles {
            (rows[row].title, rows[row].text, rows[row].about) = (title.into(), text.into(), about.into());
        }
        for (row, left, right) in arrows {
            (rows[row].left, rows[row].right, rows[row].arrows) = (left, right, left || right);
        }
        for (row, deep, at) in shelves {
            (rows[row].deep, rows[row].at) = (deep, at);
        }
        for (row, first, last, off) in ends {
            (rows[row].first, rows[row].last, rows[row].off) = (first, last, off);
        }
        rows
    }

    fn select_chip(&self) -> Cell {
        cell("select", "", if self.picked.is_some() { "Done" } else { "Select" })
    }

    fn sort_chip(&self, tools: &Tools) -> Cell {
        let name = tools.choices().into_iter().find(|c| !self.sort.is_empty() && c.0 == self.sort).map(|c| format!("Sort: {}", c.1));
        cell("sort", "", name.as_deref().unwrap_or("Sort"))
    }

    /// Short lists are easy enough to look through.
    fn can_find(&self) -> bool {
        self.songs().len() >= 12 || !self.find.is_empty()
    }

    /// The field of a tools' `row`, with how many it found.
    fn find_field(&self, row: usize, titles: &mut Vec<(usize, String, String, String)>, arrows: &mut Vec<(usize, bool, bool)>) {
        if !self.can_find() {
            return;
        }
        let count = if self.find.trim().is_empty() { String::new() } else { format!("{} of {}", lists::shown(self.songs(), "", &self.find).len(), self.songs().len()) };
        titles.push((row, String::new(), count, String::new()));
        arrows.push((row, true, true));
    }

    /// Another step of shelf `block`, one screen left or right. False at its ends.
    pub fn turn(&mut self, block: usize, way: i32, width: f32) -> bool {
        let Some(Block::Shelf { cells, songs, dial, at, .. }) = self.blocks.get_mut(block) else { return false };
        let deep = deep(cells.len(), *songs, *dial, cards(width));
        let step = if *songs { grid(width) } else { cards(width) * deep };
        let to = if way > 0 { *at + step } else { at.saturating_sub(step) };
        if to >= cells.len() || to == *at {
            return false;
        }
        // The last step shows whole columns up to the end, as a scroll to it would.
        *at = if *songs { to } else { to.min((cells.len().div_ceil(deep) * deep).saturating_sub(step)) };
        true
    }

    /// Further releases for the shelf whose button is `n`. None: they didn't come. False: there is no such shelf.
    pub fn more_releases(&mut self, n: &str, new: Option<&Value>, width: f32) -> bool {
        let Some((block, Block::Shelf { pills, cells, .. })) = self.blocks.iter_mut().enumerate().find(|(_, b)| matches!(b, Block::Shelf { pills, .. } if pills.iter().any(|p| p.kind == "releases" && p.id == n))) else { return false };
        let first = cells.len();
        cells.extend(new.map(|v| items(&v["items"])).unwrap_or_default());
        let grown = cells.len() > first;
        if new.is_some_and(|v| v["more"] != true) {
            pills.retain(|p| p.kind != "releases");
        } else if let Some(p) = pills.iter_mut().find(|p| p.kind == "releases") {
            p.title = if new.is_some() { "More releases" } else { "Try again" }.into();
        }
        // On to the first new one.
        while grown && matches!(&self.blocks[block], Block::Shelf { at, .. } if *at + cards(width) <= first) && self.turn(block, 1, width) {}
        true
    }

    /// Resume, where the list was left partway: on from `song`, unless that plays or begins it anyway.
    pub fn resume(&mut self, song: &str, playing: &str) {
        if song.is_empty() || song == playing || !self.songs().iter().skip(1).any(|s| s.id == song) {
            return;
        }
        if let Some(Block::Album { cells, .. }) = self.blocks.first_mut() && cells.len() > 1 && !cells.iter().any(|c| c.kind == "resume") {
            cells.insert(2, cell("resume", song, "Resume"));
        }
    }

    /// The songs of the page's list: what Play and Shuffle start.
    pub fn songs(&self) -> &[Cell] {
        self.blocks.iter().find_map(|b| match b { Block::Songs(cells) => Some(&cells[..]), Block::Top(cells) => Some(&cells[1..]), _ => None }).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use slint::Model as _;

    fn shape(rows: &[Row]) -> Vec<(Kind, usize)> {
        rows.iter().map(|r| (r.kind, r.cells.row_count())).collect()
    }

    #[test]
    fn a_song_offers_its_other_versions() {
        let local = json!({ "tracks": [{ "id": "7", "title": "Yellow (Remastered)", "artist": "Coldplay;Someone", "duration": "269", "quality": "FLAC 16-bit/44.1 kHz" }, { "id": "8", "title": "Clocks", "artist": "Coldplay", "duration": 1 }] });
        let mut state = json!({ "track": { "id": "a", "title": "Yellow", "artists": "Coldplay, B" }, "duration": 266, "quality": { "text": "Opus · 141 kbps", "source": null }, "jam": { "code": null } });
        let labels = |state: &Value, back| versions(state, &local, back).into_iter().map(|v| (v.label, v.on)).collect::<Vec<_>>();
        assert_eq!(labels(&state, None), [("YouTube Music · Opus · 141 kbps".into(), true), ("YouTube Music · AAC".into(), false), ("My FLAC files · FLAC 16-bit · 44.1 kHz (4:29, YouTube 4:26)".into(), false)]);
        state["track"]["id"] = "local-7".into();
        assert_eq!(versions(&state, &local, None).len(), 1);
        assert_eq!(versions(&state, &local, Some("a"))[1].id, "a");
        state["jam"]["code"] = "ABC234".into();
        assert!(versions(&state, &local, Some("a")).is_empty());
    }

    #[test]
    fn times_and_counts_read_as_on_the_web() {
        assert_eq!([0.0, 65.9, 3661.0, -1.0].map(time), ["0:00", "1:05", "1:01:01", "0:00"]);
        assert_eq!([950.0, 5200.0, 62_000.0, 876_000_000.0, 1_500_000_000.0].map(compact), ["950", "5.2K", "62K", "876M", "1.5B"]);
        let list = [3600.0, 725.0, 175.0].map(|s| Cell { time: time(s).into(), ..Default::default() });
        assert_eq!((length(&list[..2], false).as_str(), length(&list[..2], true).as_str()), ("2 songs • 1 hr, 12 min", "1 hr, 12 min"));
        assert_eq!(length(&list[2..], false), "1 song • 2 min, 55 sec");
    }

    #[test]
    fn a_page_still_loading_lies_as_it_will() {
        let ys = |blocks: Vec<Block>| Page { blocks, more: More::None, ..Default::default() }.rows(988.0).iter().map(|r| (r.y, r.h)).collect::<Vec<_>>();
        let items: Vec<Value> = (0..12).map(|i| json!({ "id": i.to_string(), "kind": "song", "title": "A" })).collect();
        let data = json!({ "chips": [{ "title": "Relax" }], "sections": [{ "items": items, "speed_dial": true }, { "items": items, "rows": 4 }, { "items": items }] });
        assert_eq!(ys(waiting("home", "", "", false)), ys(page("home", "", "", &data).blocks));
        let list = json!({ "title": "A", "tracks": items[..10] });
        assert_eq!(ys(waiting("playlist", "PL", "", false)), ys(page("playlist", "PL", "", &list).blocks));
    }

    #[test]
    fn a_shelf_of_releases_grows_and_a_list_left_partway_resumes() {
        let cards = |from: usize, n: usize| (from..from + n).map(|i| json!({ "id": i.to_string(), "kind": "album", "title": "A" })).collect::<Vec<_>>();
        let mut p = page("artist", "UC", "", &json!({ "title": "A", "sections": [{ "title": "Albums", "items": cards(0, 6), "shelf": 0 }] }));
        let shelf = |p: &Page| { let Block::Shelf { pills, cells, at, .. } = &p.blocks[1] else { panic!() }; (pills.first().map(|c| c.title.to_string()), cells.len(), *at) };
        assert!(p.more_releases("0", None, 988.0) && !p.more_releases("1", None, 988.0));
        assert_eq!(shelf(&p), (Some("Try again".into()), 6, 0));
        p.more_releases("0", Some(&json!({ "items": cards(6, 8), "more": true })), 988.0);
        assert_eq!(shelf(&p), (Some("More releases".into()), 14, 5));
        p.more_releases("0", Some(&json!({ "items": [], "more": false })), 988.0);
        assert_eq!(shelf(&p), (None, 14, 5));

        let list = |left: &str, playing: &str| {
            let mut p = page("playlist", "PL", "", &json!({ "title": "A", "tracks": cards(0, 3) }));
            p.resume(left, playing);
            p.resume(left, playing);
            let Some(Block::Album { cells, .. }) = p.blocks.first() else { panic!() };
            cells.iter().map(|c| c.kind.to_string()).collect::<Vec<_>>().join(" ")
        };
        assert_eq!(list("2", "x"), " play resume shuffle radio");
        for (left, playing) in [("0", "x"), ("2", "2"), ("9", "x"), ("", "x")] {
            assert_eq!(list(left, playing), " play shuffle radio");
        }
    }

    #[test]
    fn a_shelf_turns_by_whole_cards_and_stops_at_its_ends() {
        let items: Vec<Value> = (0..12).map(|i| json!({ "id": i.to_string(), "kind": "album", "title": "A" })).collect();
        let mut p = page("home", "", "", &json!({ "sections": [{ "title": "Shelf", "items": items }], "more": "x" }));
        assert_eq!(p.more, More::Home("x".into()));
        assert_eq!(shape(&p.rows(988.0)), [(Kind::Heading, 0), (Kind::Cards, 12)]);
        assert!(!p.turn(0, -1, 988.0));
        assert!(p.turn(0, 1, 988.0) && p.turn(0, 1, 988.0) && !p.turn(0, 1, 988.0));
        let rows = p.rows(988.0);
        // The last whole step, not one half empty.
        assert!(rows[1].left && !rows[1].right && (rows[1].at, rows[1].deep) == (7, 1));
    }

    #[test]
    fn listen_again_has_two_rows_where_they_reach_the_edge() {
        let dial = |n: usize| page("home", "", "", &json!({ "sections": [{ "speed_dial": true, "items": (0..n).map(|i| json!({ "id": i.to_string(), "kind": "song" })).collect::<Vec<_>>() }] }));
        let shape = |n| { let r = &dial(n).rows(996.0)[1]; (r.deep, r.h, r.right) };
        assert_eq!([shape(8), shape(9), shape(13)], [(1, 238.0, true), (2, 494.0, false), (2, 494.0, true)]);
        // By whole columns, the last one half full.
        let mut p = dial(13);
        assert!(p.turn(0, 1, 996.0));
        assert_eq!((p.rows(996.0)[1].at, p.rows(996.0)[1].right), (2, false));
    }

    #[test]
    fn buttons_and_long_names_take_the_lines_they_need() {
        let tracks: Vec<Value> = (0..3).map(|i| json!({ "id": i.to_string(), "duration": 60 })).collect();
        let head = |title: &str, width: f32| { let r = page("playlist", "PL", "", &json!({ "title": title, "tracks": tracks })).rows(width); (r[0].deep, r[0].h) };
        assert_eq!(head("Slow Rivers mix", 996.0), (4, 276.0));
        let (first, h) = head("A name that is much too long to fit beside the cover in one line", 560.0);
        assert!(first < 4 && h > 276.0);
    }

    #[test]
    fn hints_wrap_where_the_screen_wraps_them() {
        assert_eq!((lines("", 12.5, 100.0), lines("One", 12.5, 100.0)), (0, 1));
        assert_eq!(lines("Keeps the volume of all songs about the same", 12.5, 140.0), 2);
    }

    #[test]
    fn rows_follow_each_other_without_gaps() {
        let tracks: Vec<Value> = (0..7).map(|i| json!({ "id": i.to_string(), "album": "One", "artist": ".A;B", "title": "T", "duration": "61", "quality": "FLAC 24-bit/96 kHz" })).collect();
        let rows = page("local", "", "", &json!({ "tracks": tracks, "roots": ["/m"] })).rows(988.0);
        assert_eq!(shape(&rows)[2..4], [(Kind::Local, 2), (Kind::File, 1)]);
        assert_eq!(rows[2].text, "A · 7 songs");
        assert_eq!((rows[2].cells.row_data(0).unwrap().plays.as_str(), rows[2].cells.row_data(0).unwrap().time.as_str()), ("24/96", "1:01"));
        assert!(rows.windows(2).all(|r| r[0].y + r[0].h == r[1].y && r[0].n + 1 == r[1].n));
    }

    #[test]
    fn a_narrow_search_puts_the_songs_under_the_best_answer() {
        let p = page("search", "all", "", &json!({ "top": { "id": "a", "kind": "artist" }, "tracks": [{ "id": "1" }, { "id": "2" }] }));
        assert_eq!(shape(&p.rows(988.0)), [(Kind::Heading, 2), (Kind::Top, 3)]);
        assert_eq!(shape(&p.rows(600.0)), [(Kind::Heading, 0), (Kind::Top, 1), (Kind::Heading, 2), (Kind::Song, 1), (Kind::Song, 1)]);
        // Play starts the songs, not the best answer.
        assert_eq!(p.songs().iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["1", "2"]);
        let songs = page("search", "songs", "", &json!({ "tracks": [{ "id": "1" }] }));
        assert_eq!(shape(&songs.rows(988.0)), [(Kind::Heading, 1), (Kind::Song, 1)]);
        assert_eq!(shape(&page("search", "albums", "", &json!({ "items": [] })).rows(988.0)), [(Kind::Heading, 0), (Kind::Note, 0)]);
    }

    #[test]
    fn the_librarys_lists_are_its_tabs() {
        let list = json!({ "tracks": [{ "id": "1" }, { "id": "2" }], "more": 7 });
        let tab = |id: &str, data: &Value| shape(&page("library", id, "", data).rows(988.0));
        let p = page("library", "songs", "", &list);
        assert_eq!((shape(&p.rows(988.0)), &p.more), (vec![(Kind::Title, 0), (Kind::Chips, 9), (Kind::Chips, 2), (Kind::Song, 1), (Kind::Song, 1)], &More::Playlist(7)));
        assert_eq!(tab("history", &list)[2], (Kind::Chips, 1));
        assert_eq!(tab("downloads", &list)[3], (Kind::Note, 0));
        assert_eq!(tab("downloads", &json!({ "tracks": [] }))[2..], [(Kind::Note, 0)]);
        assert_eq!(tab("playlists", &json!({ "playlists": [{ "id": "a" }] }))[2..], [(Kind::Cards, 1)]);
        // What is still loading leaves the list where it will be.
        let waits = Page { blocks: library("songs", false).into_iter().chain(waiting("library", "songs", "", false)).collect(), ..Default::default() };
        assert_eq!(waits.rows(988.0)[3].y, p.rows(988.0)[3].y);
    }
}
