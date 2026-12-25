//! Your own music files as a source (the protocol of src/sources.rs), served on this
//! machine only. Put FLAC files in `~/hires` (or set `AERI_LOCAL_MUSIC` to other folders,
//! separated like PATH): the source adds itself to the list, once. FLAC only.

use std::io::{Read, Seek as _, SeekFrom, Write as _};
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

use lofty::prelude::*;
use serde_json::{Value, json};
use tiny_http::{Header, Response, Server, StatusCode};

/// The songs, in the order of their paths. None until the folders are indexed.
static LIBRARY: RwLock<Option<Arc<Vec<Track>>>> = RwLock::new(None);

/// Uploads come in parts under this name, which `scan` passes over.
const PARTIAL: &str = ".aeri-upload-";
/// Left free on the disk, which is also the system's own.
const SPARE: u64 = 500 << 20;

fn tracks() -> Option<Arc<Vec<Track>>> {
    LIBRARY.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Changes the list of songs; what already reads it keeps the one it has.
fn change(with: impl FnOnce(&mut Vec<Track>)) {
    let mut library = LIBRARY.write().unwrap_or_else(|e| e.into_inner());
    let mut list = library.as_deref().cloned().unwrap_or_default();
    with(&mut list);
    *library = Some(Arc::new(list));
}

/// A song's id, from where its file is (64-bit FNV-1a): it stays the same when other files
/// come and go, so a queue keeps its songs.
fn id_of(path: &Path) -> String {
    let hash = path.to_string_lossy().bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3));
    format!("{hash:016x}")
}

/// The cover of the album the song `id` is on: a picture in its folder, else the one in the file.
pub fn cover(id: &str) -> Option<(Vec<u8>, &'static str)> {
    // One at a time: a page asks for dozens at once, of several MB each.
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let path = &tracks()?.iter().find(|t| t.id == id)?.path.clone();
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

/// Where the file of song `id` ("local-<hash>") is, for the direct output (audio/direct.rs).
pub fn path(id: &str) -> Option<PathBuf> {
    let id = id.strip_prefix("local-")?;
    Some(tracks()?.iter().find(|t| t.id == id)?.path.clone())
}

/// What the dashboard's My files page lists, and the folders a file can be added to.
pub fn library() -> Value {
    let rows: Vec<Value> = tracks()
        .iter()
        .flat_map(|all| all.iter())
        .map(|t| {
            let mut row = t.info.clone();
            row["quality"] = json!(format!("FLAC {}-bit/{} kHz", t.depth, f64::from(t.rate) / 1000.0));
            row["folder"] = json!(t.path.parent().map(|p| p.display().to_string()));
            row
        })
        .collect();
    let roots = roots();
    let free = roots.first().and_then(|r| free_space(r));
    json!({ "tracks": rows, "roots": roots.iter().map(|p| p.display().to_string()).collect::<Vec<_>>(), "free": free })
}

/// The songs of the album folder that file `id` ("local-<hash>") is in, as the player's own
/// tracks (their ids are "local-<hash>", which are never YouTube's), and where `id` is among them.
/// They hold the file's own length, so the source takes them as the very file.
pub fn album_of(id: &str) -> Option<(Vec<crate::model::Track>, usize)> {
    use crate::model::{Link, Thumb, Track};
    let id = id.strip_prefix("local-")?;
    let all = tracks()?;
    let dir = all.iter().find(|t| t.id == id)?.path.parent()?;
    let same: Vec<_> = all.iter().filter(|t| t.path.parent() == Some(dir)).collect();
    let at = same.iter().position(|t| t.id == id)?;
    let link = |name: &str| Link { name: name.to_owned(), id: None };
    let tracks = same
        .iter()
        .map(|t| {
            let text = |k: &str| t.info[k].as_str().unwrap_or_default().to_owned();
            let artists = text("artist").split(';').map(|a| a.trim().trim_start_matches('.').to_owned()).filter(|a| !a.is_empty()).collect::<Vec<_>>();
            Track {
                id: format!("local-{}", t.id),
                title: text("title"),
                artists: artists.iter().map(|a| link(a)).collect(),
                album: Some(link(&text("album"))),
                duration: text("duration").parse().ok(),
                thumbs: vec![Thumb { url: format!("local-{}", t.id), width: 226, height: 226 }],
                ..Default::default()
            }
        })
        .collect();
    Some((tracks, at))
}

#[derive(Clone)]
struct Track {
    id: String,
    path: PathBuf,
    rate: u32,
    depth: u8,
    info: Value,
}

fn scan(dir: &Path, out: &mut Vec<Track>) {
    let Ok(read) = std::fs::read_dir(dir) else { return };
    let mut entries: Vec<_> = read.flatten().map(|e| e.path()).collect();
    entries.sort();
    for path in entries {
        if path.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.')) {
            // An upload that was cut short, or macOS's own notes beside each file.
        } else if path.is_dir() {
            scan(&path, out);
        } else if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("flac")) {
            // One bad file must not hide the rest.
            match track_of(&path) {
                Some(t) => out.push(t),
                None => log::warn!("local source: can't read {}", path.display()),
            }
        }
    }
}

