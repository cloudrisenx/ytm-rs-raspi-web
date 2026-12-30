//! Select, Sort, "Find in this list", playlists made and changed, and songs carried to another
//! place: songTools, listActions and the dragging in the web page's app.js.

use super::*;
use crate::api::data_file;

/// The row of a list being carried by the mouse.
pub struct Carry {
    pub list: usize,
    /// Its row, and the one whose place it would take.
    pub from: usize,
    to: usize,
    /// The first and last rows it can go to.
    rows: (usize, usize),
    /// Where the pointer was and is, and how far the list was scrolled.
    began: f32,
    at: f32,
    scroll: f32,
    /// The list's top and height on the screen.
    frame: (f32, f32),
}

const SORTS: &str = "kiosk-sorts.json";
/// A song's row.
const ROW: f32 = 62.0;

pub fn sorts() -> HashMap<String, String> {
    data_file(SORTS).and_then(|f| std::fs::read(f).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// Where a row carried `by` units from row `from` lands.
fn landing(from: usize, by: f32, (first, last): (usize, usize)) -> usize {
    (from as i64 + (by / ROW).round() as i64).clamp(first as i64, last as i64) as usize
}

impl App {
    /// What this page's list is sorted and searched with, as the web page decides it.
    pub(super) fn add_tools(&mut self, place: &Place, data: &Value) {
        let songs = !self.page.songs().is_empty();
        let tools = |key: String, own, newest, cards| Some(Tools { key, own, newest, cards });
        self.page.description = data["description"].as_str().unwrap_or_default().into();
        self.page.tools = match place.kind.as_str() {
            "playlist" if songs && place.id == "LM" => tools(place.id.clone(), "Recently liked", true, false),
            "playlist" if songs => tools(place.id.clone(), "Custom order", false, false),
            "album" if songs => tools(String::new(), "Custom order", false, false),
            "library" if songs => {
                let own = match place.id.as_str() {
                    "liked" => "Recently liked",
                    "history" | "cached" => "Recently played",
                    "downloads" => "Newest first",
                    _ => "Recently added",
                };
                tools(format!("library-{}", place.id), own, true, false)
            }
            "library" if self.page.blocks.iter().any(|b| matches!(b, Block::Wrap(_))) => tools(place.id.clone(), "Recent", false, true),
            _ => None,
        };
        self.page.sort = self.page.tools.as_ref().and_then(|t| self.sorts.get(&t.key)).cloned().unwrap_or_default();
    }

    pub(super) fn sort_menu(&mut self) {
        let Some(tools) = &self.page.tools else { return };
        let lines = tools.choices().into_iter().map(|(sort, name)| (self.page.sort == sort, "", name.to_owned(), Act::Sort(tools.key.clone(), sort))).collect();
        let g = self.ui.global::<G>();
        let (x, y) = (g.get_press_x(), g.get_press_y());
        self.open_menu("Sort", "", lines, x, y);
    }

    pub(super) fn sort(&mut self, key: String, sort: &str) {
        self.page.sort = sort.into();
        if sort.is_empty() {
            self.sorts.remove(&key);
        } else {
            self.sorts.insert(key, sort.into());
        }
        // Only a choice to lose if this fails.
        if let Some(file) = data_file(SORTS) {
            let _ = std::fs::write(file, json!(self.sorts).to_string());
        }
        self.layout();
    }

    pub fn found(&mut self) {
        self.page.find = self.ui.global::<G>().get_find().into();
        // Nothing stays picked that can't be seen.
        if let Some(picks) = &mut self.page.picked {
            picks.clear();
        }
        self.layout();
    }

    pub fn find_done(&mut self) {
        self.ui.invoke_leave();
        self.ui.set_keyboard(false);
    }

    /// The songs' ids in the order shown, whether found or not.
    pub(super) fn ordered(&self) -> Vec<String> {
        let songs = self.page.songs();
        lists::order(songs, &self.page.sort).into_iter().map(|i| songs[i].id.to_string()).collect()
    }

    /// From a song on, in the order shown: a sorted list is told to the player whole.
    pub(super) fn start(&mut self, id: &str) {
        // Named, so the player knows how far this playlist was played.
        let list = (self.place().kind == "playlist").then(|| self.place().id.clone());
        let ids = if self.page.sort.is_empty() { Vec::new() } else { self.ordered() };
        match ids.iter().position(|s| s == id) {
            Some(at) => {
                // The player takes 5,000.
                let from = if ids.len() > 5000 { at } else { 0 };
                let body = json!({ "ids": ids[from..ids.len().min(from + 5000)], "index": at - from, "list": list });
                self.post("play_list", body);
            }
            None => self.send(Post { path: "play".into(), body: json!({ "id": id, "list": list }), or: Some(("radio", json!({ "id": id }))), ..Default::default() }),
        }
    }

    // Picking.

    pub(super) fn select(&mut self) {
        self.page.picked = match self.page.picked {
            Some(_) => None,
            None => Some(HashSet::new()),
        };
        if self.page.picked.is_some() && self.queue_picks.is_some() {
            self.queue_select();
        }
        self.last_pick = usize::MAX;
        self.layout();
    }

    /// With Shift, all from the last one to here.
    pub(super) fn pick_song(&mut self, at: usize) {
        let shown = lists::shown(self.page.songs(), &self.page.sort, &self.page.find);
        let run = self.ui.global::<G>().get_shift().then(|| Some((shown.iter().position(|&i| i == self.last_pick)?, shown.iter().position(|&i| i == at)?))).flatten();
        let Some(picks) = &mut self.page.picked else { return };
        match run {
            Some((a, b)) => picks.extend(&shown[a.min(b)..=a.max(b)]),
            None if !picks.remove(&at) => {
                picks.insert(at);
            }
            None => {}
        }
        self.last_pick = at;
        self.layout();
    }

    pub fn queue_select(&mut self) {
        self.queue_picks = match self.queue_picks {
            Some(_) => None,
            None => Some(HashSet::new()),
        };
        if self.queue_picks.is_some() && self.page.picked.is_some() {
            self.select();
        }
        self.queue_marks();
    }

    pub(super) fn pick_queued(&mut self, at: usize) {
        let run = self.ui.global::<G>().get_shift() && self.last_pick < self.queue.len();
        let Some(picks) = &mut self.queue_picks else { return };
        if run {
            picks.extend(at.min(self.last_pick)..=at.max(self.last_pick));
        } else if !picks.remove(&at) {
            picks.insert(at);
        }
        self.last_pick = at;
        self.queue_marks();
    }

    /// The rings and ticks of the queue, and the bar that goes with them.
    pub(super) fn queue_marks(&mut self) {
        if self.queue.is_empty() {
            self.queue_picks = None;
        }
        for (i, row) in self.lists[QUEUE].rows.iter().enumerate() {
            let pick = self.queue_picks.as_ref().map_or(0, |p| 1 + i32::from(p.contains(&i)));
            if let Some(c) = row.cells.row_data(0).filter(|c| c.pick != pick) {
                row.cells.set_row_data(0, Cell { pick, ..c });
            }
        }
        self.ui.set_queue_picking(self.queue_picks.is_some());
        self.picks_bar();
    }

    /// The songs picked, in the order they stand.
    fn picked_songs(&self) -> Vec<Cell> {
        match (&self.queue_picks, &self.page.picked) {
            (Some(picks), _) => self.lists[QUEUE].rows.iter().enumerate().filter(|(i, _)| picks.contains(i)).filter_map(|(_, r)| r.cells.row_data(0)).collect(),
            (None, Some(picks)) => {
                let songs = self.page.songs();
                lists::shown(songs, &self.page.sort, &self.page.find).into_iter().filter(|i| picks.contains(i)).map(|i| songs[i].clone()).collect()
            }
            _ => Vec::new(),
        }
    }

    fn all_picked(&self) -> bool {
        let n = self.picked_songs().len();
        let all = if self.queue_picks.is_some() { self.queue.len() } else { lists::shown(self.page.songs(), "", &self.page.find).len() };
        n > 0 && n == all
    }

    fn all_liked(&self, songs: &[Cell]) -> bool {
        !songs.is_empty() && songs.iter().all(|s| self.ratings.get(s.id.as_str()).is_some_and(|r| r == "like"))
    }

    /// What can be done with the songs picked, over the foot of the screen.
    pub(super) fn picks_bar(&mut self) {
        let queue = self.queue_picks.is_some();
        self.ui.set_picking(queue || self.page.picked.is_some());
        if !self.ui.get_picking() {
            return;
        }
        let songs = self.picked_songs();
        let tool = |kind: &str, title: &str, icon: &str| Cell { by: crate::icons::of(icon).into(), ..cell(kind, "", title) };
        let mut tools = Vec::new();
        if !songs.is_empty() {
            if self.signed_in == Some(true) {
                tools.push(Cell { on: true, ..tool("add", "Add to playlist", "Add to playlist") });
            }
            if queue {
                tools.push(tool("unqueue", "Remove from queue", "Remove from queue"));
            } else {
                if matches!(self.page.blocks.first(), Some(Block::Album { owned: true, .. })) && self.place().kind == "playlist" {
                    tools.push(tool("remove", "Remove from playlist", "Remove from playlist"));
                }
                tools.push(tool("like", if self.all_liked(&songs) { "Remove like" } else { "Like" }, "Like song"));
                tools.push(tool("queue", "Add to queue", "Add to queue"));
                tools.push(tool("download", "Download", "Download"));
            }
        }
        tools.push(tool("all", if self.all_picked() { "Select none" } else { "Select all" }, "Select all"));
        let text = match (songs.len(), queue) {
            (0, _) => "Select songs".to_owned(),
            (n, true) => format!("{n} selected"),
            (n, false) => format!("Selected: {n}"),
        };
        self.ui.set_picked(text.into());
        self.ui.set_pick_tools(ModelRc::from(Rc::new(VecModel::from(tools))));
    }

    fn end_picking(&mut self) {
        if self.queue_picks.is_some() {
            self.queue_select();
        }
        if self.page.picked.is_some() {
            self.select();
        }
    }

    pub fn pick(&mut self, what: &str) {
        let songs = self.picked_songs();
        let ids: Vec<String> = songs.iter().map(|s| s.id.to_string()).collect();
        self.step += 1;
        match what {
            "all" => {
                let none = self.all_picked();
                let shown = if self.queue_picks.is_some() { (0..self.queue.len()).collect() } else { lists::shown(self.page.songs(), "", &self.page.find) };
                if let Some(picks) = self.queue_picks.as_mut().or(self.page.picked.as_mut()) {
                    *picks = if none { HashSet::new() } else { shown.into_iter().collect() };
                }
                if self.queue_picks.is_some() { self.queue_marks() } else { self.layout() }
                return;
            }
            "unqueue" => {
                // The song playing stays: the player sees to that.
                let items: Vec<Value> = self.queue_picks.iter().flatten().filter_map(|&i| Some(json!({ "index": i, "id": self.queue.get(i)? }))).collect();
                self.post("queue/remove", json!({ "items": items }));
            }
            "add" => {
                let step = self.step;
                self.playlists(ids, step);
            }
            "remove" => self.remove_songs(&songs),
            "like" => self.like_all(ids, !self.all_liked(&songs)),
            "queue" => self.send(Post { path: "queue".into(), body: json!({ "ids": ids, "next": false }), say: "Added to queue", ..Default::default() }),
            "download" => self.send(Post { path: "download_list".into(), body: json!({ "ids": ids, "title": "" }), ..Default::default() }),
            _ => {}
        }
        self.end_picking();
    }

    /// Escape: a carried song goes back, or the picking ends. False: nothing to let go of.
    pub fn let_go(&mut self) -> bool {
        if self.carry.is_some() {
            self.drop_carry();
            return true;
        }
        let picking = self.queue_picks.is_some() || self.page.picked.is_some();
        self.end_picking();
        picking
    }

    /// One request a song; it stops at the first that fails, which says why.
    fn each(&mut self, path: &'static str, bodies: Vec<Value>, done: &'static str, then: impl FnOnce(&mut App) + Send + 'static) {
        self.say("Saving…");
        self.away(
            move |api| bodies.iter().try_for_each(|body| api.ask(path, Some(body)).map(drop)),
            move |a, answer| {
                then(a);
                a.say(&answer.err().map_or_else(|| done.to_owned(), |why| why.text()));
            },
        );
    }

    fn like_all(&mut self, ids: Vec<String>, like: bool) {
        if self.signed_in != Some(true) {
            return self.say("Sign in on your phone or computer to rate songs.");
        }
        let rating = if like { "like" } else { "none" };
        let bodies = ids.iter().map(|id| json!({ "id": id, "rating": rating })).collect();
        self.each("like", bodies, if like { "Liked" } else { "Removed from your likes" }, |a| a.hear_ratings());
    }

    fn remove_songs(&mut self, songs: &[Cell]) {
        let list = self.place().id.clone();
        let bodies = songs.iter().map(|s| json!({ "id": list, "song": s.id.as_str(), "set_id": s.set_id.as_str() })).collect();
        let load = self.load.load(Ordering::Relaxed);
        self.each("playlist/remove", bodies, "Saved", move |a| {
            a.sidebar();
            if a.load.load(Ordering::Relaxed) == load {
                a.open_page(true);
            }
        });
    }

    // Playlists.

    /// The menu "Add to playlist", for one song or many.
    pub(super) fn playlists(&mut self, songs: Vec<String>, step: u64) {
        let (x, y) = (self.ui.get_menu_x(), self.ui.get_menu_y());
        let (x, y) = if x > 0.0 { (x, y) } else { (self.ui.global::<G>().get_press_x(), self.ui.global::<G>().get_press_y()) };
        self.away(
            |api| api.ask("library", None),
            move |a, answer| match answer {
                Ok(_) if a.step != step => {}
                Ok(data) => {
                    let mut lines = vec![(false, "New playlist", "+ New playlist".to_owned(), Act::NewPlaylist(songs.clone()))];
                    // Only those of YouTube Music can be saved to it.
                    let saved: Vec<String> = songs.iter().filter(|id| !id.starts_with("local-")).cloned().collect();
                    let note = if saved.len() < songs.len() { ". Only songs from YouTube Music can be saved." } else { "" };
                    lines.extend(data["playlists"].as_array().into_iter().flatten().map(|p| {
                        let title = p["title"].as_str().unwrap_or_default().to_owned();
                        let act = if saved.is_empty() {
                            Act::Post(Post { path: "add_to_playlist".into(), body: json!({ "playlist": p["id"], "id": songs.first() }), ..Default::default() })
                        } else if songs.len() == 1 {
                            Act::Slow("add_to_playlist", json!({ "playlist": p["id"], "id": saved[0] }), format!("Saved to {title}"))
                        } else {
                            Act::Slow("add_to_playlist", json!({ "playlist": p["id"], "ids": saved }), format!("Saved to {title}{note}"))
                        };
                        (false, "", title, act)
                    }));
                    a.open_menu("Add to playlist", "", lines, x, y);
                }
                Err(why) => a.say(&why.text()),
            },
        );
    }

    pub fn new_playlist(&mut self, songs: Vec<String>) {
        self.ask_for("Name of the new playlist", "", "Create", Act::Create(songs));
    }

    pub(super) fn create_playlist(&mut self, songs: Vec<String>) {
        let title = self.ui.get_answer().trim().to_owned();
        self.ui.set_asks(false);
        if title.is_empty() {
            return;
        }
        let ids: Vec<String> = songs.iter().filter(|id| !id.starts_with("local-")).cloned().collect();
        let note = if ids.len() < songs.len() { ". Only songs from YouTube Music can be saved." } else { "" };
        let song = if ids.len() == 1 { Some(ids[0].clone()) } else { None };
        self.say("Saving…");
        let name = title.clone();
        self.away(
            move |api| {
                let made = api.ask("playlist/create", Some(&json!({ "title": name, "song": song })))?;
                if ids.len() > 1 {
                    api.ask("add_to_playlist", Some(&json!({ "playlist": made["id"], "ids": ids })))?;
                }
                Ok::<_, Failed>(())
            },
            move |a, answer| {
                a.say(&answer.map_or_else(|why| why.text(), |()| format!("Made {title}{note}")));
                a.sidebar();
                if a.place().kind == "library" {
                    a.open_page(true);
                }
            },
        );
    }

    // Carrying a song to another place.

    /// `how`: 0 on its way, 1 dropped, 2 given up. `y`: where the pointer is.
    pub fn drag(&mut self, list: usize, row: usize, y: f32, how: i32, x: f32) {
        if self.carry.is_none() {
            // Any song can go onto a playlist of the side menu; only some lists can be put in another order.
            let sorts = self.can_carry(list);
            if how != 0 || !(sorts || (list == PAGE || list == QUEUE) && self.signed_in == Some(true)) {
                return;
            }
            let rows = &self.lists[list].rows;
            let of = |r: &Row| r.kind == Kind::Song && rows.get(row).is_some_and(|own| own.block == r.block);
            let (Some(first), Some(last), Some(c)) = (rows.iter().position(of), rows.iter().rposition(of), rows.get(row).and_then(|r| r.cells.row_data(0))) else { return };
            let (first, last) = if sorts { (first, last) } else { (row, row) };
            self.carry = Some(Carry { list, from: row, to: row, rows: (first, last), began: y, at: y, scroll: self.lists[list].y, frame: (0.0, 0.0) });
            let g = self.ui.global::<G>();
            g.set_drag_cell(c);
            g.set_drag_list(list as i32);
            g.set_drag_from(row as i32);
            self.carried();
            self.ui.global::<G>().set_dragging(true);
            self.scrolling.start(TimerMode::Repeated, Duration::from_millis(33), || with(App::drag_scroll));
            return;
        }
        if let Some(c) = &mut self.carry {
            c.at = y;
        }
        self.carried();
        let over = self.side_under(x, y);
        match (how, over) {
            (1, Some((id, title))) => {
                let song = self.carry.as_ref().and_then(|c| self.lists[c.list].rows.get(c.from)?.cells.row_data(0)).map(|c| c.id.to_string());
                self.drop_carry();
                self.unsay();
                match song {
                    Some(song) if id == "LM" => self.rate(song, "like"),
                    Some(song) => self.act(Act::Slow("add_to_playlist", json!({ "playlist": id, "id": song }), format!("Added to {title}"))),
                    None => {}
                }
            }
            (1, None) => self.land(),
            (2, _) => {
                self.drop_carry();
                self.unsay();
            }
            (_, Some((_, title))) => self.say(&format!("Add to {title}…")),
            (_, None) => self.unsay(),
        }
    }

    /// The playlist of the side menu under the pointer.
    fn side_under(&self, x: f32, y: f32) -> Option<(String, String)> {
        let top = self.ui.get_drop_top();
        // Now playing and Settings lie over the side menu.
        if self.sheet || self.ui.get_now() || x >= self.ui.get_drop_right() || y < top || y >= self.ui.get_drop_bottom() {
            return None;
        }
        let at = (y - top) / self.u() + self.lists[SIDE].y;
        let row = self.lists[SIDE].rows.iter().find(|r| at >= r.y && at < r.y + r.h)?;
        row.cells.row_data(0).map(|c| (c.id.to_string(), c.title.to_string()))
    }

    pub fn frame(&mut self, y: f32, h: f32) {
        if let Some(c) = &mut self.carry {
            c.frame = (y, h);
        }
    }

    fn can_carry(&self, list: usize) -> bool {
        match list {
            QUEUE => self.queue_picks.is_none(),
            // Only one's own whole playlist, in its own order.
            PAGE => {
                matches!(self.page.blocks.first(), Some(Block::Album { owned: true, .. })) && self.place().kind == "playlist" && !matches!(self.page.more, More::Playlist(_))
                    && self.page.sort.is_empty() && self.page.find.trim().is_empty() && self.page.picked.is_none() && self.page.songs().iter().all(|s| !s.set_id.is_empty())
            }
            _ => false,
        }
    }

    /// The carried row and the room for it, where the pointer and the scroll are now.
    fn carried(&mut self) {
        let u = self.u();
        let Some(c) = &mut self.carry else { return };
        let l = &self.lists[c.list];
        let (Some(from), Some(first), Some(last)) = (l.rows.get(c.from), l.rows.get(c.rows.0), l.rows.get(c.rows.1)) else { return };
        let by = ((c.at - c.began) / u + l.y - c.scroll).clamp(first.y - from.y, last.y - from.y);
        c.to = landing(c.from, by, c.rows);
        let g = self.ui.global::<G>();
        g.set_drag_to(c.to as i32);
        g.set_drag_y(from.y + by);
    }

    /// Near an end of the list, it scrolls along.
    fn drag_scroll(&mut self) {
        self.carried();
        let u = self.u();
        let Some(c) = &self.carry else { return };
        let ((top, h), at) = (c.frame, c.at);
        let near = 40.0 * u;
        let over = if h <= 0.0 { 0.0 } else if at < top + near { at - top - near } else if at > top + h - near { at - top - h + near } else { 0.0 };
        if over != 0.0 {
            let g = self.ui.global::<G>();
            g.set_push_list(c.list as i32);
            g.set_push((over / 3.0).clamp(-12.0 * u, 12.0 * u));
            g.set_pushes(g.get_pushes() + 1);
        }
    }

    pub(super) fn drop_carry(&mut self) {
        if self.carry.take().is_some() {
            self.scrolling.stop();
            let g = self.ui.global::<G>();
            g.set_dragging(false);
            g.set_drag_list(-1);
        }
    }

    fn land(&mut self) {
        let Some(c) = &self.carry else { return };
        let (list, row, to, first) = (c.list, c.from, c.to, c.rows.0);
        self.drop_carry();
        if row == to {
            return;
        }
        if list == QUEUE {
            let mut songs: Vec<Cell> = self.lists[QUEUE].rows.iter().filter_map(|r| r.cells.row_data(0)).collect();
            if row >= songs.len() || to >= songs.len() {
                return;
            }
            let song = songs.remove(row);
            let id = song.id.to_string();
            songs.insert(to, song);
            // Shown at once; the player's answer has the last word.
            self.queue = songs.iter().map(|s| s.id.to_string()).collect();
            self.fill(QUEUE, uniform(songs.into_iter(), Kind::Song, ROW));
            self.post("queue/move", json!({ "from": row, "to": to, "id": id }));
            return;
        }
        let (at, to) = (row - first, to - first);
        let id = self.place().id.clone();
        let Some(songs) = self.page.blocks.iter_mut().find_map(|b| if let Block::Songs(c) = b { Some(c) } else { None }) else { return };
        if at >= songs.len() || to >= songs.len() {
            return;
        }
        let song = songs.remove(at);
        let set_id = song.set_id.to_string();
        songs.insert(to, song);
        // Inserted before the song that comes after it, as the server wants it.
        let before = songs.get(to + 1).map(|s| s.set_id.to_string());
        self.layout();
        self.act(Act::Slow("playlist/move", json!({ "id": id, "set_id": set_id, "before": before }), "Saved".into()));
    }

    /// Save the queue to a playlist.
    pub fn queue_save(&mut self) {
        self.step += 1;
        let step = self.step;
        let ids = self.queue.clone();
        self.playlists(ids, step);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_carried_row_stays_in_its_list() {
        let rows = (2, 6);
        assert_eq!(landing(4, 10.0, rows), 4);
        assert_eq!(landing(4, 40.0, rows), 5);
        assert_eq!(landing(4, -1000.0, rows), 2);
        assert_eq!(landing(4, 1000.0, rows), 6);
    }
}
