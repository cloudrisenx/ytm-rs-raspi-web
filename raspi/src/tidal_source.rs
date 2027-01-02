//! Your own Tidal subscription as a source (the protocol of src/sources.rs), served on this
//! machine only: `AERI_TIDAL_PORT` (8771). Signed in from the dashboard with a device code.
//! Only whole, unencrypted FLAC is handed on; anything else comes from YouTube Music.

use std::sync::Mutex;
use std::time::Duration;

use serde_json::{Value, json};
use tidlers::TidalClient;
use tidlers::auth::TidalAuth;
use tidlers::client::models::playback::AudioQuality;
use tidlers::client::models::search::config::{SearchConfig, SearchType};
use tidlers::client::models::track::playback::ParsedTrackManifest;
use tiny_http::{Header, Response, Server};
use tokio::runtime::Handle;

/// The saved sign-in's name in the vault (a file only this user reads, on a Pi).
const SECRET: &str = "tidal session";
/// How long Tidal has to answer before the song goes to the next source.
const ANSWER: Duration = Duration::from_secs(8);

static CLIENT: tokio::sync::Mutex<Option<TidalClient>> = tokio::sync::Mutex::const_new(None);
static LOGIN: Mutex<Login> = Mutex::new(Login { signed_in: false, link: None, error: None, attempt: 0 });

struct Login {
    signed_in: bool,
    /// The page to approve on and its code, while one is waited for.
    link: Option<(String, String)>,
    error: Option<String>,
    /// Signing in again or out makes the earlier wait count for nothing.
    attempt: u32,
}

fn login_state() -> std::sync::MutexGuard<'static, Login> {
    LOGIN.lock().unwrap_or_else(|e| e.into_inner())
}

fn port() -> u16 {
    std::env::var("AERI_TIDAL_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(8771)
}

/// What the dashboard shows. Never the account's name: it's often the email address.
pub fn status() -> Value {
    let state = login_state();
    let (url, code) = state.link.clone().unzip();
    json!({ "signedIn": state.signed_in, "url": url, "code": code, "error": state.error })
}

fn save(client: &TidalClient) {
    if let Err(e) = crate::vault::set(SECRET, &crate::data_dir(), client.get_json().as_bytes()) {
        log::warn!("tidal: can't save the sign-in: {e:#}");
    }
}

/// On the list of sources after a sign-in, off it after a sign-out.
fn list(listed: bool) {
    let url = format!("http://127.0.0.1:{}", port());
    let mut list = crate::sources::current().to_vec();
    let had = list.len();
    list.retain(|s| s.id != "tidal");
    if listed {
        list.push(crate::sources::UserSource { url, name: "Tidal".into(), id: "tidal".into(), enabled: true, allow_downloads: false });
    } else if list.len() == had {
        return;
    }
    if let Err(e) = crate::sources::save(&crate::data_dir(), &list) {
        log::warn!("tidal: can't change the list of sources: {e:#}");
    }
}

/// Asks Tidal for a link to approve on, and waits for the approval on its own.
pub async fn sign_in() -> Result<(), String> {
    let mut client = TidalClient::new(&TidalAuth::with_oauth());
    let link = tokio::time::timeout(ANSWER, client.get_oauth_link()).await.map_err(|_| "Tidal didn't answer.".to_owned())?.map_err(|e| format!("Tidal: {e}"))?;
    let url = format!("https://{}", link.verification_uri_complete.trim_start_matches("https://"));
    let attempt = {
        let mut state = login_state();
        state.attempt += 1;
        (state.link, state.error) = (Some((url, link.user_code.clone())), None);
        state.attempt
    };
    tokio::spawn(async move {
        let waited = client.wait_for_oauth(&link.device_code, link.expires_in, link.interval, None).await;
        let done = match waited {
            Ok(_) => client.refresh_user_info().await.map(drop),
            Err(e) => Err(e),
        };
        // Held across the check, so a sign-out can't slip in between it and the save.
        let mut slot = CLIENT.lock().await;
        if login_state().attempt != attempt {
            return;
        }
        match done {
            Ok(()) => {
                client.set_audio_quality(AudioQuality::Lossless);
                save(&client);
                *slot = Some(client);
                list(true);
                let mut state = login_state();
                (state.signed_in, state.link) = (true, None);
            }
            Err(e) => {
                log::warn!("tidal: sign-in failed: {e}");
                let mut state = login_state();
                (state.link, state.error) = (None, Some("Tidal didn't confirm the sign-in. Try again.".to_owned()));
            }
        }
    });
    Ok(())
}

pub async fn sign_out() {
    let mut slot = CLIENT.lock().await;
    {
        let mut state = login_state();
        state.attempt += 1;
        (state.signed_in, state.link, state.error) = (false, None, None);
    }
    *slot = None;
    crate::vault::delete(SECRET, &crate::data_dir());
    list(false);
}

/// Loads the saved sign-in and serves the source on `runtime`.
pub fn start(runtime: Handle) {
    let saved = crate::vault::get(SECRET, &crate::data_dir()).and_then(|b| TidalClient::from_json(std::str::from_utf8(&b).ok()?).ok());
    if let Some(mut client) = saved {
        client.set_audio_quality(AudioQuality::Lossless);
        login_state().signed_in = true;
        if let Ok(mut slot) = CLIENT.try_lock() {
            *slot = Some(client);
        }
    }
    let port = port();
    let server = match Server::http(("127.0.0.1", port)) {
        Ok(s) => s,
        Err(e) => return log::warn!("tidal: can't listen on port {port}: {e}"),
    };
    let _ = std::thread::Builder::new().name("tidal-source".into()).spawn(move || {
        for request in server.incoming_requests() {
            runtime.block_on(serve(request));
        }
    });
}

async fn serve(request: tiny_http::Request) {
    let Ok(url) = url::Url::parse(&format!("http://x{}", request.url())) else { return drop(request.respond(Response::empty(400))) };
    let path = url.path();
    let (code, body) = if path == "/manifest.json" {
        (200, json!({ "id": "tidal", "name": "Tidal", "version": "1", "resources": ["search", "stream"], "settings": [], "allowDownloads": 0 }))
    } else if path == "/search" {
        let q = url.query_pairs().find(|(k, _)| k == "q").map(|(_, v)| v.into_owned()).unwrap_or_default();
        match tokio::time::timeout(ANSWER, search(q)).await {
            Ok(Ok(tracks)) => (200, json!({ "tracks": tracks })),
            Ok(Err(e)) => (502, json!({ "error": e })),
            Err(_) => (504, json!({ "error": "Tidal didn't answer." })),
        }
    } else if let Some(id) = path.strip_prefix("/stream/").filter(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit())) {
        match tokio::time::timeout(ANSWER, stream(id.to_owned())).await {
            Ok(Ok(found)) => (200, found),
            Ok(Err(e)) => (200, json!({ "error": e })),
            Err(_) => (504, json!({ "error": "Tidal didn't answer." })),
        }
    } else {
        (404, json!({}))
    };
    let json_type = Header::from_bytes("Content-Type", "application/json").expect("a fixed header");
    let _ = request.respond(Response::from_string(body.to_string()).with_status_code(code).with_header(json_type));
}

