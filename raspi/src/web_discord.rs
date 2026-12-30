//! What plays, on the listener's Discord profile. The desktop app hands that to the Discord
//! running beside it; a Pi has none, so it goes to Discord itself, as Aeri on a phone does. The
//! listener allows it with a code on discord.com, so no Discord password comes here.
//!
//! The card is a "headless session": Discord's own console integrations use them, but its
//! documentation doesn't list them, so this can stop working without notice. One lasts 20
//! minutes unless it's sent again.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use reqwest::StatusCode;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::Player;
use super::web_api::{read, write};
use crate::{model, proxy, unix_ms, vault};

/// Aeri's application, the one src/discord.rs uses. `YTM_DISCORD_ID` picks another.
const CLIENT_ID: &str = "1521756469433991299";
const API: &str = "https://discord.com/api/v10";
/// What the profile says is listened to.
const NAME: &str = "Music RasPi";
const VAULT: &str = "discord";
/// Sent again this often, well before Discord drops it.
const KEEP: Duration = Duration::from_secs(10 * 60);
/// Between two updates: Discord turns away more than about five in 20 seconds.
const SPACING: Duration = Duration::from_secs(5);

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    presence: bool,
    when_paused: bool,
}

impl Default for Saved {
    fn default() -> Self {
        Self { presence: true, when_paused: false }
    }
}

#[derive(Clone, Serialize, Deserialize)]
struct Account {
    access: String,
    refresh: String,
    name: String,
}

#[derive(Default)]
struct Link {
    saved: Saved,
    account: Option<Account>,
    /// The card's session at Discord.
    session: Option<String>,
    /// The code waiting to be typed at discord.com, until when, and which ask it is.
    code: Option<(String, String, Instant)>,
    asked: u64,
    error: Option<String>,
}

#[derive(Clone)]
pub struct Discord {
    dir: Arc<PathBuf>,
    link: Arc<Mutex<Link>>,
    card: Arc<tokio::sync::watch::Sender<Option<Value>>>,
}

enum Failed {
    /// Too many updates: try again after this long.
    Wait(Duration),
    Other(String),
}

fn client_id() -> String {
    std::env::var("YTM_DISCORD_ID").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| CLIENT_ID.to_owned())
}

/// The error without its address, and never with what was sent.
fn plain(e: reqwest::Error) -> String {
    format!("{:#}", anyhow::Error::from(e.without_url()))
}

async fn post_form(path: &str, form: &[(&str, &str)]) -> Result<(StatusCode, Value), String> {
    let response = proxy::http().post(format!("{API}{path}")).timeout(Duration::from_secs(20)).form(form).send().await.map_err(plain)?;
    let status = response.status();
    Ok((status, response.json().await.unwrap_or_default()))
}

fn text(v: &Value, key: &str) -> Option<String> {
    v[key].as_str().filter(|s| !s.is_empty()).map(str::to_owned)
}

impl Discord {
    pub fn load(dir: &Path) -> Self {
        let account = vault::get(VAULT, dir).and_then(|b| serde_json::from_slice(&b).ok());
        let link = Link { saved: read(&dir.join("web_discord.json")).unwrap_or_default(), account, ..Default::default() };
        Self { dir: Arc::new(dir.to_owned()), link: Arc::new(Mutex::new(link)), card: Arc::new(tokio::sync::watch::Sender::new(None)) }
    }

    fn link(&self) -> MutexGuard<'_, Link> {
        self.link.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn state(&self) -> Value {
        let link = self.link();
        let code = link.code.as_ref().filter(|(.., until)| *until > Instant::now());
        json!({
            "name": link.account.as_ref().map(|a| a.name.as_str()),
            "presence": link.saved.presence,
            "when_paused": link.saved.when_paused,
            "code": code.map(|(code, ..)| code),
            "url": code.map(|(_, url, _)| url),
            "error": link.error,
        })
    }

    /// The two switches; other keys are left alone.
    pub fn set(&self, body: &Value) {
        let mut link = self.link();
        let was = (link.saved.presence, link.saved.when_paused);
        link.saved.presence = body["presence"].as_bool().unwrap_or(was.0);
        link.saved.when_paused = body["when_paused"].as_bool().unwrap_or(was.1);
        if (link.saved.presence, link.saved.when_paused) != was {
            write(&self.dir.join("web_discord.json"), &link.saved);
        }
    }

    fn keep(&self, account: Account) {
        match serde_json::to_vec(&account).map_err(anyhow::Error::from).and_then(|b| vault::set(VAULT, &self.dir, &b)) {
            Ok(()) => {}
            Err(e) => log::warn!("discord: couldn't keep the sign-in: {e:#}"),
        }
        self.link().account = Some(account);
    }

