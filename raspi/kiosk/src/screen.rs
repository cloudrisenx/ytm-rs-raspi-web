//! The screen itself: whether one is plugged in (nothing is drawn or loaded until there is), what it
//! says of its size, and how much of it the picture uses.

use std::path::Path;
use std::time::Duration;

use serde_json::{Value, json};

use crate::api::data_file;

const DRM: &str = "/sys/class/drm";
const EVERY: Duration = Duration::from_secs(2);

/// Whether a screen is plugged in. True where that can't be told.
fn connected(drm: &Path) -> bool {
    let statuses = std::fs::read_dir(drm).into_iter().flatten().flatten().filter(|c| !c.file_name().to_string_lossy().contains("Writeback"));
    let statuses: Vec<String> = statuses.filter_map(|c| std::fs::read_to_string(c.path().join("status")).ok()).collect();
    statuses.is_empty() || statuses.iter().any(|s| s.trim() != "disconnected")
}

/// Returns once there is a screen. Unplugged later, the program ends, which gives back all it
/// holds; systemd starts it again and it waits here, so the next screen also gets its own size.
pub fn wait() {
    let straight = match std::env::var("SLINT_BACKEND") {
        Ok(backend) => backend.starts_with("linuxkms"),
        Err(_) => std::env::var_os("WAYLAND_DISPLAY").is_none() && std::env::var_os("DISPLAY").is_none(),
    };
    // In a window or in cage (VNC) the screen isn't this program's to watch.
    if !straight {
        return;
    }
    let drm = Path::new(DRM);
    if !connected(drm) {
        eprintln!("No screen is plugged in. Waiting for one.");
        while !connected(drm) {
            std::thread::sleep(EVERY);
        }
    }
    std::thread::spawn(move || {
        let mut gone = 0;
        // Three in a row: a screen that changes its input or wakes up can be away for a moment.
        while gone < 3 {
            std::thread::sleep(EVERY);
            gone = if connected(drm) { 0 } else { gone + 1 };
        }
        eprintln!("The screen was unplugged.");
        std::process::exit(0);
    });
}

/// What the screen says of its size.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub enum Own {
    /// No HDMI screen to ask: a window, or the Pi's own touchscreen, which never cuts anything off.
    #[default]
    Unknown,
    /// An HDMI screen that tells nothing.
    Silent,
    Told(u32, u32),
}

/// Of the first HDMI screen plugged in.
fn told(drm: &Path) -> Own {
    let mut plugs: Vec<_> = std::fs::read_dir(drm).into_iter().flatten().flatten().filter(|c| c.file_name().to_string_lossy().contains("HDMI")).map(|c| c.path()).collect();
    plugs.sort();
    let Some(plug) = plugs.iter().find(|p| std::fs::read_to_string(p.join("status")).is_ok_and(|s| s.trim() == "connected")) else { return Own::Unknown };
    let edid = std::fs::read(plug.join("edid")).unwrap_or_default();
    // "PIT" is the maker in the stand-in that raspi/hdmi-sound gives the Pi for a TV without one.
    if edid.len() < 128 || edid[8..10] == [0x41, 0x34] {
        return Own::Silent;
    }
    // The first detailed timing is the screen's own mode.
    let size = |low: usize, high: usize| u32::from(edid[low]) | u32::from(edid[high] >> 4) << 8;
    match (size(56, 58), size(59, 61)) {
        (0, _) | (_, 0) => Own::Silent,
        (w, h) => Own::Told(w, h),
    }
}

pub fn own() -> Own {
    told(Path::new(DRM))
}

/// How much of the screen the picture uses, in percent, and how far from the middle it is, in half
/// percents. A TV can cut the edges off, and nothing tells the Pi that it does.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Fit {
    pub w: i32,
    pub h: i32,
    pub x: i32,
    pub y: i32,
}

impl Default for Fit {
    fn default() -> Self {
        Self { w: 100, h: 100, x: 0, y: 0 }
    }
}

impl Fit {
    /// Inside the screen, and large enough to be used.
    fn kept(self) -> Self {
        let (w, h) = (self.w.clamp(80, 100), self.h.clamp(80, 100));
        Self { w, h, x: self.x.clamp(w - 100, 100 - w), y: self.y.clamp(h - 100, 100 - h) }
    }