/// The signed-in client, its token still good.
async fn client() -> Result<tokio::sync::MappedMutexGuard<'static, TidalClient>, String> {
    let mut slot = CLIENT.lock().await;
    let client = slot.as_mut().ok_or("Not signed in to Tidal.")?;
    match client.refresh_access_token(false).await {
        Ok(true) => save(client),
        Ok(false) => {}
        Err(e) => {
            log::warn!("tidal: can't renew the sign-in: {e}");
            return Err("Tidal sign-in expired.".to_owned());
        }
    }
    tokio::sync::MutexGuard::try_map(slot, Option::as_mut).map_err(|_| "Not signed in to Tidal.".to_owned())
}

async fn search(query: String) -> Result<Vec<Value>, String> {
    let config = SearchConfig { query, types: vec![SearchType::Tracks], limit: 10, include_user_playlists: false, ..Default::default() };
    let found = client().await?.search(config).await.map_err(|e| {
        log::warn!("tidal: search failed: {e}");
        "Tidal search failed.".to_owned()
    })?;
    Ok(found.tracks.map(|t| t.items).unwrap_or_default().into_iter().map(|t| {
        let artists: Vec<String> = t.artists.into_iter().filter_map(|a| a.name).collect();
        json!({ "id": t.id.to_string(), "title": titled(t.title, t.version), "artist": artists.join(", "), "duration": t.duration.to_string(), "format": "FLAC" })
    }).collect())
}

/// Tidal keeps "Radio Edit" and the like apart from the title; YouTube Music doesn't, and a
/// song is told by its title.
fn titled(title: String, version: Option<String>) -> String {
    match version.filter(|v| !v.trim().is_empty()) {
        Some(version) => format!("{title} ({})", version.trim()),
        None => title,
    }
}

/// Only the whole song, as one FLAC file nothing protects. Never a preview, never DRM.
fn playable(presentation: &str, codecs: &str, encryption: &str) -> bool {
    presentation == "FULL" && codecs.eq_ignore_ascii_case("flac") && encryption == "NONE"
}

async fn stream(id: String) -> Result<Value, String> {
    let info = client().await?.get_track_postpaywall_playback_info(id, None).await.map_err(|e| {
        log::warn!("tidal: no stream: {e}");
        "Tidal gave no stream.".to_owned()
    })?;
    let Some(ParsedTrackManifest::Json(manifest)) = &info.manifest_parsed else { return Err("Not a single file.".to_owned()) };
    if !playable(&info.asset_presentation, &manifest.codecs, &manifest.encryption_type) {
        return Err("Not a whole, open FLAC file.".to_owned());
    }
    let url = manifest.urls.first().ok_or("No address.")?;
    Ok(json!({ "url": url, "codec": "flac", "container": "flac", "manifest": "none", "encrypted": false, "sampleRate": info.sample_rate, "bitDepth": info.bit_depth, "expiresAt": 0 }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_whole_open_flac_is_played() {
        assert!(playable("FULL", "flac", "NONE"));
        assert!(!playable("PREVIEW", "flac", "NONE"));
        assert!(!playable("FULL", "mp4a.40.2", "NONE"));
        assert!(!playable("FULL", "flac", "OLD_AES"));
        assert_eq!(titled("Song".into(), Some("Radio Edit".into())), "Song (Radio Edit)");
        assert_eq!(titled("Song".into(), Some(" ".into())), "Song");
    }
}
