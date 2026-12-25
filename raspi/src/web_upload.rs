//! Library > Uploads: songs sent from the dashboard to the account's own library on YouTube Music,
//! and taken out of it again.

use std::io::{Read, Write as _};
use std::net::{Ipv4Addr, SocketAddr, TcpListener};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::json;
use tiny_http::Request;

use super::local_source::{Part, file_name, take_part};
use super::{Player, reply};
use crate::backend::Backend;
use crate::webmusic::{self, Session};
use crate::{tr, ytm};

/// As the desktop's (ui/account.rs, webmusic.rs).
const TYPES: [&str; 5] = ["mp3", "m4a", "flac", "ogg", "wma"];
const MOST: u64 = 300 << 20;
/// webmusic.rs's, which a test holds this to.
const VERSION: &str = "1.20260707.12.00";
/// nginx and the tunnel give up on an answer after a minute or so.
const PATIENCE: Duration = Duration::from_secs(45);
/// How long sending a file may take, as the desktop's.
const SENDING: Duration = Duration::from_secs(600);

#[derive(Clone, Default)]
pub struct Uploads {
    /// One file at a time.
    one: Arc<tokio::sync::Mutex<()>>,
    /// How those ended whose page has had its answer.
    notices: Arc<Mutex<Vec<String>>>,
}

impl Uploads {
    pub fn take_notices(&self) -> Vec<String> {
        std::mem::take(&mut *self.notices.lock().unwrap_or_else(|e| e.into_inner()))
    }
}

fn folder(dir: &Path) -> PathBuf {
    dir.join("web_uploads")
}

/// Those cut short by the last run's end.
pub fn clear(dir: &Path) {
    let _ = std::fs::remove_dir_all(folder(dir));
}

/// Puts a part of a file where it waits: how much of it is there, and the file once it's whole.
fn take(dir: &Path, part: &Part, body: &mut dyn Read) -> Result<(u64, Option<PathBuf>), (u16, String)> {
    let name = Path::new(&part.name);
    let kind = name.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).filter(|e| TYPES.contains(&e.as_str()));
    let stem = name.file_stem().map(|s| file_name(&s.to_string_lossy())).filter(|s| !s.is_empty());
    let (Some(kind), Some(stem)) = (kind, stem) else { return Err((415, tr!("status-upload-formats").to_owned())) };
    if part.size > MOST {
        return Err((413, format!("{} is larger than 300 MB.", part.name)));
    }
    if part.size == 0 || !part.has_key() {
        return Err((400, "That isn't a file to upload.".into()));
    }
    let at = folder(dir).join(&part.key);
    std::fs::create_dir_all(&at).map_err(|e| (500, format!("The Pi couldn't save the file: {e}")))?;
    let file = at.join(format!("{stem}.{kind}"));
    let have = take_part(&at, &file, part, body)?;
    Ok((have, (have >= part.size).then_some(file)))
}

/// `file` as a request's body, read as it's sent: whole in memory, a large one could take the Pi
/// down. The client here takes such a body only from another answer, so the file comes as one,
/// from a server on this machine that answers once.
async fn body_of(file: &Path) -> anyhow::Result<(u64, reqwest::Body)> {
    let mut file = std::fs::File::open(file)?;
    let size = file.metadata()?.len();
    let server = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    let at = server.local_addr()?;
    // Not the shared client, which may go through a proxy.
    let asking = reqwest::Client::builder().no_proxy().build()?.get(format!("http://{at}/")).timeout(SENDING).send();
    std::thread::spawn(move || {
        let sent = server.accept().and_then(|(mut to, _)| {
            to.set_write_timeout(Some(SENDING))?;
            // Read first: closed with something unread, the connection would be cut off.
            let mut asked = Vec::new();
            while !asked.ends_with(b"\r\n\r\n") && (&to).take(1).read_to_end(&mut asked)? > 0 {}
            write!(to, "HTTP/1.1 200 OK\r\nContent-Length: {size}\r\nConnection: close\r\n\r\n")?;
            std::io::copy(&mut file, &mut to)
        });
        if let Err(e) = sent {
            log::warn!("reading an upload: {e}");
        }
    });
    Ok((size, asking.await?.error_for_status()?.into()))
}