    fn forget(&self) -> (Option<Account>, Option<String>) {
        vault::delete(VAULT, &self.dir);
        let mut link = self.link();
        link.code = None;
        link.asked += 1;
        link.error = None;
        (link.account.take(), link.session.take())
    }

    /// Asks Discord for a code, answers with it, and waits for it to be allowed behind that.
    pub async fn connect(&self) -> (u16, Value) {
        let id = client_id();
        let ask = post_form("/oauth2/device/authorize", &[("client_id", &id), ("scope", "openid sdk.social_layer_presence")]).await;
        let (code, url, device, every, lasts) = match ask {
            Ok((status, v)) if status.is_success() => match (text(&v, "user_code"), text(&v, "verification_uri_complete"), text(&v, "device_code")) {
                (Some(code), Some(url), Some(device)) if url.starts_with("https://discord.com/") => (code, url, device, v["interval"].as_u64().unwrap_or(5), v["expires_in"].as_u64().unwrap_or(300)),
                _ => return (502, json!({ "error": "Discord's answer made no sense. Try again later." })),
            },
            Ok((status, _)) => return (502, json!({ "error": format!("Discord turned the sign-in away ({status}).") })),
            Err(e) => return (502, json!({ "error": format!("Couldn't reach Discord: {e}") })),
        };
        let until = Instant::now() + Duration::from_secs(lasts);
        let ask = {
            let mut link = self.link();
            link.asked += 1;
            (link.code, link.error) = (Some((code, url, until)), None);
            link.asked
        };
        let waiting = self.clone();
        tokio::spawn(async move { waiting.allowed(ask, &id, &device, every, until).await });
        (200, self.state())
    }

    /// Waits until the code is allowed, turned down, too old, or another was asked for.
    async fn allowed(&self, ask: u64, id: &str, device: &str, every: u64, until: Instant) {
        let mut every = Duration::from_secs(every.clamp(1, 60));
        let end = loop {
            tokio::time::sleep(every).await;
            if self.link().asked != ask {
                return;
            }
            if Instant::now() > until {
                break Some("The code ran out. Press Connect for a new one.".to_owned());
            }
            let form = [("grant_type", "urn:ietf:params:oauth:grant-type:device_code"), ("client_id", id), ("device_code", device)];
            // A line that drops for a moment is asked again.
            let Ok((status, v)) = post_form("/oauth2/token", &form).await else { continue };
            if let (true, Some(access), Some(refresh)) = (status.is_success(), text(&v, "access_token"), text(&v, "refresh_token")) {
                let name = self.name_of(&access).await;
                if self.link().asked != ask {
                    return;
                }
                self.keep(Account { access, refresh, name });
                log::info!("discord: connected");
                break None;
            }
            match v["error"].as_str() {
                Some("authorization_pending") => {}
                Some("slow_down") => every += Duration::from_secs(5),
                Some("access_denied") => break Some("Discord wasn't allowed.".to_owned()),
                Some("expired_token") => break Some("The code ran out. Press Connect for a new one.".to_owned()),
                _ if status == StatusCode::TOO_MANY_REQUESTS || status.is_server_error() => every += Duration::from_secs(5),
                _ => break Some(format!("Discord turned the sign-in away ({status}).")),
            }
        };
        let mut link = self.link();
        if link.asked == ask {
            (link.code, link.error) = (None, end);
        }
        drop(link);
        // A song playing already shows at once.
        self.card.send_modify(|_| {});
    }

    async fn name_of(&self, access: &str) -> String {
        let ask = proxy::http().get(format!("{API}/oauth2/userinfo")).bearer_auth(access).timeout(Duration::from_secs(15)).send();
        let who: Value = match ask.await {
            Ok(r) => r.json().await.unwrap_or_default(),
            Err(_) => Value::Null,
        };
        text(&who, "preferred_username").or_else(|| text(&who, "nickname")).unwrap_or_else(|| "Discord".to_owned())
    }