    pub fn by(self, what: &str) -> Self {
        let Self { w, h, x, y } = self;
        match what {
            // Both or neither, so that one doesn't catch up with the other at an end.
            "smaller" if w.min(h) > 80 => Self { w: w - 1, h: h - 1, ..self },
            "larger" if w.max(h) < 100 => Self { w: w + 1, h: h + 1, ..self },
            "narrower" => Self { w: w - 1, ..self },
            "wider" => Self { w: w + 1, ..self },
            "lower" => Self { h: h - 1, ..self },
            "taller" => Self { h: h + 1, ..self },
            "left" => Self { x: x - 1, ..self },
            "right" => Self { x: x + 1, ..self },
            "up" => Self { y: y - 1, ..self },
            "down" => Self { y: y + 1, ..self },
            "whole" => Self::default(),
            _ => self,
        }
        .kept()
    }

    fn read(text: &str) -> Option<Self> {
        let all: Value = serde_json::from_str(text).ok()?;
        let n = |key: &str| all[key].as_i64().and_then(|n| i32::try_from(n).ok());
        Some(Self { w: n("width")?, h: n("height")?, x: n("x")?, y: n("y")? }.kept())
    }

    /// As it was last confirmed on this Pi; None before that.
    pub fn load() -> Option<Self> {
        Self::read(&std::fs::read_to_string(data_file(FILE)?).ok()?)
    }

    pub fn save(self) -> std::io::Result<()> {
        let file = data_file(FILE).ok_or_else(|| std::io::Error::other("There is no home folder."))?;
        // Whole or not at all: the Pi can lose its power at any time.
        let new = file.with_extension("new");
        std::fs::write(&new, json!({ "width": self.w, "height": self.h, "x": self.x, "y": self.y }).to_string())?;
        std::fs::rename(new, file)
    }
}

const FILE: &str = "kiosk-screen.json";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_screen_is_there_when_a_connector_says_so() {
        let dir = std::env::temp_dir().join(format!("aeri-kiosk-drm-{}", std::process::id()));
        let set = |name: &str, status: &str| {
            std::fs::create_dir_all(dir.join(name)).unwrap();
            std::fs::write(dir.join(name).join("status"), status).unwrap();
        };
        assert!(connected(&dir));
        std::fs::create_dir_all(dir.join("card0")).unwrap();
        set("card0-Writeback-1", "unknown\n");
        set("card0-HDMI-A-1", "disconnected\n");
        assert!(!connected(&dir));
        set("card0-HDMI-A-1", "connected\n");
        assert!(connected(&dir));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_tv_without_a_size_of_its_own() {
        let dir = std::env::temp_dir().join(format!("aeri-kiosk-edid-{}", std::process::id()));
        let plug = dir.join("card1-HDMI-A-1");
        std::fs::create_dir_all(&plug).unwrap();
        std::fs::write(plug.join("status"), "disconnected\n").unwrap();
        assert_eq!(told(&dir), Own::Unknown);
        std::fs::write(plug.join("status"), "connected\n").unwrap();
        assert_eq!(told(&dir), Own::Silent);
        let mut edid = vec![0; 256];
        (edid[8], edid[9]) = (0x10, 0xac);
        (edid[56], edid[58], edid[59], edid[61]) = (0x80, 0x70, 0x38, 0x40);
        std::fs::write(plug.join("edid"), &edid).unwrap();
        assert_eq!(told(&dir), Own::Told(1920, 1080));
        (edid[8], edid[9]) = (0x41, 0x34);
        std::fs::write(plug.join("edid"), &edid).unwrap();
        assert_eq!(told(&dir), Own::Silent);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_picture_stays_on_the_screen() {
        let all = |fit: Fit, what: &[&str]| what.iter().fold(fit, |f, w| f.by(w));
        // Nowhere to go while all of the screen is used.
        assert_eq!(all(Fit::default(), &["left", "down", "larger"]), Fit::default());
        let fit = all(Fit::default(), &["smaller", "smaller", "narrower", "right", "right", "right", "right"]);
        assert_eq!(fit, Fit { w: 97, h: 98, x: 3, y: 0 });
        // Larger again, it moves back in.
        assert_eq!(all(fit, &["wider", "wider"]), Fit { w: 99, h: 98, x: 1, y: 0 });
        assert_eq!(all(Fit::default(), &["smaller"; 60]), Fit { w: 80, h: 80, x: 0, y: 0 });
        assert_eq!(fit.by("whole"), Fit::default());
        assert_eq!(Fit::read(r#"{"width":10,"height":95,"x":-90,"y":2}"#), Some(Fit { w: 80, h: 95, x: -20, y: 2 }));
        assert_eq!(Fit::read("{"), None);
    }
}
