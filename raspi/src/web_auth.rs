//! The web page of the app without a screen, and who may use it: one password, a session
//! cookie, and a limit on wrong tries. It listens on the home network, so nothing but the
//! sign-in page is given out before signing in.

use std::collections::HashMap;
use std::io::Read as _;
use std::path::Path;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use hmac::{Hmac, Mac};
use sha2::Sha256;
use tiny_http::{Header, Method, Request, Response};

const COOKIE: &str = "aeri_session";
const TRIES: usize = 5;
const WINDOW: Duration = Duration::from_secs(300);
/// Far more than the page sends at once: a part of a file has 900 KB.
const MOST_BODY: usize = 64 << 20;

pub struct Auth {
    password: String,
    /// What the session cookie must hold. It comes from a random secret on disk and the
    /// password, so a restart keeps sessions and a new password ends them.
    token: String,
    /// Lets the kiosk on this machine in without the password. It lies in `kiosk.key`, which
    /// only this user can read. Being on this machine isn't enough: the tunnel is too.
    kiosk: String,
    failed: HashMap<String, Vec<Instant>>,
}

fn keyed(key: &[u8], data: &[u8]) -> Hmac<Sha256> {
    let mut mac = Hmac::<Sha256>::new_from_slice(key).expect("HMAC takes any key length");
    mac.update(data);
    mac
}

fn write_key(file: &Path, key: &[u8]) -> std::io::Result<()> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    std::io::Write::write_all(&mut options.open(file)?, key)
}

impl Auth {
    pub fn new(data_dir: &Path, password: String) -> anyhow::Result<Self> {
        anyhow::ensure!(password.len() >= 8, "set AERI_PASSWORD, 8 characters or more");
        let file = data_dir.join("web.secret");
        let secret = match std::fs::read(&file) {
            Ok(secret) if secret.len() == 32 => secret,
            _ => {
                let mut secret = vec![0; 32];
                getrandom::fill(&mut secret).map_err(|e| anyhow::anyhow!("no random numbers: {e}"))?;
                write_key(&file, &secret)?;
                secret
            }
        };
        let hex = |data: &[u8]| keyed(&secret, data).finalize().into_bytes().iter().map(|b| format!("{b:02x}")).collect::<String>();
        let token = hex(password.as_bytes());
        // Shorter than a password may be, so no password gives the same value.
        let kiosk = hex(b"kiosk");
        write_key(&data_dir.join("kiosk.key"), kiosk.as_bytes())?;
        Ok(Self { password, token, kiosk, failed: HashMap::new() })
    }

    /// Compared through their MACs, so how long it takes says nothing about the password.
    fn same(&self, given: &str, real: &str) -> bool {
        keyed(self.token.as_bytes(), given.as_bytes()).verify_slice(&keyed(self.token.as_bytes(), real.as_bytes()).finalize().into_bytes()).is_ok()
    }

    fn signed_in(&self, request: &Request) -> bool {
        header(request, "Cookie").is_some_and(|all| all.split(';').filter_map(|c| c.trim().split_once('=')).any(|(name, value)| name == COOKIE && self.same(value, &self.token)))
    }

    fn kiosk(&self, request: &Request) -> bool {
        let here = request.remote_addr().is_some_and(|a| a.ip().is_loopback());
        let passed_on = ["CF-Connecting-IP", "X-Forwarded-For"].into_iter().any(|name| header(request, name).is_some());
        here && !passed_on && header(request, "X-Aeri-Kiosk").is_some_and(|key| self.same(key, &self.kiosk))
    }

