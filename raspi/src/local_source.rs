//! Your own music files as a source (the protocol of src/sources.rs), served on this
//! machine only. Put FLAC files in `~/hires` (or set `AERI_LOCAL_MUSIC` to other folders,
//! separated like PATH): the source adds itself to the list, once. FLAC only.

use std::io::{Read as _, Seek as _, SeekFrom};
use std::path::PathBuf;

use lofty::prelude::*;
use serde_json::{Value, json};
use tiny_http::{Header, Response, Server, StatusCode};

/// What the dashboard's My files page lists, once the folders are indexed.
static LIBRARY: std::sync::OnceLock<Value> = std::sync::OnceLock::new();

/// Where each song's file is, by its id.
static PATHS: std::sync::OnceLock<Vec<PathBuf>> = std::sync::OnceLock::new();

/// The cover of the album the song `id` is on: a picture in its folder, else the one in the file.
pub fn cover(id: &str) -> Option<(Vec<u8>, &'static str)> {
    let path = PATHS.get()?.get(id.parse::<usize>().ok()?)?;
    for name in ["cover.jpg", "folder.jpg", "cover.png", "folder.png"] {
        if let Ok(bytes) = std::fs::read(path.parent()?.join(name)) {
            return Some((bytes, if name.ends_with("png") { "image/png" } else { "image/jpeg" }));
        }
    }
    let file = lofty::probe::Probe::open(path).ok()?.options(lofty::config::ParseOptions::new().read_properties(false)).read().ok()?;
    let picture = file.primary_tag().or_else(|| file.first_tag())?.pictures().first()?.clone();
    let mime = if picture.mime_type() == Some(&lofty::picture::MimeType::Png) { "image/png" } else { "image/jpeg" };
    Some((picture.into_data(), mime))
}

/// Where the file of song `id` ("local-12") is, for the direct output (audio/direct.rs).
pub fn path(id: &str) -> Option<PathBuf> {
    PATHS.get()?.get(id.strip_prefix("local-")?.parse::<usize>().ok()?).cloned()
}

pub fn library() -> Value {
    LIBRARY.get().cloned().unwrap_or_else(|| json!({ "tracks": [] }))
}

/// The songs of the album folder that file `id` ("local-12") is in, as the player's own
/// tracks (their ids are "local-N", which are never YouTube's), and where `id` is among them.
/// They hold the file's own length, so the source takes them as the very file.
pub fn album_of(id: &str) -> Option<(Vec<crate::model::Track>, usize)> {
    use crate::model::{Link, Thumb, Track};
    let n: usize = id.strip_prefix("local-")?.parse().ok()?;
    let (paths, rows) = (PATHS.get()?, LIBRARY.get()?["tracks"].as_array()?);
    let dir = paths.get(n)?.parent()?;
    let same: Vec<usize> = (0..paths.len()).filter(|&i| paths[i].parent() == Some(dir)).collect();
    let at = same.iter().position(|&i| i == n)?;
    let link = |name: &str| Link { name: name.to_owned(), id: None };
    let tracks = same
        .iter()
        .map(|&i| {
            let row = &rows[i];
            let text = |k: &str| row[k].as_str().unwrap_or_default().to_owned();
            let artists = text("artist").split(';').map(|a| a.trim().trim_start_matches('.').to_owned()).filter(|a| !a.is_empty()).collect::<Vec<_>>();
            Track {
                id: format!("local-{i}"),
                title: text("title"),
                artists: artists.iter().map(|a| link(a)).collect(),
                album: Some(link(&text("album"))),
                duration: text("duration").parse().ok(),
                thumbs: vec![Thumb { url: format!("local-{i}"), width: 226, height: 226 }],
                ..Default::default()
            }
        })
        .collect();
    Some((tracks, at))
}

struct Track {
    path: PathBuf,
    rate: u32,
    depth: u8,
    info: Value,
}

fn scan(dir: &std::path::Path, out: &mut Vec<Track>) {
    let Ok(read) = std::fs::read_dir(dir) else { return };
    let mut entries: Vec<_> = read.flatten().map(|e| e.path()).collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            scan(&path, out);
        } else if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("flac")) {
            // One bad file must not hide the rest.
            match tracks_of(&path, out.len()) {
                Some(t) => out.push(t),
                None => log::warn!("local source: can't read {}", path.display()),
            }
        }
    }
}

