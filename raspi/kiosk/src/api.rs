//! The player's HTTP API, as the web page uses it.

use std::net::{IpAddr, TcpStream, UdpSocket};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::Value;

pub enum Failed {
    /// The player isn't there (yet).
    Away,
    /// It is there, but its key isn't, or isn't the one it takes.
    Key,
    Said(String),
}

impl Failed {
    pub fn text(self) -> String {
        match self {
            Failed::Away | Failed::Key => "Waiting for the player…".into(),
            Failed::Said(text) => text,
        }
    }
}

#[derive(Clone)]
pub struct Api {
    http: ureq::Agent,
    port: u16,
    /// What the player wrote in its folder for a screen on the same machine. Never shown or logged.
    key: Arc<Mutex<String>>,
}

/// The player's data folder, found as the player finds it.
fn folder(var: impl Fn(&str) -> Option<PathBuf>) -> Option<PathBuf> {
    var("YTM_DATA_DIR").or_else(|| Some(var("XDG_DATA_HOME").filter(|d| d.is_absolute()).or_else(|| Some(var("HOME")?.join(".local/share")))?.join("ytm-rs")))
}

/// A file in the player's data folder.
pub fn data_file(name: &str) -> Option<PathBuf> {
    folder(|name| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from)).map(|d| d.join(name))
}

fn read_key() -> String {
    data_file("kiosk.key").and_then(|f| std::fs::read_to_string(f).ok()).map(|key| key.trim().to_owned()).unwrap_or_default()
}

impl Api {
    pub fn new() -> Self {
        // Home and search can take YouTube Music long; the player itself gives up on them first.
        // No proxy, whatever the system's is: the key stays on this machine.
        let http = ureq::Agent::config_builder().http_status_as_error(false).max_redirects(0).proxy(None).timeout_global(Some(Duration::from_secs(60))).build().into();
        let port = std::env::var("AERI_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(8766);
        Self { http, port, key: Arc::default() }
    }

    pub fn bytes(&self, path: &str, body: Option<&Value>) -> Result<Vec<u8>, Failed> {
        let url = format!("http://127.0.0.1:{}/api/{path}", self.port);
        // The player may have started after this screen, or with another folder: its key is then new.
        for _ in 0..2 {
            let key = self.key.lock().unwrap().clone();
            if !key.is_empty() {
                let answer = match body {
                    Some(body) => self.http.post(&url).header("X-Aeri-Kiosk", &key).header("X-Requested-With", "aeri").header("Content-Type", "application/json").send(body.to_string()),
                    None => self.http.get(&url).header("X-Aeri-Kiosk", &key).call(),
                };
                let mut answer = answer.map_err(|_| Failed::Away)?;
                if answer.status() != 401 {
                    let ok = answer.status().is_success();
                    let bytes = answer.body_mut().read_to_vec().map_err(|_| Failed::Away)?;
                    if ok {
                        return Ok(bytes);
                    }
                    let said = serde_json::from_slice::<Value>(&bytes).ok().and_then(|v| v["error"].as_str().map(str::to_owned));
                    return Err(Failed::Said(said.unwrap_or_else(|| "The player couldn't do that.".into())));
                }
            }
            let new = read_key();
            if new.is_empty() || new == key {
                break;
            }
            *self.key.lock().unwrap() = new;
        }
        Err(Failed::Key)
    }

    pub fn ask(&self, path: &str, body: Option<&Value>) -> Result<Value, Failed> {
        self.bytes(path, body).map(|b| serde_json::from_slice(&b).unwrap_or_default())
    }

    /// Where a phone or a computer at home finds the dashboard: only if it answers there.
    pub fn address(&self) -> Option<String> {
        // Nothing is sent: it only asks which of this machine's addresses leads out.
        let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
        socket.connect("192.0.2.1:9").ok()?;
        let ip = socket.local_addr().ok()?.ip();
        if !matches!(ip, IpAddr::V4(v4) if v4.is_private()) {
            return None;
        }
        TcpStream::connect_timeout(&(ip, self.port).into(), Duration::from_secs(1)).ok()?;
        Some(format!("http://{ip}:{}", self.port))
    }
}

/// `text` as it goes into a query.
pub fn enc(text: &str) -> String {
    text.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_query_keeps_every_letter() {
        assert_eq!(enc("AC/DC é&a b"), "AC%2FDC%20%C3%A9%26a%20b");
    }

    #[test]
    fn the_key_is_looked_for_where_the_player_puts_it() {
        let with = |set: &'static [(&str, &str)]| folder(move |name| set.iter().find(|(n, _)| *n == name).map(|(_, v)| v.into()));
        assert_eq!(with(&[("HOME", "/home/pi")]), Some("/home/pi/.local/share/ytm-rs".into()));
        assert_eq!(with(&[("HOME", "/home/pi"), ("XDG_DATA_HOME", "/data")]), Some("/data/ytm-rs".into()));
        assert_eq!(with(&[("HOME", "/home/pi"), ("XDG_DATA_HOME", "not/whole")]), Some("/home/pi/.local/share/ytm-rs".into()));
        assert_eq!(with(&[("HOME", "/home/pi"), ("YTM_DATA_DIR", "/srv/aeri")]), Some("/srv/aeri".into()));
        assert_eq!(with(&[]), None);
    }
}
