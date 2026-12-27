//! The app's core without a screen: it plays through this machine's sound card and serves
//! its own web page (web/) to control it, on AERI_HOST:AERI_PORT (0.0.0.0:8766), behind
//! the password in AERI_PASSWORD. Built with `--no-default-features --features headless`.
// Much of the core only serves the interface.
#![allow(dead_code, unused_imports)]

// First: its tr! is used everywhere after.
#[macro_use]
mod i18n;
mod appicon;
mod autostart;
mod fullscreen;
mod dash;
mod hls;
// Pi fork: a copy kept in raspi/ (see raspi/README.md).
#[path = "../raspi/src/proxy.rs"]
mod proxy;
mod quality;
mod recap;
mod renderer;
mod rtss;
mod airplay;
mod chromecast;
mod art;
// Pi fork: audio.rs with the output-rate change, a copy kept in raspi/ (see raspi/README.md).
#[path = "../raspi/src/audio.rs"]
mod audio;
mod awake;
mod backdrop;
// Pi fork: a copy kept in raspi/ (see raspi/README.md).
#[path = "../raspi/src/backend.rs"]
mod backend;
mod bidi;
mod audio_cache;
mod cache;
mod canvas;
mod covers;
mod deeplink;
mod dns;
mod destination;
mod discord;
mod elsewhere;
// Pi fork: a copy kept in raspi/ (see raspi/README.md).
#[path = "../raspi/src/downloads.rs"]
mod downloads;
mod images;
mod jam;
mod japanese;
mod innertube;
mod jsc;
mod heatmap;
mod history;
mod hook;
// Pi fork: a copy kept in raspi/ (see raspi/README.md).
#[path = "../raspi/src/lastfm.rs"]
mod lastfm;
mod scrobble_store;
#[cfg(test)]
mod scrobble_tests;
mod link;
mod listenbrainz;
mod locale;
mod lookups;
mod lyrics;
mod lyrics_cache;
mod m4a;
mod mp3;
mod model;
mod node;
mod notify;
mod occluded;
mod open;
mod opus;
// Pi fork: a copy kept in raspi/ (see raspi/README.md).
#[path = "../raspi/src/playlist_export.rs"]
mod playlist_export;
mod preset;
mod recognize;
mod remote;
mod shader;
mod sing;
mod sources;
mod sponsorblock;
mod stream;
mod theme;
mod themes_site;
mod transfer;
mod translate;
mod tv;
mod trim;
mod update;
mod video;
mod waveform;
mod webmusic;
mod ytdlp;
mod ytm;
mod vault;
mod ytmapi;
// The Raspberry Pi player: everything of its own lives in raspi/.
#[path = "../raspi/src/player.rs"]
mod player;

// What the core asks of the parts left out.
mod login {
    pub fn forget(profile_dir: &std::path::Path) {
        let _ = std::fs::remove_dir_all(profile_dir);
    }
}
// Aeri Link is left out; only its note of the saved sources is kept up, as src/sources.rs expects.
mod aerilink {
    pub fn drop_saved_sources(data_dir: &std::path::Path) -> anyhow::Result<()> {
        if !data_dir.join("link.json").exists() {
            return Ok(());
        }
        crate::vault::set("link-sources", data_dir, b"null")
    }

    #[cfg(test)]
    pub fn saved_sources(data_dir: &std::path::Path) -> Option<serde_json::Value> {
        serde_json::from_slice::<Option<_>>(&crate::vault::get("link-sources", data_dir)?).ok()?
    }
}
mod ui {
    pub fn picking<T>(pick: impl FnOnce() -> T) -> T {
        pick()
    }
}
mod turnstile {
    pub fn obtain(_profile_dir: std::path::PathBuf) -> anyhow::Result<String> {
        anyhow::bail!("this check needs a browser window")
    }
}

pub fn unix_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

pub fn unix_secs() -> u64 {
    unix_ms() / 1000
}

pub fn wayland_session() -> bool {
    false
}

pub fn data_dir() -> std::path::PathBuf {
    if let Some(d) = std::env::var_os("YTM_DATA_DIR") {
        return d.into();
    }
    directories::ProjectDirs::from("", "", "ytm-rs").expect("no home directory").data_dir().to_path_buf()
}

fn main() -> anyhow::Result<()> {
    player::main()
}