    /// Signs out here at once, and at Discord behind it: the card goes, and the sign-in ends.
    pub fn disconnect(&self) -> impl Future<Output = ()> + Send + 'static {
        let (account, session) = self.forget();
        async move {
            let Some(account) = account else { return };
            drop_session(&account.access, session).await;
            let _ = post_form("/oauth2/token/revoke", &[("client_id", &client_id()), ("token", &account.refresh), ("token_type_hint", "refresh_token")]).await;
        }
    }

    /// Takes the card off the profile, as the player ends.
    pub async fn clear(&self) {
        let (account, session) = {
            let mut link = self.link();
            (link.account.clone(), link.session.take())
        };
        if let Some(account) = account {
            drop_session(&account.access, session).await;
        }
    }

    /// Keeps the profile at the newest card, for as long as the player runs.
    pub async fn run(self) {
        let mut cards = self.card.subscribe();
        loop {
            // Nothing new for a while: the one shown is sent again, or it would go.
            if let Ok(Err(_)) = tokio::time::timeout(KEEP, cards.changed()).await {
                return;
            }
            loop {
                let card = cards.borrow_and_update().clone();
                match self.show(card).await {
                    Ok(()) => break,
                    Err(Failed::Wait(time)) => tokio::time::sleep(time).await,
                    Err(Failed::Other(e)) => {
                        log::warn!("discord: {e}");
                        self.link().error = Some(e);
                        break;
                    }
                }
            }
            tokio::time::sleep(SPACING).await;
        }
    }

    async fn show(&self, card: Option<Value>) -> Result<(), Failed> {
        let Some(card) = card else {
            self.clear().await;
            return Ok(());
        };
        // A sign-in that has run out is renewed, and a session Discord dropped made anew, once each.
        let (mut renewed, mut anew) = (false, false);
        loop {
            let (access, session) = {
                let link = self.link();
                let Some(account) = &link.account else { return Ok(()) };
                (account.access.clone(), link.session.clone())
            };
            let mut body = json!({ "activities": [&card] });
            if let Some(token) = &session {
                body["token"] = json!(token);
            }
            let ask = proxy::http().post(format!("{API}/users/@me/headless-sessions")).bearer_auth(&access).timeout(Duration::from_secs(20)).json(&body).send();
            let response = ask.await.map_err(|e| Failed::Other(format!("Couldn't reach Discord: {}", plain(e))))?;
            let status = response.status();
            let answer: Value = response.json().await.unwrap_or_default();
            match status {
                s if s.is_success() => {
                    let mut link = self.link();
                    // Signed out meanwhile: the sign-in is ended, and this goes by itself.
                    if link.account.is_some() {
                        link.session = text(&answer, "token");
                        link.error = None;
                    }
                    return Ok(());
                }
                StatusCode::TOO_MANY_REQUESTS => return Err(Failed::Wait(Duration::from_secs_f64(answer["retry_after"].as_f64().unwrap_or(10.0).clamp(1.0, 600.0)))),
                StatusCode::UNAUTHORIZED if !renewed => {
                    renewed = true;
                    self.renew().await.map_err(Failed::Other)?;
                }
                s if s.is_client_error() && session.is_some() && !anew => {
                    anew = true;
                    self.link().session = None;
                }
                s => return Err(Failed::Other(format!("Discord didn't take the song ({s}: {})", answer["message"].as_str().unwrap_or("no reason given")))),
            }
        }
    }

    async fn renew(&self) -> Result<(), String> {
        let Some(account) = self.link().account.clone() else { return Ok(()) };
        let (status, v) = post_form("/oauth2/token", &[("grant_type", "refresh_token"), ("client_id", &client_id()), ("refresh_token", &account.refresh)]).await.map_err(|e| format!("Couldn't reach Discord: {e}"))?;
        // Signed out, or in as another, while Discord answered.
        if self.link().account.as_ref().is_none_or(|a| a.refresh != account.refresh) {
            return Ok(());
        }
        match (status.is_success(), text(&v, "access_token")) {
            (true, Some(access)) => {
                self.keep(Account { access, refresh: text(&v, "refresh_token").unwrap_or(account.refresh), name: account.name });
                Ok(())
            }
            _ if status == StatusCode::BAD_REQUEST || status == StatusCode::UNAUTHORIZED => {
                self.forget();
                Err("Discord ended the sign-in. Connect it again.".to_owned())
            }
            _ => Err(format!("Discord didn't renew the sign-in ({status}).")),
        }
    }
}

async fn drop_session(access: &str, session: Option<String>) {
    let Some(session) = session else { return };
    let ask = proxy::http().post(format!("{API}/users/@me/headless-sessions/delete")).bearer_auth(access).timeout(Duration::from_secs(10)).json(&json!({ "token": session })).send();
    if let Err(e) = ask.await {
        log::info!("discord: the card stays until it runs out: {}", plain(e));
    }
}

/// Discord takes 2 to 128 characters.
fn field(s: &str) -> String {
    let mut out: String = s.chars().take(128).collect();
    while out.chars().count() < 2 {
        out.push('\u{2800}');
    }
    out
}

