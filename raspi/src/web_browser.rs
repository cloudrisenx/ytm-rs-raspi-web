//! Spotify's own sign-in page in a headless browser on the Pi, shown in the dashboard: the
//! page sends a picture of it and the listener's clicks and typing. The browser runs only
//! while signing in, and the session it ends with never leaves the Pi.

use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use base64::Engine as _;
use futures_util::{SinkExt as _, StreamExt as _};
use serde_json::{Value, json};
use tokio::sync::mpsc;
use tokio::time::{Instant, timeout};
use tokio_tungstenite::tungstenite::Message;

const PAGE: &str = "https://accounts.spotify.com/login?continue=https%3A%2F%2Fopen.spotify.com%2F";
pub const WIDTH: u32 = 400;
pub const HEIGHT: u32 = 700;
/// An abandoned sign-in doesn't keep a browser running.
const LIFE: Duration = Duration::from_secs(600);
/// Only Spotify's hosts and what its page loads from Google resolve, so a link on the page can't lead into the home network.
const HOSTS: &str = "MAP * ~NOTFOUND, EXCLUDE *.google.com, EXCLUDE *.google.co.id, EXCLUDE *.youtube.com, EXCLUDE *.gstatic.com, EXCLUDE *.googleapis.com, EXCLUDE *.googleusercontent.com, EXCLUDE *.ytimg.com, EXCLUDE *.ggpht.com, EXCLUDE *.recaptcha.net, EXCLUDE *.spotify.com, EXCLUDE *.scdn.co, EXCLUDE *.spotifycdn.com, EXCLUDE 127.0.0.1";

#[derive(Default)]
pub struct Shared {
    pub frame: Vec<u8>,
    /// Grows with each new picture.
    pub seq: u64,
    pub error: Option<String>,
    /// The signed-in session, until the player takes it.
    pub cookie: Option<String>,
    pub running: bool,
}

#[derive(Default)]
pub struct Browser {
    pub shared: Arc<Mutex<Shared>>,
    input: Option<mpsc::UnboundedSender<Value>>,
    /// The last one started, which may still be ending.
    thread: Option<std::thread::JoinHandle<()>>,
}

/// The browser's commands for one thing done on the dashboard.
fn commands(body: &Value) -> Vec<(&'static str, Value)> {
    match body["action"].as_str() {
        Some("click") => {
            let at = |key: &str, most: u32| body[key].as_f64().unwrap_or(0.0).clamp(0.0, f64::from(most));
            let (x, y) = (at("x", WIDTH), at("y", HEIGHT));
            ["mousePressed", "mouseReleased"].iter().map(|kind| ("Input.dispatchMouseEvent", json!({ "type": kind, "x": x, "y": y, "button": "left", "clickCount": 1 }))).collect()
        }
        Some("text") => vec![("Input.insertText", json!({ "text": body["text"].as_str().unwrap_or_default() }))],
        Some("key") => {
            let (key, code, text) = match body["key"].as_str() {
                Some("Enter") => ("Enter", 13, "\r"),
                Some("Backspace") => ("Backspace", 8, ""),
                Some("Tab") => ("Tab", 9, ""),
                _ => return Vec::new(),
            };
            ["keyDown", "keyUp"].iter().map(|kind| ("Input.dispatchKeyEvent", json!({ "type": kind, "key": key, "code": key, "windowsVirtualKeyCode": code, "text": if *kind == "keyDown" { text } else { "" } }))).collect()
        }
        _ => Vec::new(),
    }
}

impl Browser {
    /// Starts the browser at the sign-in page, ending one already open. `dir` holds its
    /// profile, removed with it.
    pub fn start(&mut self, dir: &Path) {
        self.stop();
        self.shared = Arc::new(Mutex::new(Shared { running: true, ..Default::default() }));
        let (input, inputs) = mpsc::unbounded_channel();
        self.input = Some(input);
        let (shared, profile) = (self.shared.clone(), dir.join("signin-browser"));
        let before = self.thread.take();
        self.thread = Some(std::thread::spawn(move || {
            // Both use the same profile folder, and it removes that as it ends.
            if let Some(before) = before {
                let _ = before.join();
            }
            let result = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(anyhow::Error::from).and_then(|rt| rt.block_on(run(&profile, &shared, inputs)));
            let _ = std::fs::remove_dir_all(&profile);
            let mut shared = shared.lock().unwrap_or_else(|e| e.into_inner());
            shared.running = false;
            shared.frame.clear();
            if let Err(e) = result {
                log::warn!("sign-in browser: {e:#}");
                shared.error = Some(format!("The browser failed: {e}"));
            }
        }));
    }

    /// Closing the channel ends the browser.
    pub fn stop(&mut self) {
        self.input = None;
    }

    pub fn input(&self, body: Value) {
        if let Some(input) = &self.input {
            let _ = input.send(body);
        }
    }
}

/// Killed however the sign-in ends, with everything it started: the command is a script
/// around the browser, so the whole process group goes.
struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = Command::new("kill").args(["-KILL", "--", &format!("-{}", self.0.id())]).status();
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