fn track_of(path: &Path) -> Option<Track> {
    let opts = lofty::config::ParseOptions::new().read_cover_art(false);
    let file = lofty::probe::Probe::open(path).ok()?.options(opts).read().ok()?;
    let (props, tag) = (file.properties(), file.primary_tag().or_else(|| file.first_tag()));
    let text = |v: Option<std::borrow::Cow<str>>| v.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty());
    // Albums are folders named "Artist - Album" here, so that fills what a file's tags leave out.
    let folder = path.parent()?.file_name()?.to_string_lossy().into_owned();
    let (folder_artist, folder_album) = folder.split_once(" - ").map_or((String::new(), folder.clone()), |(a, b)| (a.to_owned(), b.to_owned()));
    // Never empty: a song without a title or an artist is not looked for in any source, this one either.
    let title = tag.and_then(|t| text(t.title())).unwrap_or_else(|| path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default());
    let id = id_of(path);
    Some(Track {
        path: path.to_owned(),
        rate: props.sample_rate()?,
        depth: props.bit_depth().unwrap_or(16),
        info: json!({
            "id": id,
            "title": title,
            "artist": tag.and_then(|t| text(t.artist())).or(Some(folder_artist).filter(|a| !a.is_empty())).unwrap_or_else(|| "Unknown artist".to_owned()),
            "album": tag.and_then(|t| text(t.album())).unwrap_or(folder_album),
            "duration": props.duration().as_secs().to_string(),
            "format": "FLAC",
        }),
        id,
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

fn roots() -> Vec<PathBuf> {
    folders().map(|all| std::env::split_paths(&all).collect()).unwrap_or_default()
}

/// Where the files are, for the sources list: the folders joined by commas.
pub fn folder_label() -> Option<String> {
    let roots = roots();
    (!roots.is_empty()).then(|| roots.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join(", "))
}

/// Bytes free on the disk `dir` is on.
#[cfg(target_os = "linux")]
#[allow(clippy::unnecessary_cast)] // the fields are 32 bits wide on the Pi
fn free_space(dir: &Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt as _;
    let dir = std::ffi::CString::new(dir.as_os_str().as_bytes()).ok()?;
    // SAFETY: statvfs only writes to the struct it is given, and `dir` ends in a null.
    unsafe {
        let mut stat: libc::statvfs = std::mem::zeroed();
        (libc::statvfs(dir.as_ptr(), &raw mut stat) == 0).then(|| stat.f_bavail as u64 * stat.f_frsize as u64)
    }
}

#[cfg(not(target_os = "linux"))]
fn free_space(_: &Path) -> Option<u64> {
    None
}

/// A name as one part of a path: nothing that leads elsewhere or that a disk refuses.
pub fn file_name(name: &str) -> String {
    let mut clean = String::new();
    for c in name.trim().chars() {
        let c = if c.is_control() || r#"/\:*?"<>|"#.contains(c) { '_' } else { c };
        // A name may have 255 bytes; this leaves room for ".flac".
        if clean.len() + c.len_utf8() > 200 {
            break;
        }
        clean.push(c);
    }
    clean.trim_matches(['.', ' ']).to_owned()
}

/// One part of a file being added.
pub struct Part {
    /// Names this upload among others at the same time.
    pub key: String,
    pub name: String,
    pub root: usize,
    pub offset: u64,
    pub size: u64,
}

impl Part {
    /// Whether `key` can be part of a path.
    pub fn has_key(&self) -> bool {
        (1..=32).contains(&self.key.len()) && self.key.bytes().all(|b| b.is_ascii_alphanumeric())
    }
}

/// Puts a part in the file `partial`, on the disk `root` is on: how much is there now. Unless it's
/// only out of turn, a refused part takes the file with it.
pub fn take_part(root: &Path, partial: &Path, part: &Part, body: &mut dyn Read) -> Result<u64, (u16, String)> {
    let failed = |e: std::io::Error| (500, format!("The Pi couldn't save the file: {e}"));
    // At each part: several files may be on their way at once.
    if free_space(root).is_some_and(|free| free < part.size.saturating_sub(part.offset).saturating_add(SPARE)) {
        let _ = std::fs::remove_file(partial);
        return Err((507, "There isn't enough space left on the Pi.".into()));
    }
    let mut file = if part.offset == 0 {
        std::fs::File::create(partial).map_err(failed)?
    } else {
        std::fs::OpenOptions::new().append(true).open(partial).map_err(|_| (409, "The upload was interrupted. Add the file again.".to_owned()))?
    };
    // A part sent again after its answer was lost would land in the file twice.
    if file.metadata().map_err(failed)?.len() != part.offset {
        return Err((409, "The upload was interrupted. Add the file again.".into()));
    }
    let taken = std::io::copy(&mut body.take(part.size.saturating_sub(part.offset)), &mut file).map_err(failed);
    let done = taken.and_then(|taken| match part.offset + taken {
        // An empty part would have the page send it forever.
        have if have < part.size && taken == 0 => Err((400, "The upload was interrupted. Add the file again.".into())),
        have if have < part.size => Ok(have),
        have => file.flush().and_then(|()| file.sync_all()).map(|()| have).map_err(failed),
    });
    if done.is_err() {
        let _ = std::fs::remove_file(partial);
    }
    done
}

/// Takes a part of a file from the dashboard. The last one puts the file in its album's folder,
/// "Artist - Album" from its tags, and in the list. The error is an HTTP status and what to say.
pub fn add(part: &Part, body: &mut dyn Read) -> Result<Value, (u16, String)> {
    add_to(&roots(), part, body)
}

fn add_to(roots: &[PathBuf], part: &Part, body: &mut dyn Read) -> Result<Value, (u16, String)> {
    let failed = |e: std::io::Error| (500, format!("The Pi couldn't save the file: {e}"));
    let Some(all) = tracks() else { return Err((503, "Your files are still being listed. Try again in a moment.".into())) };
    let root = roots.get(part.root).ok_or((400, "That folder isn't one of yours.".to_owned()))?;
    if !part.has_key() {
        return Err((400, "The upload has no valid key.".into()));
    }
    let stem = Path::new(&part.name).extension().filter(|e| e.eq_ignore_ascii_case("flac")).and(Path::new(&part.name).file_stem()).map(|s| file_name(&s.to_string_lossy()));
    let Some(stem) = stem.filter(|s| !s.is_empty()) else { return Err((415, "Only FLAC files can be added.".into())) };
    let partial = root.join(format!("{PARTIAL}{}.flac", part.key));

    let have = take_part(root, &partial, part, body)?;
    if have < part.size {
        return Ok(json!({ "have": have }));
    }
    let give_up = |code: u16, text: String| {
        let _ = std::fs::remove_file(&partial);
        Err((code, text))
    };

    let magic = std::fs::File::open(&partial).and_then(|mut f| { let mut head = [0; 4]; f.read_exact(&mut head).map(|()| head) });
    let Some(track) = track_of(&partial).filter(|_| magic.is_ok_and(|m| &m == b"fLaC")) else {
        return give_up(415, format!("{} isn't a FLAC file the player can read.", part.name));
    };
    let text = |k: &str| track.info[k].as_str().unwrap_or_default().to_owned();
    let tagged = lofty::probe::Probe::open(&partial).ok().and_then(|p| p.options(lofty::config::ParseOptions::new().read_cover_art(false)).read().ok());
    let tag = tagged.as_ref().and_then(|f| f.primary_tag().or_else(|| f.first_tag()));
    let said = |key| tag.and_then(|t| t.get_string(key)).map(str::trim).filter(|s| !s.is_empty());
    let album = said(lofty::tag::ItemKey::AlbumTitle);
    let artist = said(lofty::tag::ItemKey::AlbumArtist).or_else(|| said(lofty::tag::ItemKey::TrackArtist)).map(|a| a.split(';').next().unwrap_or(a));
    // An album that is there already gets its new song, whatever its folder is called.
    let beside = album.and_then(|album| all.iter().find(|t| t.path.starts_with(root) && t.info["album"] == album && t.info["artist"] == text("artist").as_str()));
    let folder = match (beside.and_then(|t| t.path.parent()), artist, album) {
        (Some(dir), ..) => dir.to_owned(),
        (None, Some(artist), Some(album)) => root.join(file_name(&format!("{artist} - {album}"))),
        _ => root.join("Unsorted"),
    };
    let path = folder.join(format!("{stem}.flac"));
    // Two uploads of one name at the same time: the second must see the first one's file.
    static PLACING: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _placing = PLACING.lock().unwrap_or_else(|e| e.into_inner());
    if path.exists() {
        return give_up(409, format!("{} is already there.", part.name));
    }
    if let Err(e) = std::fs::create_dir_all(&folder).and_then(|()| std::fs::rename(&partial, &path)) {
        return give_up(500, failed(e).1);
    }
    let Some(track) = track_of(&path) else { return Err((500, "The file was added, but can't be read.".into())) };
    log::info!("local source: added {}", path.display());
    let id = track.id.clone();
    change(|list| {
        let at = list.partition_point(|t| t.path < track.path);
        list.insert(at, track);
    });
    Ok(json!({ "have": have, "id": id }))
}

/// Deletes the files of these songs from the disk, and a folder this leaves empty. Only files
/// in the list can be named. Gives back how many went.
pub fn delete(ids: &[&str]) -> Result<usize, String> {
    let all = tracks().unwrap_or_default();
    let (mut gone, mut error) = (Vec::new(), None);
    for track in all.iter().filter(|t| ids.contains(&t.id.as_str())) {
        match std::fs::remove_file(&track.path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => error = Some(format!("{} couldn't be deleted: {e}", track.path.display())),
            _ => {
                log::info!("local source: deleted {}", track.path.display());
                if let Some(dir) = track.path.parent().filter(|d| !roots().iter().any(|r| r == d)) {
                    let _ = std::fs::remove_dir(dir); // fails unless it is empty
                }
                gone.push(track.id.clone());
            }
        }
    }
    change(|list| list.retain(|t| !gone.contains(&t.id)));
    error.map_or(Ok(gone.len()), Err)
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
        let mut found = Vec::new();
        for dir in std::env::split_paths(&folders) {
            for old in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
                if old.file_name().to_string_lossy().starts_with(PARTIAL) {
                    let _ = std::fs::remove_file(old.path());
                }
            }
            scan(&dir, &mut found);
        }
        found.sort_by(|a, b| a.path.cmp(&b.path));
        log::info!("local source: {} FLAC files on port {port}", found.len());
        change(|list| *list = found);
        for request in server.incoming_requests() {
            // A file is sent only as fast as the player takes it, and a search mustn't wait for that.
            std::thread::spawn(move || serve(request, &tracks().unwrap_or_default(), port));
        }
    });
}