/// The card for `t`. `times`: when it started and ends, in Unix ms; none while paused.
fn card(t: &model::Track, times: Option<(u64, Option<u64>)>) -> Value {
    let mut card = json!({
        "application_id": client_id(),
        "platform": "desktop",
        "name": NAME,
        "type": 2,
        // The member list shows the song's title.
        "status_display_type": 2,
        "details": field(&t.title),
    });
    let artist = t.artist_line();
    if !artist.trim().is_empty() {
        card["state"] = json!(field(&artist));
    }
    // A file of My files has no page there, and its cover is only on this Pi.
    if !t.id.starts_with("local-") {
        card["details_url"] = json!(format!("https://music.youtube.com/watch?v={}", t.id));
    }
    if let Some(art) = model::pick(&t.thumbs, 226).map(|u| model::sized(u, 512)).filter(|u| u.starts_with("https://") && u.len() <= 256) {
        card["assets"] = json!({ "large_image": art });
        if let Some(album) = &t.album {
            card["assets"]["large_text"] = json!(field(&album.name));
        }
    }
    if let Some((start, end)) = times {
        card["timestamps"] = json!({ "start": start });
        if let Some(end) = end {
            card["timestamps"]["end"] = json!(end);
        }
    }
    card
}

/// Whether Discord already shows `b`: the clock runs on while a song plays, so only a jump is news.
fn same(a: &Option<Value>, b: &Option<Value>) -> bool {
    let (Some(a), Some(b)) = (a, b) else { return a.is_none() && b.is_none() };
    let near = |key: &str| match (a["timestamps"][key].as_u64(), b["timestamps"][key].as_u64()) {
        (Some(x), Some(y)) => x.abs_diff(y) < 3000,
        (x, y) => x == y,
    };
    let rest = |v: &Value| {
        let mut v = v.clone();
        v["timestamps"] = Value::Null;
        v
    };
    near("start") && near("end") && rest(a) == rest(b)
}

impl Player {
    /// Tells Discord what plays when that changed. Runs after every event, at least twice a second.
    pub(super) fn discord_tick(&mut self) {
        let (on, when_paused) = {
            let link = self.discord.link();
            (link.saved.presence && link.account.is_some(), link.saved.when_paused)
        };
        // The song on its way shows once it's heard; until then the one before stays.
        if on && self.loading && !self.ended {
            return;
        }
        let shown = on && !self.ended && (!self.paused || when_paused);
        let next = self.playing_track().filter(|_| shown).map(|t| {
            let speed = f64::from(self.settings.speed).max(0.1);
            let real = |ms: u128| (ms as f64 / speed) as u64;
            let length = self.audio.status.duration().filter(|l| !l.is_zero() && !self.audio.status.is_live(self.generation));
            let start = unix_ms().saturating_sub(real(self.position().as_millis()));
            card(t, (!self.paused).then(|| (start, length.map(|l| start + real(l.as_millis())))))
        });
        if !same(&self.discord.card.borrow(), &next) {
            self.discord.card.send_replace(next);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(id: &str) -> model::Track {
        model::Track { id: id.into(), title: "A".into(), ..Default::default() }
    }

    #[test]
    fn a_card_has_what_discord_takes() {
        let c = card(&track("dQw4w9WgXcQ"), Some((1000, Some(201_000))));
        assert_eq!((c["type"].as_u64(), c["name"].as_str(), c["platform"].as_str()), (Some(2), Some(NAME), Some("desktop")));
        // Too short a title is filled up, and what isn't known is left out.
        assert_eq!(c["details"].as_str().unwrap().chars().count(), 2);
        assert!(c.get("state").is_none() && c.get("assets").is_none());
        assert_eq!(c["timestamps"], json!({ "start": 1000, "end": 201_000 }));
        assert!(card(&track("local-3"), None).get("details_url").is_none());
        assert_eq!(field(&"x".repeat(200)).len(), 128);
    }

    #[test]
    fn only_a_jump_or_another_song_is_sent() {
        let at = |start: u64| Some(card(&track("a"), Some((start, Some(start + 200_000)))));
        assert!(same(&at(10_000), &at(11_000)));
        assert!(!same(&at(10_000), &at(40_000)));
        assert!(!same(&at(10_000), &Some(card(&track("b"), Some((10_000, Some(210_000)))))));
        // Paused, a card has no times.
        assert!(!same(&at(10_000), &Some(card(&track("a"), None))));
        assert!(same(&None, &None) && !same(&None, &at(1)));
    }
}