async fn run(profile: &Path, shared: &Mutex<Shared>, mut inputs: mpsc::UnboundedReceiver<Value>) -> anyhow::Result<()> {
    let _ = std::fs::remove_dir_all(profile);
    std::fs::create_dir_all(profile)?;
    // `chrt -o 0`: the player runs at real-time priority, which the browser must not share.
    let mut command = Command::new("chrt");
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    let child = command
        .args(["-o", "0", "chromium-headless-shell", "--remote-debugging-port=0", "--no-first-run", "--lang=en-US"])
        .arg(format!("--user-data-dir={}", profile.display()))
        .arg(format!("--window-size={WIDTH},{HEIGHT}"))
        .arg(format!("--host-resolver-rules={HOSTS}"))
        .arg(PAGE)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    let _browser = Running(child);
    let deadline = Instant::now() + LIFE;

    let http = reqwest::Client::builder().no_proxy().build()?;
    let mut page = None;
    for _ in 0..150 {
        tokio::time::sleep(Duration::from_millis(400)).await;
        if inputs.is_closed() {
            return Ok(());
        }
        let Ok(file) = std::fs::read_to_string(profile.join("DevToolsActivePort")) else { continue };
        let Some(port) = file.lines().next().and_then(|line| line.parse::<u16>().ok()) else { continue };
        let Ok(response) = http.get(format!("http://127.0.0.1:{port}/json/list")).send().await else { continue };
        let targets: Vec<Value> = response.json().await.unwrap_or_default();
        page = targets.iter().find(|t| t["type"] == "page").and_then(|t| t["webSocketDebuggerUrl"].as_str()).map(str::to_owned);
        if page.is_some() {
            break;
        }
    }
    let page = page.ok_or_else(|| anyhow::anyhow!("it didn't start"))?;
    let (mut socket, _) = tokio_tungstenite::connect_async(page.as_str()).await?;

    let mut id = 0u64;
    let mut ask = async |method: &str, params: Value| -> anyhow::Result<Value> {
        id += 1;
        socket.send(Message::text(json!({ "id": id, "method": method, "params": params }).to_string())).await?;
        timeout(Duration::from_secs(20), async {
            while let Some(message) = socket.next().await {
                let Message::Text(text) = message? else { continue };
                let mut answer: Value = serde_json::from_str(&text)?;
                if answer["id"] == id {
                    return Ok(answer["result"].take());
                }
            }
            anyhow::bail!("it closed")
        })
        .await?
    };
    ask("Emulation.setDeviceMetricsOverride", json!({ "width": WIDTH, "height": HEIGHT, "deviceScaleFactor": 1, "mobile": false })).await?;

    while Instant::now() < deadline {
        match timeout(Duration::from_millis(700), inputs.recv()).await {
            Ok(Some(first)) => {
                // All that has queued up, before the next picture.
                let mut next = Some(first);
                while let Some(body) = next {
                    for (method, params) in commands(&body) {
                        ask(method, params).await?;
                    }
                    next = inputs.try_recv().ok();
                }
            }
            Ok(None) => return Ok(()),
            Err(_) => {}
        }
        let cookies = ask("Network.getCookies", json!({ "urls": ["https://open.spotify.com/"] })).await?;
        let cookies: Vec<(&str, &str)> = cookies["cookies"].as_array().into_iter().flatten().filter_map(|c| Some((c["name"].as_str()?, c["value"].as_str()?))).collect();
        if let Some((_, value)) = cookies.iter().find(|(name, _)| *name == "sp_dc") {
            shared.lock().unwrap_or_else(|e| e.into_inner()).cookie = Some((*value).to_owned());
            return Ok(());
        }
        let picture = ask("Page.captureScreenshot", json!({ "format": "jpeg", "quality": 60 })).await?;
        if let Some(data) = picture["data"].as_str() {
            let bytes = base64::engine::general_purpose::STANDARD.decode(data)?;
            let mut shared = shared.lock().unwrap_or_else(|e| e.into_inner());
            if shared.frame != bytes {
                shared.frame = bytes;
                shared.seq += 1;
            }
        }
    }
    anyhow::bail!("the sign-in took too long")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dashboard_input_becomes_browser_commands() {
        let click = commands(&json!({ "action": "click", "x": 9000, "y": 5 }));
        assert_eq!(click.len(), 2);
        assert_eq!(click[0].1["x"], 400.0);
        assert_eq!(commands(&json!({ "action": "key", "key": "Enter" }))[0].1["text"], "\r");
        assert!(commands(&json!({ "action": "key", "key": "F12" })).is_empty());
        assert!(commands(&json!({ "action": "navigate" })).is_empty());
    }

    /// Needs the browser and the internet: run on the Pi with `--ignored`.
    #[test]
    #[ignore]
    fn shows_the_sign_in_page() {
        let mut browser = Browser::default();
        browser.start(&std::env::temp_dir());
        let wait = |shared: &Mutex<Shared>, after: u64| {
            for _ in 0..120 {
                std::thread::sleep(Duration::from_millis(500));
                let s = shared.lock().unwrap();
                assert_eq!(s.error, None);
                if s.seq > after && !s.frame.is_empty() {
                    return (s.seq, s.frame.clone());
                }
            }
            panic!("no picture");
        };
        let (seq, _) = wait(&browser.shared, 0);
        std::thread::sleep(Duration::from_secs(8));
        browser.input(json!({ "action": "click", "x": 200, "y": 244 }));
        browser.input(json!({ "action": "text", "text": "someone" }));
        std::thread::sleep(Duration::from_secs(4));
        let (_, frame) = wait(&browser.shared, seq);
        std::fs::write(std::env::temp_dir().join("signin-test.jpg"), frame).unwrap();
        browser.stop();
        std::thread::sleep(Duration::from_secs(2));
        assert!(!browser.shared.lock().unwrap().running);
    }
}