/// As `Session::upload`, but for the body, to `server`.
async fn upload_to(server: &str, http: &reqwest::Client, session: &Session, file: &Path) -> anyhow::Result<()> {
    const ORIGIN: &str = "https://music.youtube.com";
    let name = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let (size, body) = body_of(file).await?;
    let request = |url: &str| {
        let mut request = http
            .post(url)
            .header("User-Agent", webmusic::UA)
            .header("Origin", ORIGIN)
            .header("X-Origin", ORIGIN)
            .header("Referer", "https://music.youtube.com/")
            .header("X-YouTube-Client-Name", "67")
            .header("X-YouTube-Client-Version", VERSION)
            .header("Content-Type", "application/x-www-form-urlencoded;charset=utf-8")
            .header("X-Goog-Upload-Protocol", "resumable")
            .header("X-Goog-Upload-Header-Content-Length", size.to_string());
        if let Some(visitor) = &session.visitor_data {
            request = request.header("X-Goog-Visitor-Id", visitor);
        }
        session.sign(request, ORIGIN)
    };
    // Which of the signed-in accounts: only the signed headers say.
    let signed = request(server)?.build()?;
    let user = signed.headers().get("X-Goog-AuthUser").and_then(|v| v.to_str().ok()).unwrap_or("0");
    let start = request(&format!("{server}/upload/usermusic/http?authuser={user}"))?.header("X-Goog-Upload-Command", "start");
    let started = checked(start.body(format!("filename={name}")).timeout(Duration::from_secs(20)).send().await?).await?;
    let url = started.headers().get("X-Goog-Upload-URL").and_then(|v| v.to_str().ok()).ok_or_else(|| anyhow::anyhow!("YouTube Music didn't accept the upload"))?;
    let send = request(url)?.header("X-Goog-Upload-Command", "upload, finalize").header("X-Goog-Upload-Offset", "0").header(reqwest::header::CONTENT_LENGTH, size);
    checked(send.body(body).timeout(SENDING).send().await?).await?;
    Ok(())
}

/// `webmusic::already_uploaded` reads the error made here.
async fn checked(answer: reqwest::Response) -> anyhow::Result<reqwest::Response> {
    let status = answer.status();
    if status.is_success() {
        return Ok(answer);
    }
    let said: String = answer.text().await.unwrap_or_default().chars().take(300).collect();
    anyhow::bail!("HTTP {status}: {said}")
}

/// What to say of it: `Err` when it isn't in the uploads by this.
async fn send(backend: &Backend, file: &Path, name: &str) -> Result<String, String> {
    let failed = |why: String| Err(tr!("status-upload-failed", details = why));
    let Some(session) = backend.api().account() else { return Err("Sign in first.".to_owned()) };
    match upload_to("https://upload.youtube.com", &backend.http(), &session, file).await {
        Ok(()) => Ok(tr!("status-upload-complete", count = 1)),
        Err(e) => {
            log::warn!("upload {name}: {e:#}");
            failed(if webmusic::already_uploaded(&e) { tr!("status-upload-duplicate", name = name) } else { name.to_owned() })
        }
    }
}

impl Player {
    /// A part of a file. On its own thread: a slow line must not hold up the player.
    pub(super) fn upload(&self, mut request: Request, part: Part) {
        if !self.backend.signed_in_now() {
            return reply(request, 403, &json!({ "error": tr!("status-sign-in-upload") }));
        }
        let (backend, uploads, dir) = (self.backend.clone(), self.uploads.clone(), self.dir.clone());
        std::thread::spawn(move || {
            let file = match take(&dir, &part, request.as_reader()) {
                Ok((_, Some(file))) => file,
                Ok((have, None)) => return reply(request, 200, &json!({ "received": have })),
                Err((status, error)) => return reply(request, status, &json!({ "error": error })),
            };
            let (tell, told) = tokio::sync::oneshot::channel();
            let sender = backend.clone();
            backend.spawn(async move {
                let _one = uploads.one.lock().await;
                let ended = send(&sender, &file, &part.name).await;
                let _ = std::fs::remove_dir_all(folder(&dir).join(&part.key));
                if let Err(ended) = tell.send(ended) {
                    uploads.notices.lock().unwrap_or_else(|e| e.into_inner()).push(ended.unwrap_or_else(|e| e));
                }
            });
            backend.spawn(async move {
                let body = match tokio::time::timeout(PATIENCE, told).await {
                    Ok(Ok(Ok(message))) => json!({ "done": true, "message": message }),
                    Ok(Ok(Err(error))) => json!({ "done": true, "error": error }),
                    _ => json!({ "done": true, "message": "The Pi is still sending it to YouTube Music. You'll see a message when that's done." }),
                };
                reply(request, 200, &body);
            });
        });
    }

