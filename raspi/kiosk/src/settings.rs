//! Settings, as on the web page (raspi/web/index.html, #v-settings): what each row shows, and what
//! it sends when pressed. Everything is kept by the player, so the web page and this screen agree.

use std::collections::HashMap;

use serde_json::{Map, Value, json};

use crate::pages::{Block, More, Page, cell, time};
use crate::screen::{Fit, Own};
use crate::{Cell, Kind};

pub type Prefs = HashMap<&'static str, Value>;

/// What a switch, a button, a choice or a slider does.
#[derive(Clone)]
pub enum Act {
    /// `ask`: a question first, what it means, and the word for yes.
    Send { path: &'static str, body: Value, ask: Option<[String; 3]> },
    Pick { path: &'static str, options: Vec<(String, bool, Value)> },
    Slide { path: &'static str, key: &'static str, scale: Scale },
    Band,
    BitPerfect,
    /// The picture's size on this screen, as `App::fit_by` takes it.
    Fit(&'static str),
    /// Ends the kiosk, after a question.
    Exit,
    /// The screen saver, now.
    Saver,
    /// A jam's code is asked for.
    Join,
    /// The name others in a jam see is asked for.
    Name,
    /// A section of Home comes back.
    ShowSection(String),
    Comment(Comment),
}

/// What a button of the Comments page does; `at`: which of the player's items.
#[derive(Clone)]
pub enum Comment {
    Like(usize),
    /// Its replies, or what follows it.
    More(usize),
    Sort(String),
    Write { path: &'static str, params: String, ask: String },
}

#[derive(Clone, Copy)]
pub struct Scale {
    lo: f64,
    hi: f64,
    step: f64,
}

pub const BAND: Scale = Scale { lo: -12.0, hi: 12.0, step: 0.5 };

impl Scale {
    /// The step nearest to a place on the slider (0 to 1).
    pub fn value(self, at: f32) -> f64 {
        let v = self.lo + (f64::from(at) * (self.hi - self.lo) / self.step).round() * self.step;
        (v.clamp(self.lo, self.hi) * 100.0).round() / 100.0
    }

    pub fn at(self, value: f64) -> f32 {
        ((value - self.lo) / (self.hi - self.lo)).clamp(0.0, 1.0) as f32
    }
}

/// As JavaScript writes it: the player takes no 5.0 where it wants a whole number.
pub fn number(v: f64) -> Value {
    if v.fract() == 0.0 { json!(v as i64) } else { json!(v) }
}

pub fn shown(key: &str, v: f64) -> String {
    let sign = if v > 0.0 { "+" } else if v < 0.0 { "\u{2212}" } else { "" };
    match key {
        "crossfade_secs" => format!("{v} s"),
        "speed" => format!("{v}×"),
        "reverb" | "bass" if v == 0.0 => "Off".into(),
        "reverb" | "bass" => format!("{v}%"),
        "balance" if v == 0.0 => "Center".into(),
        "balance" => format!("{} {}", if v < 0.0 { "L" } else { "R" }, v.abs()),
        _ => format!("{sign}{}", v.abs()),
    }
}

pub struct Item {
    pub kind: Kind,
    pub title: String,
    pub hint: String,
    pub off: bool,
    pub controls: Vec<(Cell, Act)>,
}

fn row(title: &str, hint: &str, controls: Vec<(Cell, Act)>) -> Item {
    Item { kind: Kind::Set, title: title.into(), hint: hint.into(), off: false, controls }
}

fn switch(title: &str, on: bool, act: Act) -> (Cell, Act) {
    (Cell { on, ..cell("switch", "", title) }, act)
}

fn toggle(path: &'static str, prefs: &Value, key: &str, title: &str, hint: &str) -> Item {
    let on = prefs[key] == true;
    row(title, hint, vec![switch(title, on, Act::Send { path, body: json!({ key: !on }), ask: None })])
}

fn button(label: &str, path: &'static str, body: Value, ask: Option<[&str; 3]>) -> (Cell, Act) {
    (cell("button", "", label), Act::Send { path, body, ask: ask.map(|a| a.map(str::to_owned)) })
}

fn pick(title: &str, hint: &str, path: &'static str, options: Vec<(String, bool, Value)>) -> Item {
    let now = options.iter().find(|o| o.1).map_or("", |o| &o.0).to_owned();
    row(title, hint, vec![(cell("pick", "", &now), Act::Pick { path, options })])
}

fn choice(path: &'static str, prefs: &Value, key: &str, title: &str, options: &[(Value, &str)]) -> Item {
    pick(title, "", path, options.iter().map(|(v, name)| ((*name).to_owned(), prefs[key] == *v, json!({ key: v }))).collect())
}

fn slider(path: &'static str, prefs: &Value, key: &'static str, title: &str, hint: &str, scale: Scale) -> Item {
    let value = prefs[key].as_f64().unwrap_or(scale.lo);
    // The player keeps some as 32 bits: 1.1 comes back as 1.10000002.
    let value = (value * 100.0).round() / 100.0;
    // One that goes both ways fills from where it changes nothing.
    let from = scale.at(if key == "speed" { 1.0 } else { scale.lo.max(0.0) });
    let bar = Cell { value: scale.at(value), from, time: shown(key, value).into(), by: shown(key, scale.lo).into(), plays: shown(key, scale.hi).into(), ..cell("range", "", title) };
    Item { kind: Kind::Range, ..row(title, hint, vec![(bar, Act::Slide { path, key, scale })]) }
}

/// Everything that changes the samples, off: what the DAC gets is the file's own.
pub fn neutral() -> Map<String, Value> {
    let Value::Object(all) = json!({ "crossfeed": 0, "mono": false, "balance": 0, "equalizer": false, "reverb": 0, "bass": 0, "normalize": false, "speed": 1, "pitch": 0 }) else { unreachable!() };
    all
}

pub fn bit_perfect(settings: &Value) -> bool {
    neutral().iter().all(|(k, v)| settings[k] == *v || settings[k].as_f64().is_some_and(|n| Some(n) == v.as_f64()))
}

pub const BIT_PERFECT: &str = "Crossfeed, equalizer, reverb, bass boost, speed and normalization off, so the DAC gets the file's own samples. Switch off to get your settings back.";

const CATEGORIES: [&str; 12] = ["downloads", "screen", "kiosk", "account", "connections", "playback", "sound", "equalizer", "lyrics", "videos", "content", "advanced"];

/// Every row of every category that says all the words searched for, under its category's name.
fn found(prefs: &Prefs, live: &Live) -> Page {
    let words = live.search.to_lowercase();
    let mut blocks = Vec::new();
    for category in CATEGORIES {
        let items: Vec<Item> = page(category, prefs, live).blocks.into_iter().filter_map(|b| if let Block::Set(items) = b { Some(items) } else { None }).flatten().filter(|item| {
            // The bands' hint is their curve.
            let hint = if item.kind == Kind::Bands { "" } else { &item.hint };
            let text = format!("{} {} {hint}", name(category), item.title).to_lowercase();
            words.split_whitespace().all(|w| text.contains(w))
        }).collect();
        if !items.is_empty() {
            blocks.push(Block::Label(name(category).into()));
            blocks.push(Block::Set(items));
        }
    }
    if blocks.is_empty() {
        blocks.push(Block::Note("No settings match.".into()));
    }
    Page { blocks, more: More::None, ..Default::default() }
}

/// What the ten bands make together, as `response` and `drawCurve` on the web page work it out, as a path
/// in a box 24 (dB) high.
fn curve(sliders: &[f64; 10]) -> String {
    // Slint's Path keeps the box's shape, so x is stretched here: 686 by 154 units of the screen, as
    // the bands are drawn in a sheet 760 wide. shortcut: a narrower window would need its own figure.
    const CURVE_WIDE: f64 = 686.0 / 10.0 / (154.0 / 24.0);
    let band = |i: usize| 31.25 * f64::from(1u32 << i);
    let phi = |f: f64| 4.0 * (std::f64::consts::PI * f / 48000.0).sin().powi(2);
    let design = |i: usize, db: f64| {
        let (a, w0) = (10f64.powf(db / 40.0), 2.0 * std::f64::consts::PI * band(i) / 48000.0);
        let alpha = w0.sin() * (0.5f64.asinh() * w0 / w0.sin()).sinh();
        let a0 = 1.0 + alpha / a;
        [(1.0 + alpha * a) / a0, -2.0 * w0.cos() / a0, (1.0 - alpha * a) / a0, (1.0 - alpha / a) / a0]
    };
    let half = |p: f64, b0: f64, b1: f64, b2: f64| (b0 + b1 + b2).powi(2) - p * (b0 * b1 + b1 * b2 + 4.0 * b0 * b2) + p * p * b0 * b2;
    let power = |[b0, b1, b2, a2]: [f64; 4], p: f64| half(p, b0, b1, b2) / half(p, 1.0, b1, a2);
    // Neighbors spill into each other: gains of their own, so that the curve meets every slider.
    let mut gains = [0.0; 10];
    if sliders.iter().any(|&s| s != 0.0) {
        let mut at = [17.0; 10];
        for _ in 0..3 {
            let (mut a, mut b) = ([[0.0; 10]; 10], [0.0; 10]);
            let bands: [[f64; 4]; 10] = std::array::from_fn(|m| design(m, at[m]));
            for k in 0..19usize {
                let (i, j) = (k / 2, k.div_ceil(2));
                let (want, weight) = ((sliders[i] + sliders[j]) / 2.0, if k % 2 == 1 { 1.0 } else { 30.0 });
                let row: [f64; 10] = std::array::from_fn(|m| 10.0 * power(bands[m], phi((band(i) * band(j)).sqrt())).log10() / at[m]);
                for r in 0..10 {
                    b[r] += weight * row[r] * want;
                    for c in 0..10 {
                        a[r][c] += weight * row[r] * row[c];
                    }
                }
            }
            // a x = b, by elimination.
            for c in 0..10 {
                let p = (c + 1..10).fold(c, |best, r| if a[r][c].abs() > a[best][c].abs() { r } else { best });
                a.swap(c, p);
                b.swap(c, p);
                for r in c + 1..10 {
                    let k = a[r][c] / a[c][c];
                    for m in c..10 {
                        a[r][m] -= k * a[c][m];
                    }
                    b[r] -= k * b[c];
                }
            }
            let mut x = [0.0; 10];
            for c in (0..10).rev() {
                x[c] = (b[c] - (c + 1..10).map(|m| x[m] * a[c][m]).sum::<f64>()) / a[c][c];
            }
            gains = x.map(|v| v.clamp(-36.0, 36.0));
            at = x.map(|v| v.abs().clamp(1.0, 36.0));
        }
    }
    let bands: [[f64; 4]; 10] = std::array::from_fn(|i| design(i, gains[i]));
    let db = |f: f64| bands.iter().map(|&b| 10.0 * power(b, phi(f)).log10()).sum::<f64>();
    let points: Vec<String> = (0..=90).map(|k| { let x = f64::from(k) / 10.0; format!("{:.2} {:.2}", (x + 0.5) * CURVE_WIDE, 12.0 - db(band(0) * 2f64.powf(x))) }).collect();
    format!("M{}", points.join("L"))
}

/// The Comments page from the player's answer.
pub fn comments(data: &Value) -> Vec<Block> {
    let mut blocks = Vec::new();
    if data["off"] == true {
        blocks.push(Block::Note("Comments are turned off for this song.".into()));
        return blocks;
    }
    let signed_in = data["signed_in"] == true;
    let act = |label: &str, on: bool, what: Comment| (Cell { on, id: "chip".into(), ..cell("button", "", label) }, Act::Comment(what));
    let write = |label: &str, path: &'static str, params: &str, ask: String| act(label, false, Comment::Write { path, params: params.into(), ask });
    let mut head = Vec::new();
    for (i, label) in ["Top", "Newest"].into_iter().enumerate() {
        if let Some(token) = data["sort"][i].as_str() {
            head.push(act(label, false, Comment::Sort(token.into())));
        }
    }
    if let Some(params) = data["create"].as_str().filter(|_| signed_in) {
        head.push(write("Add a comment", "comments/post", params, "Add a comment".into()));
    }
    if !head.is_empty() {
        blocks.push(Block::Set(vec![row(data["count"].as_str().unwrap_or_default(), "", head)]));
    }
    let items = data["items"].as_array().map_or(&[][..], Vec::as_slice);
    if items.is_empty() {
        blocks.push(Block::Note("No comments yet.".into()));
        return blocks;
    }
    let list = items.iter().enumerate().map(|(n, c)| {
        let text = |key: &str| c[key].as_str().unwrap_or_default();
        let indent = "    ".repeat(c["depth"].as_u64().unwrap_or(0).min(2) as usize);
        if c["more"].is_string() {
            return row("", "", vec![act(text("label"), false, Comment::More(n))]);
        }
        let who: Vec<&str> = [text("author"), text("published"), if c["creator"] == true { "Creator" } else { "" }, if c["hearted"] == true { "♥" } else { "" }].into_iter().filter(|t| !t.is_empty()).collect();
        let liked = c["liked"] == true;
        let likes = if liked { format!("Liked {}", text("likes_liked")) } else { format!("Like {}", text("likes")) };
        let mut buttons = vec![act(likes.trim(), liked, Comment::Like(n))];
        if c["replies_token"].is_string() && !["", "0"].contains(&text("replies")) {
            buttons.push(act(&format!("{} replies", text("replies")), false, Comment::More(n)));
        }
        if let Some(params) = c["reply_params"].as_str().filter(|_| signed_in) {
            buttons.push(write("Reply", "comments/reply", params, format!("Reply to {}", text("author"))));
        }
        row(&format!("{indent}{}", who.join(" • ")), text("text"), buttons)
    });
    blocks.push(Block::Set(list.collect()));
    blocks
}

/// Which answers a category is made of, the ones it can't do without first.
pub fn needs(category: &str) -> &'static [&'static str] {
    match category {
        "playback" => &["playback", "settings", "song_sounds"],
        "videos" => &["playback", "settings"],
        "sound" => &["settings", "playback", "outputs", "speaker"],
        "equalizer" => &["settings"],
        "lyrics" => &["settings", "extras"],
        "content" => &["libsettings", "extras"],
        "connections" => &["account", "outputs", "sources", "spotify", "extras", "link"],
        "downloads" => &["libsettings"],
        "screen" | "kiosk" => &[],
        "search" => &["account", "settings", "playback", "song_sounds", "outputs", "speaker", "extras", "libsettings", "sources", "spotify", "link", "dns"],
        "advanced" => &["extras", "dns"],
        _ => &["account"],
    }
}

pub fn name(category: &str) -> &'static str {
    match category {
        "playback" => "Playback",
        "sound" => "Sound",
        "equalizer" => "Equalizer",
        "lyrics" => "Lyrics",
        "videos" => "Music videos",
        "content" => "Content & ratings",
        "connections" => "Connections",
        "screen" => "Fit to screen",
        "search" => "Search results",
        "kiosk" => "Kiosk",
        "downloads" => "Downloads",
        "advanced" => "Advanced",
        _ => "Account",
    }
}

/// What the player's state says that Settings shows.
#[derive(Default)]
pub struct Live {
    pub sleep: Value,
    pub hidden: Value,
    pub hidden_songs: Value,
    /// Whether the playing song has a sound of its own, and its name. Null: the player can't do that.
    pub own_sound: Value,
    pub playing: String,
    /// The jam the player is in, or not.
    pub jam: Value,
    /// The playing song is lossless: only then is there something to keep exact.
    pub lossless: bool,
    /// The dashboard's address for a phone or a computer, if one is sure to work.
    pub address: String,
    /// Which photo of the account: another channel has another one.
    pub photo: u32,
    /// The picture's size here, in pixels, and what the screen says of its own.
    pub size: (u32, u32),
    pub own: Own,
    pub fit: Fit,
    /// Minutes before the screen saver comes; 0: never.
    pub saver: u32,
    /// Sections of Home taken off it.
    pub home_hidden: Vec<String>,
    /// What Settings is searched for.
    pub search: String,
    /// The name others in a jam see; empty: the player's own.
    pub name: String,
    /// The waveform over the seek bar, on this screen.
    pub wave: bool,
}

/// The kiosk itself: the web page has nothing like it.
fn kiosk_page(live: &Live) -> Vec<Block> {
    let times = [0, 1, 5, 10, 30].map(|m| {
        let name = match m { 0 => "Off".to_owned(), 1 => "1 minute".to_owned(), m => format!("{m} minutes") };
        (name, live.saver == m, json!({ "minutes": m }))
    });
    vec![Block::Set(vec![
        pick("Screen saver", "Without a touch, the mouse or a key for this long, the screen dims to the song and the time. The sound goes on.", "saver", times.into()),
        row("See the screen saver", "Any touch or key brings the page back.", vec![(cell("button", "", "Try it now"), Act::Saver)]),
    ]), Block::Set(vec![row("Exit kiosk", "Back to the Pi's text console. Music keeps playing.", vec![(cell("button", "", "Exit"), Act::Exit)])])]
}

/// What the question before exiting says; `vnc`: it runs in cage, for VNC.
pub fn exit_meaning(vnc: bool) -> String {
    let unit = if vnc { "aeri-kiosk-vnc" } else { "aeri-kiosk-native" };
    format!("This screen goes back to the Pi’s text console. Music, the web page and the sound keep going. To get the kiosk back, restart the Pi, or run: sudo systemctl start {unit}")
}

pub fn sign_in_at(address: &str) -> String {
    if address.is_empty() { "Sign in on your phone or computer.".into() } else { format!("Sign in on your phone or computer, at {address}") }
}

/// Kept by the kiosk, for this screen only: the web page has nothing like it.
fn fit_page(live: &Live) -> Vec<Block> {
    let (w, h) = live.size;
    let own = match live.own {
        Own::Told(a, b) if (a, b) != (w, h) => format!("The screen reports {a} × {b} as its own size, and the Pi sends {w} × {h}."),
        Own::Told(..) => "Reported by the screen itself.".into(),
        Own::Silent => "Set on the Pi: this TV did not report its size. It may cut the edges off, and can’t tell how much.".into(),
        Own::Unknown => "The size of the kiosk’s window.".into(),
    };
    let Fit { w: wide, h: high, .. } = live.fit;
    let used = if live.fit == Fit::default() { "The whole screen is used.".into() } else { format!("{wide}% of the width and {high}% of the height are used.") };
    let mut controls = vec![(cell("button", "", "Adjust"), Act::Fit("open"))];
    if live.fit != Fit::default() {
        controls.push((cell("button", "", "Reset"), Act::Fit("reset")));
    }
    vec![
        Block::Set(vec![row(&format!("Resolution: {w} × {h}"), &own, Vec::new()), row("Picture size", &used, controls)]),
        Block::Note("Are the edges cut off? Adjust makes the picture smaller until all of it shows. This is for this screen only; phones and computers stay as they are. On a keyboard: Ctrl and −, Ctrl and +, Ctrl and 0.".into()),
    ]
}

/// Listen together, as the player's `room` is. Joining takes typing a code, on a phone or a computer.
pub fn together(room: &Value, address: &str, name: &str) -> Page {
    let jam = |key: &str, title: &str, hint: &str| toggle("jam/control", room, key, title, hint);
    let label = |title: &str| Block::Label(title.into());
    let chip = |name: &str, on: bool, body: Value| {
        let (cell, act) = button(name, "jam/control", body, None);
        (Cell { on, id: "chip".into(), ..cell }, act)
    };
    let mut blocks = vec![
        Block::Title("Listen together".into()),
        Block::Note("Start a jam and friends hear what you play, at the same moment. Everyone listens on their own ytm-rs on a computer, and anyone can add songs.".into()),
    ];
    if let Some(said) = ["error", "notice"].iter().find_map(|k| room[*k].as_str()).or_else(|| (room["connecting"] == true).then_some("Connecting…")) {
        blocks.push(Block::Note(said.into()));
    }
    let Some(code) = room["code"].as_str() else {
        let (cell, act) = button("Start", "jam/start", json!({ "name": "" }), None);
        let start = (Cell { on: true, by: "\u{e1a4}".into(), ..cell }, act);
        let there = if address.is_empty() { "Type the host’s code in Listen together there.".into() } else { format!("Type the host’s code in Listen together there, at {address}") };
        blocks.extend([
            label("Start a jam"),
            Block::Set(vec![row("Your name", &if name.is_empty() { "What others in the jam see.".to_owned() } else { format!("What others in the jam see: {name}") }, vec![(Cell { id: "chip".into(), ..crate::pages::cell("button", "", "Change") }, Act::Name)]), row("Host a jam", "You get a code and a link to share. You control playback.", vec![start])]),
            label("Join a jam"),
            Block::Set(vec![
                row("Join with a code", "Type the code from the host.", vec![(Cell { id: "chip".into(), ..button("Join", "jam/join", json!({}), None).0 }, Act::Join)]),
                row("Join on your phone or computer", &there, Vec::new()),
            ]),
        ]);
        return Page { blocks, more: More::None, ..Default::default() };
    };
    let spaced = code.chars().map(String::from).collect::<Vec<_>>().join(" ");
    let host = room["host"] == true;
    let adding = room["adding"] == true;
    let mut rows = Vec::new();
    if host {
        rows.push(jam("adding", "Guests can add songs", "Songs they play go into the queue, right after the current one."));
        if adding {
            rows.push(jam("play_now", "Guests’ songs play right away", "A song a guest plays starts for everyone right away. The one that was playing stays behind it in the queue, so Previous goes back to it."));
            let cap = room["cap"].as_u64().unwrap_or(0);
            let caps = [(5, "5"), (10, "10"), (20, "20"), (0, "Unlimited")].map(|(n, name)| chip(name, n == cap, json!({ "cap": n })));
            rows.push(row("Songs per guest", "How many songs each guest can have waiting at once.", caps.into()));
        }
        rows.push(jam("control", "Guests can control playback", "Play and pause, skip, go back, seek, and jump to a song in the queue."));
        let turns = room["by_listener"] == true;
        let mut orders: Vec<_> = [(false, "As added"), (true, "By listener")].map(|(on, name)| chip(name, on == turns, json!({ "by_listener": on }))).into();
        let (cell, act) = button("Shuffle once", "shuffle", json!({}), None);
        orders.push((Cell { id: "chip".into(), ..cell }, act));
        rows.push(row("Queue order", "By listener, everyone’s songs take turns, one each.", orders));
        rows.push(row("End the jam", "Everyone leaves; your music keeps playing.", vec![button("End jam", "jam/leave", json!({}), None)]));
    } else {
        let can = match (adding, room["control"] == true) {
            (true, true) => "You can add songs and control playback.",
            (true, false) => "Songs you play are added to the queue. The host controls playback.",
            (false, true) => "You can control playback. The host turned off adding songs.",
            (false, false) => "The host controls the queue and playback.",
        };
        rows.push(row("Following the host", can, Vec::new()));
        rows.push(row("Leave the jam", "The music keeps playing here, on your own.", vec![button("Leave", "jam/leave", json!({}), None)]));
    }
    let people = room["members"].as_array().into_iter().flatten().map(|m| {
        let you = if m["you"] == true { " (you)" } else { "" };
        Item { kind: Kind::Person, ..row(&format!("{}{you}", m["name"].as_str().unwrap_or_default()), if m["host"] == true { "Host" } else { "" }, Vec::new()) }
    });
    blocks.extend([
        Block::Set(vec![Item { kind: Kind::Code, ..row(&spaced, room["link"].as_str().unwrap_or_default(), vec![(cell("note", "", if host { "Share this code or link with friends" } else { "You’re in the jam" }), Act::Band)]) }]),
        label("Playback"),
        Block::Set(rows),
        label("People"),
        Block::Set(people.collect()),
    ]);
    Page { blocks, more: More::None, ..Default::default() }
}

pub fn page(category: &str, prefs: &Prefs, live: &Live) -> Page {
    let mut blocks = Vec::new();
    let get = |key: &str| prefs.get(key).unwrap_or(&Value::Null);
    if category == "screen" {
        blocks.extend(fit_page(live));
        return Page { blocks, more: More::None, ..Default::default() };
    }
    if category == "search" {
        return found(prefs, live);
    }
    if category == "kiosk" {
        return Page { blocks: kiosk_page(live), ..Default::default() };
    }
    if get(needs(category)[0]).is_null() {
        blocks.push(Block::Wait(&["set"]));
        return Page { blocks, more: More::None, ..Default::default() };
    }
    let (settings, playback, extras, lib) = (get("settings"), get("playback"), get("extras"), get("libsettings"));
    let head = |blocks: &mut Vec<Block>, title: &str| blocks.push(Block::Label(title.into()));
    match category {
        "playback" => {
            let end = live.sleep["end"] == true;
            let left = live.sleep["seconds"].as_f64();
            let mut sleep = vec![("Off".to_owned(), live.sleep.is_null(), json!({}))];
            sleep.extend([(15, "15 minutes"), (30, "30 minutes"), (45, "45 minutes"), (60, "1 hour"), (120, "2 hours")].map(|(m, name)| (name.to_owned(), false, json!({ "minutes": m }))));
            sleep.push(("End of song".into(), end, json!({ "end": true })));
            let hint = if end { "Pauses at the end of this song.".into() } else { left.map(|s| format!("Pauses in {}.", time(s))).unwrap_or_default() };
            let mut sleep = pick("Sleep timer", &hint, "playback/sleep", sleep);
            if left.is_some() && !end {
                sleep.controls[0].0.title = "On".into();
            }
            let styles = playback["styles"].as_array().into_iter().flatten().map(|s| (s["name"].as_str().unwrap_or_default().to_owned(), playback["crossfade_style"] == s["key"], json!({ "crossfade_style": s["key"] }))).collect();
            let every = (1..=10).map(|n| (if n == 1 { "Every song".to_owned() } else { format!("{n} songs") }, playback["smart_shuffle_every"] == n, json!({ "smart_shuffle_every": n }))).collect();
            let mut every = pick("Mix one in after", "", "playback", every);
            every.off = playback["smart_shuffle"] != true;
            // In the app's order (src/ui/pages.rs, settings_playback).
            blocks.push(Block::Set(vec![
                toggle("settings", settings, "autoplay", "Autoplay", "Keep playing similar songs when the queue ends."),
                toggle("playback", playback, "pick_up_queue", "Pick up the queue from other devices", "When nothing is playing here, bring in the queue you last played on your phone or elsewhere, paused. Needs Premium."),
                toggle("playback", playback, "resume_on_start", "Resume playback when the player starts", "Play the last song on from where you left it."),
                toggle("playback", playback, "shuffle_unplayed_albums", "Shuffle only unplayed album tracks", "When you shuffle during an album, only tracks that haven't started playing in this queue are shuffled next."),
                toggle("playback", playback, "smart_shuffle", "Smart shuffle", "While shuffling, songs like the one playing are mixed in."),
                every,
                choice("playback", playback, "shuffle_mode", "Shuffle", &[(json!("balanced"), "Balanced: an artist's songs apart"), (json!("random"), "True random")]),
                sleep,
                toggle("settings", settings, "queue_in_order", "Keep the order of added songs", "Add to queue plays right after the songs you added before, not at the end. Off, they still go ahead of the songs autoplay picked."),
                row("Waveform on the seek bar", "The shape of the song above the bar, on this screen. Measuring it takes the Pi a moment. Lossless songs have none on a 32-bit Pi.", vec![switch("Waveform on the seek bar", live.wave, Act::Send { path: "wave", body: json!({ "on": !live.wave }), ask: None })]),
            ]));
            head(&mut blocks, "Between songs");
            let fades = playback["crossfade"] == true;
            let mut gapless = toggle("playback", playback, "gapless", "Gapless playback", "Play consecutive songs without a pause between them, for albums and live sets that run together.");
            if fades {
                gapless = Item { off: true, controls: vec![switch("Gapless playback", false, Act::Band)], ..gapless };
            }
            let mut between = vec![gapless, toggle("playback", playback, "crossfade", "Crossfade songs", "Blend the end of each song into the start of the next.")];
            if fades {
                between.extend([
                    slider("playback", playback, "crossfade_secs", "Crossfade length", "", Scale { lo: 1.0, hi: 12.0, step: 1.0 }),
                    pick("Crossfade style", "Blend at a steady rate, ease into and out of the fade, or switch the bass near the middle.", "playback", styles),
                    toggle("playback", playback, "crossfade_skips", "Crossfade when skipping", "Also fade into the next song when you skip ahead. Going back or picking a song still switches right away."),
                ]);
            }
            between.push(toggle("settings", settings, "skip_silence", "Skip silence at the end", "When a song goes quiet for a few seconds in its second half, go on to the next one. Skips long silent endings and the hidden tracks after them."));
            blocks.push(Block::Set(between));
            if !settings.is_null() {
                head(&mut blocks, "Speed and effects");
                const VIBES: [(&str, f64, bool, u32, u32, u32); 5] = [("Slowed", 0.85, false, 55, 1, 30), ("Daycore", 0.75, false, 65, 2, 20), ("Nightcore", 1.25, false, 0, 0, 10), ("Sped up", 1.15, true, 10, 0, 15), ("Normal", 1.0, true, 0, 0, 0)];
                let vibes = VIBES.map(|(name, speed, keep, reverb, room, bass)| {
                    let on = settings["speed"].as_f64().is_some_and(|s| (s - speed).abs() < 0.001) && settings["reverb"] == reverb && settings["bass"] == bass;
                    (name.to_owned(), on, json!({ "speed": number(speed), "keep_pitch": keep, "pitch": 0, "reverb": reverb, "room": room, "bass": bass }))
                });
                let mut vibe = pick("Sound preset", "Speed, reverb and bass set together. Normal puts them back.", "settings", vibes.into());
                if vibe.controls[0].0.title.is_empty() {
                    vibe.controls[0].0.title = "Custom".into();
                }
                let mut effects = vec![
                    vibe,
                    slider("settings", settings, "speed", "Speed", "", Scale { lo: 0.5, hi: 2.0, step: 0.05 }),
                    toggle("settings", settings, "keep_pitch", "Keep the pitch", "Faster or slower without sounding higher or lower. Off, the pitch changes with the speed, like a record."),
                    slider("settings", settings, "pitch", "Transpose", "Higher or lower by semitones, at the same speed. 12 is an octave. Stutters on a Pi 2: keep it at 0 there.", Scale { lo: -12.0, hi: 12.0, step: 1.0 }),
                    slider("settings", settings, "reverb", "Reverb", "Songs sound as if played in a room or a hall. Only you hear it: downloads don't get it.", Scale { lo: 0.0, hi: 100.0, step: 5.0 }),
                    choice("settings", settings, "room", "Room size", &[(json!(0), "Room"), (json!(1), "Hall"), (json!(2), "Big hall")]),
                    slider("settings", settings, "bass", "Bass boost", "More of the low end.", Scale { lo: 0.0, hi: 100.0, step: 5.0 }),
                ];
                effects.extend(own_sound(live));
                blocks.push(Block::Set(effects));
            }
            let songs = get("song_sounds")["songs"].as_array().map_or(&[][..], Vec::as_slice);
            if !songs.is_empty() {
                head(&mut blocks, "Remembered songs");
                let forget = |body: Value, ask| button(if body["all"] == true { "Forget all" } else { "Forget" }, "song_sound/forget", body, ask);
                let mut list: Vec<Item> = songs.iter().map(|s| {
                    let about: Vec<&str> = ["artist", "about"].iter().filter_map(|k| s[*k].as_str()).filter(|t| !t.is_empty()).collect();
                    row(s["title"].as_str().unwrap_or_default(), &about.join(" · "), vec![forget(json!({ "id": s["id"] }), None)])
                }).collect();
                if songs.len() > 1 {
                    let question = format!("Forget the sound of all {} songs?", songs.len());
                    list.push(row(&format!("{} songs", songs.len()), "", vec![forget(json!({ "all": true }), Some([&question, "", "Forget all"]))]));
                }
                blocks.push(Block::Set(list));
            }
        }
        "sound" => {
            // In the app's order (src/ui/pages.rs, settings_sound).
            let steps = playback["steps"].as_array().into_iter().flatten().map(|s| (format!("{s}%"), playback["volume_step"] == *s, json!({ "volume_step": s }))).collect();
            let crossfeed = choice("settings", settings, "crossfeed", "Headphone crossfeed", &[(json!(0), "Off"), (json!(1), "Light"), (json!(2), "Medium"), (json!(3), "Strong")]);
            blocks.push(Block::Set(vec![
                toggle("settings", settings, "normalize", "Volume normalization", "Songs play at the same level: loud ones turned down, as on YouTube Music, and quiet ones up by as much as 6 dB."),
                toggle("playback", playback, "log_volume", "Logarithmic volume", "Space the volume slider out the way ears hear loudness, so quiet levels aren't squeezed into its first few pixels."),
                pick("Volume step", "How far Ctrl with Up or Down moves the volume.", "playback", steps),
                toggle("settings", settings, "pause_fade", "Fade when pausing", "Turn the music down when you pause, and back up when you play again, over a fifth of a second. Off, it stops and starts right away."),
                toggle("playback", playback, "high_quality", "High quality audio", "256 kbps instead of 128 kbps, for accounts with YouTube Premium. Applies from the next song. Slow to prepare on a Pi 2."),
                Item { hint: "Let each ear hear a little of the other side's bass, as from speakers in front of you, so songs panned hard to one side are easier on the ears over headphones.".into(), ..crossfeed },
                toggle("settings", settings, "mono", "Mono audio", "Play both channels in each ear: for one earbud, or hearing in one ear."),
                slider("settings", settings, "balance", "Balance", "Move the sound toward the left or right ear. It stays as loud overall: the side it moves toward gets louder as the other gets quieter.", Scale { lo: -100.0, hi: 100.0, step: 5.0 }),
            ]));
            let outputs = get("outputs");
            if !outputs.is_null() {
                head(&mut blocks, "Sound output");
                let state = match outputs["state"].as_str() {
                    Some("connecting") => "Connecting…",
                    Some("failed" | "unplugged") => outputs["error"].as_str().unwrap_or_default(),
                    _ => "",
                };
                let mut to = pick("Play on", state, "outputs", outputs_list(outputs));
                if to.controls[0].0.title.is_empty() {
                    to.controls[0].0.title = missing_output(outputs).into();
                }
                let mut list = vec![to];
                if live.lossless {
                    list.push(row("Bit-perfect", BIT_PERFECT, vec![switch("Bit-perfect", bit_perfect(settings), Act::BitPerfect)]));
                }
                list.push(toggle("outputs", outputs, "search", "Find speakers on your network", "Look for AirPlay and Chromecast speakers on your network, so the music can play on them."));
                if !get("speaker").is_null() {
                    list.push(toggle("speaker", get("speaker"), "on", "Raspi as a speaker", "Show this Pi as an AirPlay speaker named “Raspi”. Sound from your computer plays on the selected output, and the Pi’s own player waits."));
                }
                blocks.push(Block::Set(list));
            }
        }
        "equalizer" => {
            let mut presets: Vec<_> = settings["presets"].as_array().into_iter().flatten().map(|p| (p.as_str().unwrap_or_default().to_owned(), settings["preset"] == *p, json!({ "preset": p, "equalizer": true }))).collect();
            // Only shown, not offered: it is what the sliders make.
            let custom = !presets.iter().any(|p| p.1);
            presets.retain(|p| !p.0.is_empty());
            let mut preset = pick("Preset", "", "settings", presets);
            if custom {
                preset.controls[0].0.title = "Custom".into();
            }
            let names = [("31", "31 Hz"), ("62", "62 Hz"), ("125", "125 Hz"), ("250", "250 Hz"), ("500", "500 Hz"), ("1k", "1 kHz"), ("2k", "2 kHz"), ("4k", "4 kHz"), ("8k", "8 kHz"), ("16k", "16 kHz")];
            let bands = names.iter().enumerate().map(|(i, (short, name))| {
                let gain = settings["eq"][i].as_f64().unwrap_or(0.0);
                (Cell { value: BAND.at(gain), time: shown("eq", gain).into(), ..cell("band", name, short) }, Act::Band)
            });
            let off = settings["equalizer"] != true;
            preset.off = off;
            let mut list = vec![
                toggle("settings", settings, "equalizer", "Equalizer", "Shape the sound from deep bass to treble. Only what you hear changes, not downloads. Uses more of the Pi's processor."),
                preset,
                Item { kind: Kind::Bands, off, ..row("Ten bands", &curve(&std::array::from_fn(|i| settings["eq"][i].as_f64().unwrap_or(0.0))), bands.collect()) },
                Item { off, ..toggle("settings", settings, "no_clip", "Prevent clipping", "Turn everything down by as much as the bands boost, so loud songs are less likely to crackle.") },
            ];
            list.extend(own_sound(live));
            blocks.push(Block::Set(list));
        }
        "lyrics" => {
            let mut shown = vec![toggle("settings", settings, "lyrics", "Lyrics", "Show lyrics in Now playing")];
            let words = &extras["lyrics"];
            if words.is_object() {
                let near = |v: &Value, to: f64| v.as_f64().is_some_and(|v| (v - to).abs() < 0.001);
                let sizes = [0.6, 0.8, 1.0, 1.2, 1.4, 1.6, 1.8].map(|v| (format!("{:.0}%", v * 100.0), near(&words["scale"], v), json!({ "lyrics": { "scale": v } })));
                let mut times = vec![-3.0, -2.0, -1.5, -1.0, -0.5, -0.2, 0.0, 0.2, 0.5, 1.0, 1.5, 2.0, 3.0];
                let now = words["offset"].as_f64().unwrap_or(0.0);
                if !times.iter().any(|t| near(&words["offset"], *t)) {
                    times.push(now);
                    times.sort_by(f64::total_cmp);
                }
                let label = |s: f64| if s > 0.0 { format!("Later by {s} s") } else if s < 0.0 { format!("Earlier by {} s", -s) } else { "0 s".into() };
                shown.extend([
                    pick("Text size", "", "extras", sizes.into()),
                    pick("Timing for all songs", "", "extras", times.iter().map(|&s| (label(s), near(&words["offset"], s), json!({ "lyrics": { "offset": s } }))).collect()),
                ]);
                blocks.push(Block::Set(shown));
                head(&mut blocks, "Lyrics sources");
                let order: Vec<Value> = words["order"].as_array().into_iter().flatten().map(|s| json!({ "key": s["key"], "on": s["on"] })).collect();
                let save = |order: Vec<Value>| Act::Send { path: "extras", body: json!({ "lyrics": { "order": order } }), ask: None };
                let sources = words["order"].as_array().into_iter().flatten().enumerate().map(|(i, s)| {
                    let title = s["name"].as_str().unwrap_or_default();
                    let mut other = order.clone();
                    other[i]["on"] = json!(s["on"] != true);
                    let mut controls = vec![switch(title, s["on"] == true, save(other))];
                    if i > 0 {
                        let mut moved = order.clone();
                        moved.swap(i - 1, i);
                        controls.push((cell("button", "", "Up"), save(moved)));
                    }
                    row(title, s["sync"].as_str().unwrap_or_default(), controls)
                });
                let note = row("", "Tried in this order. Switch one off to skip it.", Vec::new());
                blocks.push(Block::Set(std::iter::once(note).chain(sources).collect()));
            } else {
                blocks.push(Block::Set(shown));
            }
        }
        "videos" => {
            let mut list = vec![toggle("playback", playback, "play_songs", "Play songs, not music videos", "An official music video plays as its song, the album recording, when YouTube Music has one: no intros, skits or video-only edits. Lists still show what they hold.")];
            if !settings.is_null() {
                list.push(toggle("settings", settings, "sponsorblock", "Skip non-music parts", "Jump over talking, skits and sponsor breaks in music videos, as marked by the SponsorBlock community. Album songs don't have any."));
            }
            blocks.push(Block::Set(list));
        }
        "content" => {
            head(&mut blocks, "Content");
            let mut restricted = toggle("libsettings", lib, "restricted", "Use YouTube's Restricted Mode", "Stricter: YouTube also leaves out whatever else it finds mature, not just explicit songs. Applies to pages loaded from now on.");
            restricted.off = lib["hide_explicit"] != true;
            blocks.push(Block::Set(vec![
                toggle("libsettings", lib, "hide_explicit", "Hide explicit songs", "Leave songs marked E out of lists, search, the queue and autoplay. Ones already playing finish."),
                restricted,
                toggle("libsettings", lib, "podcasts", "Show podcasts", "Podcast shows and episodes: on Home, in search results, and the ones you've saved in your library."),
            ]));
            head(&mut blocks, "Hidden artists");
            let mut hidden: Vec<&Value> = live.hidden.as_array().into_iter().flatten().collect();
            hidden.sort_by_key(|a| a["name"].as_str().unwrap_or_default().to_lowercase());
            let mut list: Vec<Item> = hidden.iter().map(|a| row(a["name"].as_str().unwrap_or_default(), "", vec![button("Show", "hide_artist", json!({ "ids": a["ids"], "on": false }), None)])).collect();
            if list.is_empty() {
                list.push(row("", "No artists are hidden. To hide one, use Hide artist on their page or in a song's menu.", Vec::new()));
            }
            blocks.push(Block::Set(list));
            if let Some(songs) = live.hidden_songs.as_array() {
                head(&mut blocks, "Hidden songs");
                let name = |s: &Value| s["title"].as_str().filter(|t| !t.is_empty()).or(s["id"].as_str()).unwrap_or_default().to_owned();
                let mut list: Vec<Item> = songs.iter().map(|s| row(&name(s), "", vec![button("Show", "hide_song", json!({ "id": s["id"], "on": false }), None)])).collect();
                list.sort_by_key(|i| i.title.to_lowercase());
                if list.is_empty() {
                    list.push(row("", "No songs are hidden. To hide one, use Hide song in its menu.", Vec::new()));
                }
                blocks.push(Block::Set(list));
            }
            head(&mut blocks, "Hidden on Home");
            let mut list: Vec<Item> = live.home_hidden.iter().map(|t| row(t, "", vec![(cell("button", "", "Show"), Act::ShowSection(t.clone()))])).collect();
            if list.is_empty() {
                list.push(row("", "Nothing is hidden. To hide a section on Home, use the ⋮ next to its title.", Vec::new()));
            }
            blocks.push(Block::Set(list));
            if !extras.is_null() {
                head(&mut blocks, "Song ratings");
                blocks.push(Block::Set(vec![
                    toggle("extras", extras, "skip_disliked", "Dislike skips to the next track", "Advance after YouTube Music confirms the dislike."),
                    toggle("extras", extras, "hide_dislike", "Hide the Dislike button", "In the player and Now playing"),
                ]));
            }
        }
        "connections" => {
            aeri_link(&mut blocks, get("link"));
            connections(&mut blocks, get("account"), get("outputs"), get("sources"), get("spotify"), extras);
        }
        "downloads" => {
            let format = if lib["format"] == "" { json!("aac") } else { lib["format"].clone() };
            let words = if lib["lyrics"] == "" { json!("synced") } else { lib["lyrics"].clone() };
            let mut opus = toggle("libsettings", lib, "opus_only", "Opus only", "With Opus, skip a song that has none instead of saving AAC");
            opus.off = format != "opus";
            let mut ogg = toggle("libsettings", lib, "opus_as_ogg", "Save Opus as .ogg", "The same sound under a name more players know. Songs downloaded already keep theirs.");
            ogg.off = format != "opus";
            let mut artist = toggle("libsettings", lib, "per_artist", "Put albums in a folder for their artist", "With the setting above on, an album's folder goes inside one named after its artist. Albums downloaded already stay where they are.");
            artist.off = lib["per_list"] != true;
            blocks.push(Block::Set(vec![
                toggle("libsettings", lib, "download_liked", "Download liked songs", "Songs you like are downloaded right away, and those liked before too; about 4 MB a song. Slow on a Pi 2 and fills the card."),
                toggle("libsettings", lib, "keep_playlists", "Keep downloaded playlists synced", "Downloading a playlist also turns on Keep downloaded, so songs added to it later are downloaded too."),
                choice("libsettings", &json!({ "format": format }), "format", "File format", &[(json!("aac"), "AAC (.m4a)"), (json!("opus"), "Opus"), (json!("mp3"), "MP3 (converting is very slow on a Pi 2)")]),
                opus,
                ogg,
                choice("libsettings", &json!({ "lyrics": words }), "lyrics", "Lyrics in the file", &[(json!("synced"), "Synced"), (json!("plain"), "Plain"), (json!("off"), "Off")]),
                toggle("libsettings", lib, "per_list", "Folder per album and playlist", ""),
                artist,
            ]));
        }
        "advanced" => {
            head(&mut blocks, "Storage");
            let used = extras["cache_used"].as_f64().unwrap_or(0.0) / 1_048_576.0;
            let sizes = extras["cache_sizes"].as_array().into_iter().flatten().map(|gb| (format!("{gb} GB"), extras["audio_cache_gb"] == *gb, json!({ "audio_cache_gb": gb }))).collect();
            blocks.push(Block::Set(vec![
                toggle("extras", extras, "audio_cache", "Keep played songs on disk", &format!("{used:.0} MB used. Writes to the SD card.")),
                pick("Size limit", "", "extras", sizes),
                row("Audio cache", "", vec![button("Clear audio cache", "extras", json!({ "clear_cache": true }), Some(["Clear the audio cache?", "Songs kept on disk load again when they play.", "Clear"]))]),
            ]));
            blocks.push(Block::Set(vec![toggle("extras", extras, "report_plays", "Add to YouTube Music history", "Songs played here appear in your account’s history")]));
            let dns = get("dns");
            if !dns.is_null() {
                head(&mut blocks, "Network");
                let hint = if dns["restart"] == true { "Saved. It starts with the player’s next start." } else { "Look up addresses over an encrypted connection. A custom address is typed on a phone or a computer." };
                let modes = [("system", "System"), ("cloudflare", "Cloudflare"), ("google", "Google")].map(|(mode, name)| (name.to_owned(), dns["mode"] == mode, json!({ "mode": mode })));
                let mut over = pick("DNS over HTTPS", hint, "dns", modes.into());
                if dns["mode"] == "custom" {
                    over.controls[0].0.title = "Custom".into();
                }
                blocks.push(Block::Set(vec![over]));
            }
        }
        _ => {
            let channels = get("account")["channels"].as_array().map_or(&[][..], Vec::as_slice);
            let own = channels.iter().find(|c| c["current"] == true);
            let title = own.and_then(|c| c["name"].as_str()).unwrap_or("YouTube Music");
            let text = if channels.is_empty() { format!("Not signed in. {}", sign_in_at(&live.address)) } else { "Signed in with Google. Your home feed, library and likes come from this account.".into() };
            let photo = if channels.is_empty() { String::new() } else { format!("account?n={}", live.photo) };
            let mut list = vec![Item { kind: Kind::Who, ..row(title, &text, vec![(Cell { round: true, ..cell("who", &photo, title) }, Act::Band)]) }];
            // Also with one, when the one in use isn't it.
            if channels.len() > 1 || channels.iter().any(|c| c["current"] != true) {
                let names = channels.iter().map(|c| (c["name"].as_str().unwrap_or_default().to_owned(), c["current"] == true, json!({ "page_id": c["page_id"] })));
                list.push(pick("Channel", "Your Google account and each YouTube channel it manages have their own library, likes, history and recommendations.", "channel", names.collect()));
            }
            blocks.push(Block::Set(list));
        }
    }
    Page { blocks, more: More::None, ..Default::default() }
}

/// The equalizer, speed and effects as they are now, for the playing song only.
fn own_sound(live: &Live) -> Option<Item> {
    let on = live.own_sound["on"].as_bool()?;
    let title = "Remember for this song";
    let item = row(title, &live.playing, vec![switch(title, on, Act::Send { path: "song_sound", body: json!({ "on": !on }), ask: None })]);
    Some(Item { off: live.playing.is_empty(), ..item })
}

/// What the chosen output is called while it isn't among the others.
fn missing_output(outputs: &Value) -> &'static str {
    if outputs["state"] == "unplugged" { "HDMI (unplugged)" } else { "Saved speaker (not found yet)" }
}

/// The places sound can go to, for a choice.
pub fn outputs_list(outputs: &Value) -> Vec<(String, bool, Value)> {
    let name = |o: &Value| {
        let name = o["name"].as_str().unwrap_or_default().to_owned();
        o["kind"].as_str().filter(|k| *k != "local").map_or(name.clone(), |k| format!("{name} ({k})"))
    };
    outputs["list"].as_array().into_iter().flatten().map(|o| (name(o), outputs["current"] == o["key"], json!({ "output": o["key"] }))).collect()
}

/// The Aeri phone app: its code is read off this screen.
fn aeri_link(blocks: &mut Vec<Block>, link: &Value) {
    if link.is_null() {
        return;
    }
    let on = link["on"] == true;
    blocks.push(Block::Label("Aeri Link".into()));
    let address: Vec<&str> = link["address"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    let at = if on && !address.is_empty() { format!(" This player: {}.", address.join(" or ")) } else { String::new() };
    let mut list = vec![row("Aeri Link", &format!("Control this Pi from the Aeri app on your phone, and move music between them.{at}"), vec![switch("Aeri Link", on, Act::Send { path: "link", body: json!({ "on": !on }), ask: None })])];
    if on {
        match link["code"].as_str() {
            Some(code) => {
                let spaced = code.chars().map(String::from).collect::<Vec<_>>().join(" ");
                list.push(Item { kind: Kind::Code, ..row(&spaced, "In the app, choose Pair a computer, then type this code.", vec![(cell("note", "", "The code works for a short while"), Act::Band)]) });
                list.push(row("Pairing", "", vec![button("Cancel", "link", json!({ "pair": false }), None)]));
            }
            None => list.push(row("Pair a phone", "The phone must be on the same Wi-Fi.", vec![button("Show code", "link", json!({ "pair": true }), None)])),
        }
        for phone in link["phones"].as_array().into_iter().flatten() {
            let name = phone["name"].as_str().unwrap_or_default();
            let question = format!("Forget {name}?");
            let hint = if phone["here"] == true { "Connected" } else { "Paired" };
            list.push(row(name, hint, vec![button("Forget", "link", json!({ "forget": phone["id"] }), Some([&question, "It has to be paired again to control this Pi.", "Forget"]))]));
        }
    }
    blocks.push(Block::Set(list));
}

/// Only how they are and a way to turn them off: connecting takes a key or a password, which
/// belongs on a phone or a computer.
fn connections(blocks: &mut Vec<Block>, account: &Value, outputs: &Value, sources: &Value, spotify: &Value, extras: &Value) {
    // A switch that asks first.
    let asked = |title: &str, hint: &str, path: &'static str, on: bool, body: Value| {
        let (question, yes) = if on { (format!("Turn off {title}?"), "Turn off") } else { (format!("Turn on {title}?"), "Turn on") };
        row(title, hint, vec![switch(title, on, Act::Send { path, body, ask: Some([question, String::new(), yes.into()]) })])
    };
    let mut list = Vec::new();
    if !outputs.is_null() {
        let on = outputs["remote"] == true;
        list.push(asked("Stream Deck", "Let a Stream Deck plugin control playback, on port 26540 of the Pi.", "outputs", on, json!({ "remote": !on })));
    }
    for (path, title) in [("lastfm", "Last.fm"), ("listenbrainz", "ListenBrainz")] {
        // A build without a key can't use Last.fm: no row for it.
        if path == "lastfm" && account["lastfm"].is_null() && account["lastfm_available"] != true {
            continue;
        }
        let user = account[path].as_str();
        let hint = user.map_or_else(|| "Not connected. Connect it on your phone or computer.".to_owned(), |u| format!("Sending what you play to {u}’s profile."));
        let question = format!("Disconnect {title}?");
        let off = user.map(|_| button("Disconnect", path, json!({ "disconnect": true }), Some([&question, "What you play is no longer sent there.", "Disconnect"])));
        list.push(row(title, &hint, off.into_iter().collect()));
    }
    let discord = &account["discord"];
    if !discord.is_null() {
        let user = discord["name"].as_str();
        let hint = discord["error"].as_str().map(str::to_owned).unwrap_or_else(|| user.map_or_else(|| "Not connected. Connect it on your phone or computer.".to_owned(), |u| format!("Connected as {u}.")));
        let off = user.map(|_| button("Disconnect", "discord", json!({ "disconnect": true }), Some(["Disconnect Discord?", "Your profile no longer shows what you play.", "Disconnect"])));
        list.push(row("Discord", &hint, off.into_iter().collect()));
        if user.is_some() {
            list.push(toggle("discord", discord, "presence", "Rich Presence", "Show the song on your profile, as “Listening to Music RasPi”"));
            list.push(toggle("discord", discord, "when_paused", "Show when paused", ""));
        }
    }
    blocks.push(Block::Set(list));
    let own: Vec<Item> = sources["sources"].as_array().into_iter().flatten().map(|s| {
        let on = s["enabled"] == true;
        asked(s["name"].as_str().unwrap_or_default(), s["host"].as_str().unwrap_or_default(), "sources", on, json!({ "id": s["id"], "enabled": !on }))
    }).collect();
    if !own.is_empty() {
        blocks.push(Block::Label("Audio sources".into()));
        blocks.push(Block::Set(own));
    }
    let who = &spotify["account"];
    if who.is_null() && extras.is_null() {
        return;
    }
    blocks.push(Block::Label("Import".into()));
    let mut list = Vec::new();
    if !who.is_null() {
        let (state, name) = (who["state"].as_str().unwrap_or_default(), who["name"].as_str().unwrap_or_default());
        let hint = match state {
            "in" if name.is_empty() => "Signed in to Spotify.".into(),
            "in" => format!("Signed in to Spotify as {name}."),
            "loading" => "Loading your Spotify library…".into(),
            "failed" => who["error"].as_str().unwrap_or_default().into(),
            _ => "Not signed in. Sign in on your phone or computer.".to_owned(),
        };
        let out = button("Sign out", "spotify/signout", json!({}), Some(["Sign out of Spotify?", "Signing in again needs a phone or computer.", "Sign out"]));
        list.push(row("Spotify account", &hint, if state == "in" { vec![out] } else { Vec::new() }));
    }
    if !extras.is_null() {
        let on = extras["sync_new"] == true;
        list.push(asked("Keep new transfers in sync", "New songs on Spotify are added here too", "extras", on, json!({ "sync_new": !on })));
    }
    for link in extras["sync"]["links"].as_array().into_iter().flatten() {
        let name = link["name"].as_str().unwrap_or_default();
        let hint = link["error"].as_str().map_or_else(|| if link["problem"] == true { "Needs your attention in the Spotify transfer, on your phone or computer.".into() } else { format!("{} songs", link["songs"]) }, str::to_owned);
        let question = format!("Stop syncing {name}?");
        list.push(row(name, &hint, vec![button("Stop syncing", "extras", json!({ "sync": { "key": link["key"], "do": "unlink" } }), Some([&question, "The songs already here stay.", "Stop syncing"]))]));
    }
    blocks.push(Block::Set(list));
}

/// `change` as the player will answer it, so that a switch moves at once. Its lists come whole.
pub fn merge(into: &mut Value, change: &Value) {
    let (Some(into), Some(change)) = (into.as_object_mut(), change.as_object()) else { return };
    for (key, new) in change {
        match into.get_mut(key) {
            Some(old) if old.is_object() && new.is_object() => merge(old, new),
            Some(old) if key == "order" => {
                // Told by key; the rest stays as it is known.
                let known = old.take();
                *old = new.as_array().into_iter().flatten().map(|o| {
                    let mut entry = known.as_array().into_iter().flatten().find(|k| k["key"] == o["key"]).cloned().unwrap_or_else(|| o.clone());
                    entry["on"] = o["on"].clone();
                    entry
                }).collect();
            }
            Some(old) => *old = new.clone(),
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_shows_before_the_player_answers() {
        let mut now = json!({ "a": true, "lyrics": { "scale": 1.0, "offset": 0.0, "order": [{ "key": "x", "name": "X", "sync": "Line synced", "on": true }, { "key": "y", "name": "Y", "on": true }] } });
        merge(&mut now, &json!({ "a": false, "other": 1 }));
        merge(&mut now, &json!({ "lyrics": { "scale": 1.2 } }));
        merge(&mut now, &json!({ "lyrics": { "order": [{ "key": "y", "on": false }, { "key": "x", "on": true }] } }));
        assert_eq!(now, json!({ "a": false, "lyrics": { "scale": 1.2, "offset": 0.0, "order": [{ "key": "y", "name": "Y", "on": false }, { "key": "x", "name": "X", "sync": "Line synced", "on": true }] } }));
    }

    #[test]
    fn a_jam_shows_what_its_place_in_it_allows() {
        let titles = |room: Value| -> Vec<String> {
            together(&room, "", "").blocks.iter().filter_map(|b| if let Block::Set(items) = b { Some(items) } else { None }).flatten().map(|i| i.title.clone()).collect()
        };
        assert_eq!(titles(json!({ "code": null })), ["Your name", "Host a jam", "Join with a code", "Join on your phone or computer"]);
        let host = titles(json!({ "code": "ABC234", "host": true, "adding": false, "members": [{ "name": "Pi", "you": true }] }));
        assert_eq!(host, ["A B C 2 3 4", "Guests can add songs", "Guests can control playback", "Queue order", "End the jam", "Pi (you)"]);
        assert!(titles(json!({ "code": "ABC234", "host": true, "adding": true })).contains(&"Songs per guest".to_owned()));
        assert_eq!(titles(json!({ "code": "ABC234", "host": false })), ["A B C 2 3 4", "Following the host", "Leave the jam"]);
    }

    #[test]
    fn the_curve_of_the_bands_goes_through_the_sliders() {
        // The height of the line at the middle of band `n`, in dB.
        let at = |path: &str, n: usize| 12.0 - path[1..].split('L').nth(n * 10).unwrap().split(' ').nth(1).unwrap().parse::<f64>().unwrap();
        assert!(at(&curve(&[0.0; 10]), 4).abs() < 0.01);
        let mut sliders = [0.0; 10];
        sliders[4] = 6.0;
        let path = curve(&sliders);
        assert!((at(&path, 4) - 6.0).abs() < 0.3 && at(&path, 0).abs() < 0.5, "{path}");
    }

    #[test]
    fn hdmi_that_was_pulled_out_says_so() {
        let outputs = json!({ "current": "hw:hdmi", "state": "unplugged", "error": "HDMI is unplugged.", "list": [{ "key": "", "kind": "local", "name": "Default output" }] });
        let prefs = Prefs::from([("settings", json!({})), ("outputs", outputs)]);
        let page = page("sound", &prefs, &Live::default());
        let item = page.blocks.iter().filter_map(|b| if let Block::Set(items) = b { Some(items) } else { None }).flatten().find(|i| i.title == "Play on").unwrap();
        assert_eq!((item.controls[0].0.title.as_str(), item.hint.as_str()), ("HDMI (unplugged)", "HDMI is unplugged."));
    }

    #[test]
    fn sliders_that_go_both_ways_fill_from_their_middle() {
        let from = |key, scale| slider("settings", &json!({}), key, "", "", scale).controls[0].0.from;
        assert_eq!((from("balance", Scale { lo: -100.0, hi: 100.0, step: 5.0 }), from("reverb", Scale { lo: 0.0, hi: 100.0, step: 5.0 })), (0.5, 0.0));
        assert!((from("speed", Scale { lo: 0.5, hi: 2.0, step: 0.05 }) - 1.0 / 3.0).abs() < 0.01);
        assert_eq!(from("crossfade_secs", Scale { lo: 1.0, hi: 12.0, step: 1.0 }), 0.0);
    }

    #[test]
    fn a_slider_gives_the_player_numbers_it_takes() {
        let speed = Scale { lo: 0.5, hi: 2.0, step: 0.05 };
        assert_eq!((speed.value(0.0), speed.value(1.0), speed.value(speed.at(1.1))), (0.5, 2.0, 1.1));
        let balance = Scale { lo: -100.0, hi: 100.0, step: 5.0 };
        assert_eq!(number(balance.value(0.512)).to_string(), "0");
        assert_eq!(number(balance.value(0.1)).to_string(), "-80");
        assert_eq!(number(BAND.value(BAND.at(-2.5))).to_string(), "-2.5");
    }

    #[test]
    fn bit_perfect_is_only_with_everything_off() {
        let mut settings = json!({ "crossfeed": 0, "mono": false, "balance": 0, "equalizer": false, "reverb": 0, "bass": 0, "normalize": false, "speed": 1.0, "pitch": 0, "eq": [3.0] });
        assert!(bit_perfect(&settings));
        settings["speed"] = json!(1.05);
        assert!(!bit_perfect(&settings));
    }

    #[test]
    fn a_connection_is_only_turned_off_and_only_after_a_question() {
        let mut blocks = Vec::new();
        let account = json!({ "listenbrainz": "me", "lastfm": null, "lastfm_available": true, "discord": { "name": null } });
        connections(&mut blocks, &account, &json!({ "remote": true }), &json!({ "sources": [{ "id": "a", "name": "A", "enabled": true }] }), &json!({ "account": { "state": "in" } }), &json!({ "sync": { "links": [{ "key": "k", "name": "L" }] } }));
        let items = || blocks.iter().filter_map(|b| if let Block::Set(items) = b { Some(items) } else { None }).flatten();
        assert!(items().flat_map(|i| &i.controls).all(|(_, act)| matches!(act, Act::Send { ask: Some(_), .. })));
        // Not connected: nothing to press.
        assert!(items().any(|i| i.title == "Last.fm" && i.controls.is_empty()));
        assert!(items().any(|i| i.title == "Discord" && i.controls.is_empty()));
    }
}
