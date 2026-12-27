//! The side menu's playlists: those pinned to the top, the latest first, and those kept off it.

use super::*;
use crate::api::data_file;

const FILE: &str = "kiosk-side.json";

#[derive(Default)]
pub(super) struct Side {
    /// As the library gave them.
    pub lists: Vec<Cell>,
    pins: Vec<String>,
    hidden: Vec<String>,
    pub home_hidden: Vec<String>,
    pub name: String,
    /// The waveform over the seek bar.
    pub wave: bool,
}

impl Side {
    pub fn read() -> Self {
        let saved: Value = data_file(FILE).and_then(|f| std::fs::read(f).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let list = |key: &str| saved[key].as_array().into_iter().flatten().filter_map(|v| v.as_str().map(str::to_owned)).collect();
        Self { pins: list("pins"), hidden: list("hidden"), home_hidden: list("home_hidden"), name: saved["name"].as_str().unwrap_or_default().into(), wave: saved["wave"] == true, ..Default::default() }
    }

    fn write(&self) {
        // Only a choice to lose if this fails.
        if let Some(file) = data_file(FILE) {
            let _ = std::fs::write(file, json!({ "pins": self.pins, "hidden": self.hidden, "home_hidden": self.home_hidden, "name": self.name, "wave": self.wave }).to_string());
        }
    }

    pub fn hide_section(&mut self, title: &str, hide: bool) {
        self.home_hidden.retain(|t| t != title);
        if hide {
            self.home_hidden.push(title.into());
        }
        self.write();
    }

    pub fn keep_wave(&mut self, on: bool) {
        self.wave = on;
        self.write();
    }

    pub fn keep_name(&mut self, name: String) {
        self.name = name.chars().take(40).collect();
        self.write();
    }

    /// Takes the hidden sections out of an answer about Home.
    pub fn drop_hidden(&self, data: &mut Value) {
        if let Some(sections) = data["sections"].as_array_mut() {
            sections.retain(|s| !self.home_hidden.iter().any(|t| s["title"] == t.as_str()));
        }
    }

    pub fn choices(&self, id: &str) -> [(bool, &'static str, String, Act); 2] {
        let has = |of: &[String]| of.iter().any(|i| i == id);
        let (pinned, hidden) = (has(&self.pins), has(&self.hidden));
        [
            (false, "", if pinned { "Unpin playlist" } else { "Pin playlist" }.into(), Act::Pin(id.into(), true, !pinned)),
            (false, if hidden { "\u{e23f}" } else { "\u{e23e}" }, if hidden { "Show in sidebar" } else { "Hide from sidebar" }.into(), Act::Pin(id.into(), false, !hidden)),
        ]
    }

    fn set(&mut self, id: &str, pin: bool, on: bool) {
        let list = if pin { &mut self.pins } else { &mut self.hidden };
        list.retain(|i| i != id);
        if on {
            list.insert(0, id.into());
        }
    }

    fn shown(&self) -> Vec<Cell> {
        let mut shown: Vec<Cell> = self.lists.iter().filter(|c| !self.hidden.iter().any(|i| i == c.id.as_str())).cloned().collect();
        // Stable: the rest stay as the library has them.
        shown.sort_by_key(|c| self.pins.iter().position(|i| i == c.id.as_str()).unwrap_or(usize::MAX));
        shown
    }
}

impl App {
    pub(super) fn fill_side(&mut self) {
        let rows = uniform(self.side.shown().into_iter(), Kind::Song, 54.0);
        self.fill(SIDE, rows);
    }

    pub(super) fn pin(&mut self, id: String, pin: bool, on: bool) {
        self.side.set(&id, pin, on);
        self.side.write();
        if !pin && on {
            self.say("Hidden from the sidebar. Show it again from its menu in Library, Playlists.");
        }
        self.fill_side();
    }
}

/// The three dots of a section of Home.
pub(super) fn section_menus(blocks: &mut [Block]) {
    for block in blocks {
        if let Block::Shelf { title, pills, .. } = block && !title.is_empty() {
            pills.push(cell("options", title, &format!("Options for {title}")));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pinned_playlist_comes_first_and_a_hidden_one_not_at_all() {
        let mut side = Side { lists: ["a", "b", "c"].map(|id| cell("playlist", id, id)).into(), ..Default::default() };
        side.set("b", true, true);
        side.set("c", true, true);
        side.set("a", false, true);
        assert_eq!(side.shown().iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["c", "b"]);
        side.set("c", true, false);
        assert_eq!(side.shown().iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["b", "c"]);
    }
}