fn serve(request: tiny_http::Request, tracks: &[Track], port: u16) {
    let Ok(url) = url::Url::parse(&format!("http://x{}", request.url())) else { return drop(request.respond(Response::empty(400))) };
    let json_reply = |request: tiny_http::Request, code: u16, body: Value| {
        let _ = request.respond(Response::from_string(body.to_string()).with_status_code(code).with_header(header("Content-Type", "application/json")));
    };
    let by_id = |id: &str| tracks.iter().find(|t| t.id == id);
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
        let id = &t.id;
        json_reply(request, 200, json!({ "url": format!("http://127.0.0.1:{port}/file/{id}"), "codec": "flac", "container": "flac", "manifest": "none", "encrypted": false, "sampleRate": t.rate.to_string(), "bitDepth": t.depth, "bitrate": 0, "expiresAt": 0, "error": "" }));
    } else if let Some(t) = path.strip_prefix("/file/").and_then(by_id) {
        let _ = send_file(request, &t.path);
    } else {
        let _ = request.respond(Response::empty(404));
    }
}

fn send_file(request: tiny_http::Request, path: &Path) -> std::io::Result<()> {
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
    use super::*;

    #[test]
    fn a_file_is_added_in_parts_and_deleted() {
        let root = std::env::temp_dir().join(format!("aeri-local-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        change(|_| {});
        let roots = [root.clone()];
        // The smallest FLAC there is: the marker and the stream's description, 44.1 kHz, 16-bit, stereo.
        let mut flac = b"fLaC\x80\0\0\x22\x10\0\x10\0\0\0\0\0\0\0\x0a\xc4\x42\xf0\0\0\xac\x44".to_vec();
        flac.resize(42, 0);
        let part = |name: &str, offset: usize| Part { key: "k1".into(), name: name.into(), root: 0, offset: offset as u64, size: flac.len() as u64 };

        assert_eq!(add_to(&roots, &part("../a.mp3", 0), &mut &flac[..]).unwrap_err().0, 415);
        assert_eq!(add_to(&roots, &part("a.flac", 0), &mut &flac[..20]).unwrap()["have"], 20);
        assert_eq!(add_to(&roots, &part("a.flac", 10), &mut &flac[10..]).unwrap_err().0, 409, "a part twice");
        let id = add_to(&roots, &part("../../a.flac", 20), &mut &flac[20..]).unwrap()["id"].as_str().unwrap().to_owned();
        assert!(root.join("Unsorted/a.flac").is_file(), "stays inside the folder");
        let (album, at) = album_of(&format!("local-{id}")).unwrap();
        assert!(crate::sources::song(&album[at]).is_some(), "without tags it can still be played");
        assert_eq!(add_to(&roots, &part("a.flac", 0), &mut &flac[..]).unwrap_err().0, 409, "never over another file");
        assert_eq!(add_to(&roots, &part("b.flac", 0), &mut &vec![7; flac.len()][..]).unwrap_err().0, 415, "not a FLAC");
        assert_eq!(std::fs::read_dir(&root).unwrap().count(), 1, "nothing left of the refused ones");

        assert_eq!(delete(&["../x", &id]), Ok(1));
        assert!(!root.join("Unsorted").exists());
        std::fs::remove_dir(&root).unwrap();
    }

    #[test]
    fn names_stay_one_part_of_a_path() {
        assert_eq!(file_name("AC/DC - Back: Black."), "AC_DC - Back_ Black");
        assert_eq!(file_name(".."), "");
        assert!(file_name(&"香".repeat(200)).len() <= 200);
    }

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