fn tracks_of(path: &std::path::Path, id: usize) -> Option<Track> {
    let opts = lofty::config::ParseOptions::new().read_cover_art(false);
    let file = lofty::probe::Probe::open(path).ok()?.options(opts).read().ok()?;
    let (props, tag) = (file.properties(), file.primary_tag().or_else(|| file.first_tag()));
    let text = |v: Option<std::borrow::Cow<str>>| v.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty());
    // Albums are folders named "Artist - Album" here, so that fills what a file's tags leave out.
    let folder = path.parent()?.file_name()?.to_string_lossy().into_owned();
    let (folder_artist, folder_album) = folder.split_once(" - ").map_or((String::new(), folder.clone()), |(a, b)| (a.to_owned(), b.to_owned()));
    let title = tag.and_then(|t| text(t.title())).unwrap_or_else(|| path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default());
    Some(Track {
        path: path.to_owned(),
        rate: props.sample_rate()?,
        depth: props.bit_depth().unwrap_or(16),
        info: json!({
            "id": id.to_string(),
            "title": title,
            "artist": tag.and_then(|t| text(t.artist())).unwrap_or(folder_artist),
            "album": tag.and_then(|t| text(t.album())).unwrap_or(folder_album),
            "duration": props.duration().as_secs().to_string(),
            "format": "FLAC",
        }),
    })
}

/// `bytes=a-b`, `bytes=a-` or `bytes=-n` of a file of `size` bytes, as first and last byte.
fn range(header: &str, size: u64) -> Option<(u64, u64)> {
    let (a, b) = header.strip_prefix("bytes=")?.split_once('-')?;
    let (first, last) = match (a.parse::<u64>().ok(), b.parse::<u64>().ok()) {
        (Some(a), Some(b)) => (a, b.min(size.saturating_sub(1))),
        (Some(a), None) => (a, size.saturating_sub(1)),
        (None, Some(n)) if n > 0 => (size.saturating_sub(n), size.saturating_sub(1)),
        _ => return None,
    };
    (first <= last && last < size).then_some((first, last))
}

fn header(name: &str, value: &str) -> Header {
    Header::from_bytes(name, value).expect("static header")
}

/// The folders to serve: `AERI_LOCAL_MUSIC` (separated like PATH) if set, else `~/hires`.
fn folders() -> Option<std::ffi::OsString> {
    std::env::var_os("AERI_LOCAL_MUSIC").or_else(|| {
        let home = std::path::Path::new(&std::env::var_os("HOME")?).join("hires");
        home.is_dir().then(|| home.into_os_string())
    })
}

/// Put this source on the user's list, once: removing it from the dashboard is then kept.
fn register(port: u16) {
    let dir = crate::data_dir();
    let flag = dir.join("local_source_registered");
    if flag.exists() {
        return;
    }
    let url = format!("http://127.0.0.1:{port}");
    let mut list = crate::sources::current().to_vec();
    if !list.iter().any(|s| s.url == url) {
        list.push(crate::sources::UserSource { url, name: "My FLAC files".into(), id: "local-flac".into(), enabled: true, allow_downloads: false });
        if let Err(e) = crate::sources::save(&dir, &list) {
            return log::warn!("local source: can't add it to the list: {e:#}");
        }
    }
    let _ = std::fs::write(flag, "");
}