    pub(super) fn upload_delete(&self, request: Request, id: &str) {
        let Some(entity) = ytm::upload_entity(id) else {
            return reply(request, 404, &json!({ "error": "That isn't one of your uploads. Open Uploads and try again." }));
        };
        let title = self.known.get(id).map(|t| t.title.clone()).unwrap_or_default();
        let api = self.backend.api();
        self.backend.spawn(async move {
            match ytm::delete_upload(&api, &entity).await {
                Ok(()) => reply(request, 200, &json!({ "ok": true })),
                Err(e) => {
                    log::warn!("deleting upload {entity}: {e:#}");
                    reply(request, 502, &json!({ "error": tr!("backend-delete-upload-failed", title = title, error = e.to_string()) }));
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_arrives_in_parts_and_stays_in_its_folder() {
        let dir = std::env::temp_dir().join(format!("aeri-uploads-{}", std::process::id()));
        let part = |key: &str, name: &str, offset, size| Part { key: key.into(), name: name.into(), root: 0, offset, size };
        assert_eq!(take(&dir, &part("k", "a.exe", 0, 6), &mut &b"abc"[..]).unwrap_err().0, 415);
        assert_eq!(take(&dir, &part("../k", "a.mp3", 0, 6), &mut &b"abc"[..]).unwrap_err().0, 400);
        assert_eq!(take(&dir, &part("k", "a.mp3", 0, MOST + 1), &mut &b"abc"[..]).unwrap_err().0, 413);
        assert_eq!(take(&dir, &part("k", "../../a.MP3", 0, 6), &mut &b"abc"[..]).unwrap(), (3, None));
        assert_eq!(take(&dir, &part("k", "../../a.MP3", 0, 6), &mut &b"abc"[..]).unwrap(), (3, None), "begun again");
        let (have, file) = take(&dir, &part("k", "../../a.MP3", 3, 6), &mut &b"defgh"[..]).unwrap();
        let file = file.unwrap();
        assert_eq!((have, file.as_path()), (6, dir.join("web_uploads/k/a.mp3").as_path()));
        assert_eq!(std::fs::read(&file).unwrap(), b"abcdef");
        clear(&dir);
        assert!(!file.exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// What a request came with, how long its body was, and whether that was all zeros.
    type Asked = (String, u64, bool);

    /// YouTube's upload server, for one file: the start, then the file itself.
    fn fake(answer: u16) -> (String, std::thread::JoinHandle<Vec<Asked>>) {
        let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let at = format!("http://{}", server.server_addr());
        let there = at.clone();
        let thread = std::thread::spawn(move || {
            [200, answer].map(|status| {
                let mut request = server.recv().unwrap();
                let header = |name: &str| request.headers().iter().find(|h| h.field.to_string().eq_ignore_ascii_case(name)).map(|h| h.value.to_string()).unwrap_or_default();
                let told = format!("{} {} {}", request.url(), header("X-Goog-Upload-Command"), header("Content-Length"));
                let (mut had, mut zeros, mut part) = (0, true, vec![0; 1 << 16]);
                while let n @ 1.. = request.as_reader().read(&mut part).unwrap() {
                    had += n as u64;
                    zeros &= part[..n].iter().all(|b| *b == 0);
                }
                let next = tiny_http::Header::from_bytes("X-Goog-Upload-URL", format!("{there}/next")).unwrap();
                request.respond(tiny_http::Response::empty(status).with_header(next)).unwrap();
                (told, had, zeros)
            }).to_vec()
        });
        (at, thread)
    }

    fn upload_zeros(size: u64, answer: u16) -> (anyhow::Result<()>, Vec<Asked>) {
        let file = std::env::temp_dir().join(format!("aeri-zeros-{}-{size}-{answer}.mp3", std::process::id()));
        std::fs::File::create(&file).unwrap().set_len(size).unwrap();
        let (server, thread) = fake(answer);
        let session = Session::new("SAPISID=abc; SID=x".into(), 2, None);
        let http = reqwest::Client::builder().no_proxy().build().unwrap();
        let ended = tokio::runtime::Runtime::new().unwrap().block_on(upload_to(&server, &http, &session, &file));
        std::fs::remove_file(&file).unwrap();
        (ended, thread.join().unwrap())
    }

    #[test]
    fn a_file_goes_up_whole_in_one_request() {
        let size = 3_000_001;
        let (ended, asked) = upload_zeros(size, 200);
        ended.unwrap();
        assert!(asked[0].0.starts_with("/upload/usermusic/http?authuser=2 start "), "{asked:?}");
        assert_eq!(asked[1], (format!("/next upload, finalize {size}"), size, true));
        assert!(webmusic::already_uploaded(&upload_zeros(10, 409).0.unwrap_err()));
        assert!(include_str!("../../src/webmusic.rs").contains(&format!("VERSION: &str = \"{VERSION}\"")));
    }

    /// By itself, as the others use memory too:
    /// `cargo test … a_large_file_is_never_whole_in_memory -- --ignored --nocapture`
    #[cfg(target_os = "linux")]
    #[test]
    #[ignore = "measures the whole process"]
    fn a_large_file_is_never_whole_in_memory() {
        let peak = || std::fs::read_to_string("/proc/self/status").unwrap().lines().find_map(|l| l.strip_prefix("VmHWM:")).unwrap().trim().trim_end_matches(" kB").parse::<u64>().unwrap();
        let before = peak();
        let (ended, asked) = upload_zeros(MOST, 200);
        ended.unwrap();
        println!("peak {before} KB before, {} KB after sending {} bytes", peak(), asked[1].1);
        assert!(asked[1].1 == MOST && peak() - before < 30 << 10);
    }
}