    /// Answers the page, its files and signing in; gives back a request for the player,
    /// which comes only from someone signed in.
    pub fn gate(&mut self, request: Request) -> Option<Request> {
        if request.body_length().is_some_and(|length| length > MOST_BODY) {
            log::warn!("a request with a body of {} bytes was turned away", request.body_length().unwrap_or_default());
            // Letting go of it has tiny_http set aside its whole length at once, which ends the player.
            // shortcut: its connection stays open for good; needs a fix in tiny_http if that is ever abused.
            std::mem::forget(request);
            return None;
        }
        let url = request.url().to_owned();
        let path = url.split('?').next().unwrap_or_default();
        let get = *request.method() == Method::Get;
        let file: Option<(&str, &[u8])> = match path {
            "/app.css" => Some(("text/css; charset=utf-8", include_bytes!("../web/app.css"))),
            "/app.js" => Some(("text/javascript; charset=utf-8", include_bytes!("../web/app.js"))),
            "/playback.js" => Some(("text/javascript; charset=utf-8", include_bytes!("../web/playback.js"))),
            "/library.js" => Some(("text/javascript; charset=utf-8", include_bytes!("../web/library.js"))),
            "/social.js" => Some(("text/javascript; charset=utf-8", include_bytes!("../web/social.js"))),
            "/manifest.json" => Some(("application/manifest+json", include_bytes!("../web/manifest.json"))),
            "/icon-192.png" => Some(("image/png", include_bytes!("../web/icon-192.png"))),
            "/icon-512.png" => Some(("image/png", include_bytes!("../web/icon-512.png"))),
            "/osk.js" => Some(("text/javascript; charset=utf-8", include_bytes!("../web/osk.js"))),
            "/blank.svg" => Some(("image/svg+xml", include_bytes!("../web/blank.svg"))),
            "/icon.png" => Some(("image/png", include_bytes!("../web/icon.png"))),
            "/inter-regular.woff" => Some(("font/woff", include_bytes!("../web/inter-regular.woff"))),
            "/inter-semibold.woff" => Some(("font/woff", include_bytes!("../web/inter-semibold.woff"))),
            "/inter-extrabold.woff" => Some(("font/woff", include_bytes!("../web/inter-extrabold.woff"))),
            _ => None,
        };
        if get && path == "/silence.wav" {
            send(request, 200, "audio/wav", silence(), "max-age=86400");
            return None;
        }
        if get && let Some((kind, bytes)) = file {
            send(request, 200, kind, bytes.to_vec(), "no-cache");
            return None;
        }
        match (path, get) {
            // Before signing in too: the password may need the on-screen keyboard.
            ("/api/keyboard", true) => {
                let physical = has_keyboard(&std::fs::read_to_string("/proc/bus/input/devices").unwrap_or_default());
                send(request, 200, "application/json", format!(r#"{{"physical":{physical}}}"#).into_bytes(), "no-store");
            }
            ("/login", true) => login_page(request, 200, ""),
            ("/login", false) => self.login(request),
            ("/logout", false) => redirect(request, "/login", Some(format!("{COOKIE}=; Path=/; Max-Age=0"))),
            ("/", true) if self.signed_in(&request) => send(request, 200, "text/html; charset=utf-8", versioned(include_str!("../web/index.html")).into_bytes(), "no-store"),
            ("/", true) => redirect(request, "/login", None),
            _ if !path.starts_with("/api/") => send(request, 404, "text/plain", b"Not found".to_vec(), "no-store"),
            _ if !self.signed_in(&request) && !self.kiosk(&request) => send(request, 401, "application/json", br#"{"error":"Sign in again."}"#.to_vec(), "no-store"),
            // Another site's page can't add this header without asking first.
            _ if !get && header(&request, "X-Requested-With") != Some("aeri") => send(request, 403, "application/json", br#"{"error":"The request was blocked."}"#.to_vec(), "no-store"),
            _ => return Some(request),
        }
        None
    }

    fn login(&mut self, mut request: Request) {
        let who = caller(&request);
        self.failed.retain(|_, tries| {
            tries.retain(|at| at.elapsed() < WINDOW);
            !tries.is_empty()
        });
        if self.failed.get(&who).is_some_and(|t| t.len() >= TRIES) {
            return login_page(request, 429, "Too many tries. Wait 5 minutes, then try again.");
        }
        let mut body = String::new();
        if at_hand(&request) {
            let _ = request.as_reader().take(1024).read_to_string(&mut body);
        }
        let given = url::form_urlencoded::parse(body.as_bytes()).find(|(k, _)| k == "password").map(|(_, v)| v.into_owned()).unwrap_or_default();
        if !self.same(&given, &self.password) {
            self.failed.entry(who).or_default().push(Instant::now());
            return login_page(request, 401, "Wrong password. Try again.");
        }
        self.failed.remove(&who);
        let secure = if header(&request, "X-Forwarded-Proto") == Some("https") { "; Secure" } else { "" };
        let cookie = format!("{COOKIE}={}; Path=/; Max-Age=2592000; HttpOnly; SameSite=Lax{secure}", self.token);
        redirect(request, "/", Some(cookie));
    }
}

/// The page's files under an address that changes with their content: Cloudflare has
/// browsers keep them for hours, and a new page must not run with old ones.
fn versioned(page: &str) -> String {
    static STAMP: OnceLock<String> = OnceLock::new();
    let stamp = STAMP.get_or_init(|| {
        let files: [&[u8]; 6] = [
            include_bytes!("../web/app.css"),
            include_bytes!("../web/app.js"),
            include_bytes!("../web/playback.js"),
            include_bytes!("../web/library.js"),
            include_bytes!("../web/social.js"),
            include_bytes!("../web/osk.js"),
        ];
        keyed(b"version", &files.concat()).finalize().into_bytes().iter().take(6).map(|b| format!("{b:02x}")).collect()
    });
    let mut page = page.to_owned();
    for name in ["/app.css", "/app.js", "/playback.js", "/library.js", "/social.js", "/osk.js"] {
        page = page.replace(&format!("\"{name}\""), &format!("\"{name}?v={stamp}\""));
    }
    page
}

/// Ten seconds of nothing (8 kHz, 8 bit, mono): a phone shows its media controls only for
/// a page that plays something longer than five.
fn silence() -> Vec<u8> {
    const RATE: u32 = 8000;
    const LENGTH: u32 = RATE * 10;
    let mut wav = Vec::with_capacity(44 + LENGTH as usize);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + LENGTH).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    for part in [&16u32.to_le_bytes()[..], &1u16.to_le_bytes(), &1u16.to_le_bytes(), &RATE.to_le_bytes(), &RATE.to_le_bytes(), &1u16.to_le_bytes(), &8u16.to_le_bytes()] {
        wav.extend_from_slice(part);
    }
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&LENGTH.to_le_bytes());
    wav.resize(44 + LENGTH as usize, 128);
    wav
}

/// Whether a typing keyboard is plugged in. `EV=120013` (keys, scan codes, lock lights,
/// repeat) is what Linux gives one; mice, remotes and HDMI-CEC lack the lock lights.
fn has_keyboard(devices: &str) -> bool {
    devices.lines().any(|line| line.trim() == "B: EV=120013")
}

fn header<'a>(request: &'a Request, name: &'static str) -> Option<&'a str> {
    request.headers().iter().find(|h| h.field.equiv(name)).map(|h| h.value.as_str())
}

/// Whether the body is here whole, as tiny_http has a short one: reading it waits for nobody.
pub fn at_hand(request: &Request) -> bool {
    request.body_length().is_some_and(|length| length <= 1024) && header(request, "Expect").is_none() && !header(request, "Connection").is_some_and(|c| c.to_ascii_lowercase().contains("upgrade"))
}

/// Whose tries a sign-in counts for. Through nginx or the tunnel everyone arrives from this machine;
/// the last address in X-Forwarded-For is what they saw. A CF-Connecting-IP may be anyone's own
/// invention when it came through nginx from the home network, so it counts only without the other.
fn caller(request: &Request) -> String {
    let from = request.remote_addr().map(|a| a.ip());
    let said = || {
        let last = request.headers().iter().rfind(|h| h.field.equiv("X-Forwarded-For")).and_then(|h| h.value.as_str().rsplit(',').next()).map(str::trim);
        last.filter(|ip| ip.parse::<std::net::IpAddr>().is_ok_and(|ip| !ip.is_loopback())).or_else(|| header(request, "CF-Connecting-IP"))
    };
    match said() {
        Some(ip) if from.is_some_and(|a| a.is_loopback()) => ip.to_owned(),
        _ => from.map(|a| a.to_string()).unwrap_or_default(),
    }
}

fn login_page(request: Request, status: u16, error: &str) {
    // `error` is one of the fixed sentences above, never anything sent in.
    let page = versioned(include_str!("../web/login.html")).replace("{error}", error);
    send(request, status, "text/html; charset=utf-8", page.into_bytes(), "no-store");
}

fn respond(request: Request, status: u16, mut headers: Vec<(&str, String)>, body: Vec<u8>) {
    headers.push(("Content-Security-Policy", "default-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'self'; object-src 'none'".to_owned()));
    headers.push(("X-Content-Type-Options", "nosniff".to_owned()));
    headers.push(("Referrer-Policy", "same-origin".to_owned()));
    let mut response = Response::from_data(body).with_status_code(status);
    for (name, value) in headers {
        if let Ok(header) = Header::from_bytes(name, value) {
            response.add_header(header);
        }
    }
    // On its own thread, never the player's: a phone that left the network takes its answer only when
    // the connection times out, and the rest of a body nobody read is waited for here too.
    let answer = move || drop(request.respond(response));
    if let Err(e) = std::thread::Builder::new().name("answer".into()).stack_size(256 * 1024).spawn(answer) {
        log::warn!("can't answer a request: {e}");
    }
}

pub fn send(request: Request, status: u16, kind: &str, body: Vec<u8>, cache: &str) {
    respond(request, status, vec![("Content-Type", kind.to_owned()), ("Cache-Control", cache.to_owned())], body);
}

fn redirect(request: Request, to: &str, cookie: Option<String>) {
    let mut headers = vec![("Location", to.to_owned())];
    headers.extend(cookie.map(|c| ("Set-Cookie", c)));
    respond(request, 303, headers, Vec::new());
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_silence_is_a_whole_wav_file() {
        let wav = super::silence();
        assert_eq!((&wav[..4], &wav[8..16], &wav[36..40]), (&b"RIFF"[..], &b"WAVEfmt "[..], &b"data"[..]));
        assert_eq!(wav.len() as u32, 8 + u32::from_le_bytes(wav[4..8].try_into().unwrap()));
    }

    #[test]
    fn the_kiosk_key_works_only_from_this_machine_and_not_through_the_tunnel() {
        let dir = std::env::temp_dir().join(format!("aeri-kiosk-key-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut auth = super::Auth::new(&dir, "a test password".into()).unwrap();
        let key = std::fs::read_to_string(dir.join("kiosk.key")).unwrap();
        #[cfg(unix)]
        assert_eq!(std::os::unix::fs::PermissionsExt::mode(&std::fs::metadata(dir.join("kiosk.key")).unwrap().permissions()) & 0o777, 0o600);
        let mut enters = |from: &str, headers: &[(&'static str, &str)]| {
            let mut request = tiny_http::TestRequest::new().with_path("/api/state").with_remote_addr(from.parse().unwrap());
            for (name, value) in headers {
                request = request.with_header(tiny_http::Header::from_bytes(*name, *value).unwrap());
            }
            auth.gate(request.into()).is_some()
        };
        assert!(enters("127.0.0.1:9", &[("X-Aeri-Kiosk", &key)]));
        assert!(!enters("127.0.0.1:9", &[]));
        assert!(!enters("127.0.0.1:9", &[("X-Aeri-Kiosk", "wrong")]));
        assert!(!enters("192.168.1.9:9", &[("X-Aeri-Kiosk", &key)]));
        assert!(!enters("127.0.0.1:9", &[("X-Aeri-Kiosk", &key), ("CF-Connecting-IP", "203.0.113.1")]));
        assert!(!enters("127.0.0.1:9", &[("X-Aeri-Kiosk", &key), ("X-Forwarded-For", "203.0.113.1")]));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn tries_count_for_the_address_the_proxy_saw() {
        let who = |from: &str, headers: &[(&'static str, &str)]| {
            let mut request = tiny_http::TestRequest::new().with_remote_addr(from.parse().unwrap());
            for (name, value) in headers {
                request = request.with_header(tiny_http::Header::from_bytes(*name, *value).unwrap());
            }
            super::caller(&request.into())
        };
        // Someone at home, through nginx, with a made-up address each time.
        assert_eq!(who("127.0.0.1:9", &[("CF-Connecting-IP", "203.0.113.7"), ("X-Forwarded-For", "192.168.1.9")]), "192.168.1.9");
        assert_eq!(who("127.0.0.1:9", &[("X-Forwarded-For", "1.1.1.1, 203.0.113.1")]), "203.0.113.1");
        assert_eq!(who("127.0.0.1:9", &[("CF-Connecting-IP", "203.0.113.1")]), "203.0.113.1");
        assert_eq!(who("192.168.1.9:9", &[("CF-Connecting-IP", "203.0.113.1"), ("X-Forwarded-For", "203.0.113.1")]), "192.168.1.9");
    }

    #[test]
    fn a_mouse_and_cec_are_not_a_keyboard() {
        assert!(!super::has_keyboard("H: Handlers=kbd event0\nB: EV=100017\nB: EV=17\n"));
        assert!(super::has_keyboard("B: EV=17\nB: EV=120013\n"));
    }
}