/// Index the music folders (`folders`) and serve them, on `AERI_LOCAL_PORT` (8770).
pub fn start() {
    let Some(folders) = folders() else { return };
    let port: u16 = std::env::var("AERI_LOCAL_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(8770);
    let server = match Server::http(("127.0.0.1", port)) {
        Ok(s) => s,
        Err(e) => return log::warn!("local source: can't listen on port {port}: {e}"),
    };
    register(port);
    let _ = std::thread::Builder::new().name("local-source".into()).spawn(move || {
        let mut tracks = Vec::new();
        for dir in std::env::split_paths(&folders) {
            scan(&dir, &mut tracks);
        }
        let rows: Vec<Value> = tracks.iter().map(|t| { let mut r = t.info.clone(); r["quality"] = json!(format!("FLAC {}-bit/{} kHz", t.depth, f64::from(t.rate) / 1000.0)); r }).collect();
        let _ = PATHS.set(tracks.iter().map(|t| t.path.clone()).collect());
        let _ = LIBRARY.set(json!({ "tracks": rows }));
        log::info!("local source: {} FLAC files on port {port}", tracks.len());
        for request in server.incoming_requests() {
            serve(request, &tracks, port);
        }
    });
}

fn serve(request: tiny_http::Request, tracks: &[Track], port: u16) {
    let Ok(url) = url::Url::parse(&format!("http://x{}", request.url())) else { return drop(request.respond(Response::empty(400))) };
    let json_reply = |request: tiny_http::Request, code: u16, body: Value| {
        let _ = request.respond(Response::from_string(body.to_string()).with_status_code(code).with_header(header("Content-Type", "application/json")));
    };
    let by_id = |id: &str| id.parse::<usize>().ok().and_then(|i| tracks.get(i));
    let path = url.path();
    if path == "/manifest.json" {
        json_reply(request, 200, json!({ "id": "local-flac", "name": "My FLAC files", "version": "1", "resources": ["search", "stream"], "settings": [], "allowDownloads": 1 }));
    } else if path == "/search" {
        let q = url.query_pairs().find(|(k, _)| k == "q").map(|(_, v)| v.to_lowercase()).unwrap_or_default();
        let words: Vec<&str> = q.split_whitespace().collect();
        let found: Vec<&Value> = tracks
            .iter()
            .filter(|t| !words.is_empty() && {
                let all = ["title", "artist", "album"].map(|k| t.info[k].as_str().unwrap_or_default()).join(" ").to_lowercase();
                words.iter().all(|w| all.contains(w))
            })
            .take(30)
            .map(|t| &t.info)
            .collect();
        json_reply(request, 200, json!({ "tracks": found }));
    } else if let Some(t) = path.strip_prefix("/stream/").and_then(by_id) {
        let id = t.info["id"].as_str().unwrap_or_default();
        json_reply(request, 200, json!({ "url": format!("http://127.0.0.1:{port}/file/{id}"), "codec": "flac", "container": "flac", "manifest": "none", "encrypted": false, "sampleRate": t.rate.to_string(), "bitDepth": t.depth, "bitrate": 0, "expiresAt": 0, "error": "" }));
    } else if let Some(t) = path.strip_prefix("/file/").and_then(by_id) {
        let _ = send_file(request, &t.path);
    } else {
        let _ = request.respond(Response::empty(404));
    }
}

fn send_file(request: tiny_http::Request, path: &std::path::Path) -> std::io::Result<()> {
    let mut file = std::fs::File::open(path)?;
    let size = file.metadata()?.len();
    let asked = request.headers().iter().find(|h| h.field.equiv("Range")).map(|h| h.value.as_str().to_owned());
    let (first, last, code) = match asked.as_deref().map(|r| range(r, size)) {
        Some(Some((a, b))) => (a, b, 206),
        Some(None) => return request.respond(Response::empty(416).with_header(header("Content-Range", &format!("bytes */{size}")))),
        None => (0, size.saturating_sub(1), 200),
    };
    file.seek(SeekFrom::Start(first))?;
    let len = if size == 0 { 0 } else { last - first + 1 };
    let mut headers = vec![header("Content-Type", "audio/flac"), header("Accept-Ranges", "bytes")];
    if code == 206 {
        headers.push(header("Content-Range", &format!("bytes {first}-{last}/{size}")));
    }
    request.respond(Response::new(StatusCode(code), headers, file.take(len), Some(len as usize), None))
}

#[cfg(test)]
mod tests {
    use super::range;

    #[test]
    fn ranges() {
        assert_eq!(range("bytes=0-3", 100), Some((0, 3)));
        assert_eq!(range("bytes=90-", 100), Some((90, 99)));
        assert_eq!(range("bytes=-10", 100), Some((90, 99)));
        assert_eq!(range("bytes=50-500", 100), Some((50, 99)));
        assert_eq!(range("bytes=100-", 100), None);
        assert_eq!(range("lines=0-1", 100), None);
    }
}
