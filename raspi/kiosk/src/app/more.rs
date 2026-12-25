//! What the web page's library.js and social.js add: pins to Listen again, suggested songs, hidden
//! sections of Home, and writing and liking comments.

use super::*;
use crate::settings::Comment;

impl App {
    /// A line more on the menu that is open: what it says is known only once the player has answered.
    fn menu_add(&mut self, label: &str, act: Act) {
        let choices = self.ui.get_choices();
        let Some(list) = choices.as_any().downcast_ref::<VecModel<Choice>>() else { return };
        let y = list.row_count().checked_sub(1).and_then(|n| list.row_data(n)).map_or(0.0, |c| c.y + 38.0);
        self.menu.push(act);
        list.push(Choice { icon: crate::icons::of(label).into(), label: label.into(), y, ..Default::default() });
    }

    /// Puts "Pin to Listen again", or the way back, on the menu just opened.
    pub(super) fn offer_pin(&mut self, kind: &'static str, id: String) {
        if self.signed_in != Some(true) {
            return;
        }
        let step = self.step;
        let path = format!("speeddial?kind={kind}&id={}", enc(&id));
        self.away(move |api| api.ask(&path, None), move |a, answer| {
            let Ok(data) = answer else { return };
            let Some(pinned) = data["pinned"].as_bool() else { return };
            if a.step == step && a.ui.get_menu() {
                a.menu_add(if pinned { "Unpin from Listen again" } else { "Pin to Listen again" }, Act::PinAgain(kind, id, !pinned));
            }
        });
    }

    pub(super) fn pin_again(&mut self, kind: &'static str, id: String, pin: bool) {
        self.say("Saving…");
        self.away(move |api| api.ask("speeddial", Some(&json!({ "kind": kind, "id": id, "pin": pin }))), move |a, answer| match answer {
            Ok(_) => {
                a.say(if pin { "Pinned to Listen again" } else { "Unpinned from Listen again" });
                a.kept.remove("home");
            }
            Err(why) => a.say(&why.text()),
        });
    }

    /// Under one's playlist: what could go into it. Asked again by its Refresh.
    pub(super) fn suggest_songs(&mut self, id: String) {
        let load = self.load.load(Ordering::Relaxed);
        let path = format!("suggestions?id={}", enc(&id));
        self.away(move |api| api.ask(&path, None), move |a, answer| {
            if a.load.load(Ordering::Relaxed) != load {
                return;
            }
            let data = match answer {
                Ok(data) => data,
                Err(why) => return a.say(&why.text()),
            };
            let cells: Vec<Cell> = data["tracks"].as_array().into_iter().flatten().map(|v| pages::song(v, "song")).collect();
            if cells.is_empty() {
                return;
            }
            a.suggested = cells.iter().map(|c| c.id.to_string()).collect();
            let pills = if data["more"].is_null() || data["more"] == false { Vec::new() } else { vec![cell("suggested", "", "Refresh")] };
            let shelf = Block::Shelf { title: "Suggested songs".into(), over: String::new(), pills, cells, songs: true, dial: false, at: 0 };
            a.page.blocks.retain(|b| !matches!(b, Block::Shelf { title, .. } if title == "Suggested songs"));
            a.page.blocks.push(shelf);
            a.layout();
        });
    }

    pub(super) fn hide_section(&mut self, title: &str, hide: bool) {
        self.side.hide_section(title, hide);
        self.live.home_hidden = self.side.home_hidden.clone();
        self.kept.remove("home");
        if hide {
            self.page.blocks.retain(|b| !matches!(b, Block::Shelf { title: t, .. } if t == title));
            self.layout();
            self.say(&format!("{title} is hidden. To bring it back, see Settings, Content & ratings."));
        } else {
            self.redraw();
            if self.place().kind == "home" {
                self.open_page(false);
            }
        }
    }

    pub(super) fn keep_name(&mut self, name: String) {
        self.side.keep_name(name);
        self.live.name = self.side.name.clone();
        if self.place().kind == "together" {
            self.page = settings::together(&self.live.jam, &self.live.address, &self.live.name);
            self.layout();
        }
    }

    fn show_comments(&mut self) {
        if self.place().kind == "comments" {
            self.page.blocks = settings::comments(&self.comments);
            self.layout();
        }
    }

    pub(super) fn comment(&mut self, what: Comment) {
        match what {
            Comment::Write { path, params, ask } => self.ask_for(&ask, "", "Post", Act::Write(path, params)),
            Comment::Like(n) => {
                let c = &self.comments["items"][n];
                let liked = c["liked"] == true;
                let Some(action) = c[if liked { "unlike" } else { "like" }].as_str().map(str::to_owned) else { return self.say("Sign in to like comments.") };
                let load = self.load.load(Ordering::Relaxed);
                self.away(move |api| api.ask("comments/like", Some(&json!({ "action": action }))), move |a, answer| match answer {
                    Ok(_) => {
                        // Another page, or another order, may be up by now.
                        if a.load.load(Ordering::Relaxed) == load && let Some(c) = a.comments["items"].get_mut(n) {
                            c["liked"] = json!(!liked);
                            a.show_comments();
                        }
                    }
                    Err(why) => a.say(&why.text()),
                });
            }
            Comment::More(n) => {
                let c = &self.comments["items"][n];
                // A "Show more" gives way to what it brings; replies go under their comment.
                let replace = c["more"].is_string();
                let Some(token) = c[if replace { "more" } else { "replies_token" }].as_str().map(str::to_owned) else { return };
                self.load_comments(token, Some((n, replace)));
            }
            Comment::Sort(token) => self.load_comments(token, None),
        }
    }

    fn load_comments(&mut self, token: String, at: Option<(usize, bool)>) {
        self.say("Loading…");
        let load = self.load.load(Ordering::Relaxed);
        let path = format!("comments?token={}", enc(&token));
        self.away(move |api| api.ask(&path, None), move |a, answer| {
            if a.load.load(Ordering::Relaxed) != load {
                return;
            }
            a.unsay();
            match answer {
                Ok(mut data) => {
                    let new = data["items"].as_array().cloned().unwrap_or_default();
                    if let Some((n, replace)) = at {
                        let Some(items) = a.comments["items"].as_array_mut() else { return };
                        // Not if another order has taken its place.
                        if items.get(n).is_none_or(|c| c[if replace { "more" } else { "replies_token" }] != token.as_str()) {
                            return;
                        }
                        if !replace {
                            items[n]["replies_token"] = Value::Null;
                        }
                        items.splice(if replace { n..n + 1 } else { n + 1..n + 1 }, new);
                    } else if let (Some(all), Some(part)) = (a.comments.as_object_mut(), data.as_object_mut()) {
                        // A sort's page may not repeat the box's key and the tokens.
                        all.extend(std::mem::take(part));
                    }
                    a.show_comments();
                }
                Err(why) => a.say(&why.text()),
            }
        });
    }

    pub(super) fn write_comment(&mut self, path: &'static str, params: String, text: String) {
        if text.is_empty() {
            return;
        }
        self.say("Posting…");
        self.away(move |api| api.ask(path, Some(&json!({ "params": params, "text": text }))), move |a, answer| match answer {
            Ok(_) => {
                a.say("Posted");
                if path == "comments/post" && a.place().kind == "comments" {
                    a.open_page(true);
                }
            }
            Err(why) => a.say(&why.text()),
        });
    }
}
