//! Spotify playlists moved to YouTube Music from the web page: the app's transfer
//! (transfer/), shown and driven as ui/transfer.rs does. Keeping them in sync is a setting (web_social.rs).

use serde_json::{Value, json};

use super::Player;
use crate::transfer::{Account, Decision, Dest, Phase, Search, spotify::Source};

impl Player {
    pub(crate) fn spotify(&self) -> Value {
        self.transfer.ensure_account(&self.backend);
        let account = match &*self.transfer.account.lock().unwrap() {
            Account::Unknown | Account::Loading => json!({ "state": "loading" }),
            Account::SignedOut => json!({ "state": "out" }),
            Account::Failed(error) => json!({ "state": "failed", "error": error }),
            Account::SignedIn { name, library } => {
                let library: Vec<Value> = library.iter().map(|e| json!({ "key": e.source.key(), "name": e.name, "owner": e.owner, "count": e.count })).collect();
                json!({ "state": "in", "name": name, "library": library })
            }
        };
        let job = self.transfer.job.lock().unwrap().as_ref().map(|j| {
            let phase = match &j.phase {
                Phase::Reading => "reading",
                Phase::Searching => "searching",
                Phase::Checking => "checking",
                Phase::Review => "review",
                Phase::Saving => "saving",
                Phase::Done => "done",
                Phase::Failed(_) => "failed",
            };
            let doubt = j.current_doubt().filter(|_| j.phase == Phase::Review).map(|at| {
                let doubt = &j.doubts[at];
                let song = &j.tracks[doubt.index];
                let candidates: Vec<Value> = doubt
                    .candidates
                    .iter()
                    .zip(&doubt.videos)
                    .map(|(t, video)| {
                        let artists: Vec<&str> = t.artists.iter().map(|a| a.name.as_str()).collect();
                        json!({ "title": t.title, "artists": artists.join(", "), "duration": t.duration, "video": video })
                    })
                    .collect();
                json!({ "at": at, "title": song.name, "artists": song.artist_line(), "duration": song.duration,
                    "current": matches!(j.results[doubt.index], Search::Unsure(_)), "candidates": candidates })
            });
            json!({
                "name": j.name,
                "phase": phase,
                "error": match &j.phase { Phase::Failed(e) => Some(e), _ => None },
                "read": j.read,
                "searched": j.searched(),
                "saving": j.saving,
                "left": j.doubts.iter().filter(|d| d.decision.is_none()).count(),
                "doubt": doubt,
                "summary": j.summary.as_ref().map(|s| json!({ "added": s.added, "duplicates": s.duplicates, "already": s.already, "playlists": s.playlists })),
            })
        });
        let resumable = self.transfer.resumable.lock().unwrap().as_ref().map(|r| {
            json!({ "key": r.source.key(), "name": r.name, "searched": r.searched, "total": r.total, "liked": r.dest == Dest::Liked })
        });
        json!({ "account": account, "job": job, "resumable": resumable })
    }

    /// `Err`: the status and why not.
    pub(crate) fn spotify_post(&mut self, path: &str, body: &Value) -> Result<(), (u16, String)> {
        let text = |key: &str| body[key].as_str().unwrap_or_default().trim().to_owned();
        let bad = |why: &str| Err((400, why.to_owned()));
        match path {
            "/api/spotify/cookie" => {
                let pasted = text("sp_dc");
                let cookie = pasted.strip_prefix("sp_dc=").unwrap_or(&pasted).split(';').next().unwrap_or_default();
                if cookie.is_empty() {
                    return bad("Paste the sp_dc value first.");
                }
                self.transfer.set_cookie(Some(cookie.to_owned()), &self.backend);
            }
            "/api/spotify/signout" => self.transfer.set_cookie(None, &self.backend),
            "/api/spotify/start" => {
                if !self.backend.signed_in_now() {
                    return Err((403, "Sign in to YouTube Music first.".to_owned()));
                }
                let from = text("source");
                let source = if from == "liked" { Source::Liked } else { Source::parse(&from).map_err(|e| (400, e.to_string()))? };
                // An empty name becomes "… (from Spotify)".
                let dest = if body["liked"] == true { Dest::Liked } else { Dest::Playlist(String::new()) };
                if self.transfer.running() {
                    return Err((409, "A transfer is running already.".to_owned()));
                }
                self.transfer.start(&self.backend, source, dest, body["resume"] == true, self.social.sync_new());
            }
            "/api/spotify/decide" => {
                let Some(at) = body["at"].as_u64() else { return bad("Which song?") };
                let decision = match (body["pick"].as_u64(), body["skip"] == true) {
                    (Some(pick), _) => Decision::Pick(pick as usize),
                    (None, true) => Decision::Skip,
                    (None, false) => Decision::Keep,
                };
                let valid = self.transfer.job.lock().unwrap().as_ref().and_then(|j| j.doubts.get(at as usize)).is_some_and(|d| match decision {
                    Decision::Pick(pick) => pick < d.candidates.len(),
                    _ => true,
                });
                if !valid {
                    return bad("That choice isn't there any more.");
                }
                self.transfer.decide(at as usize, decision);
            }
            "/api/spotify/finish" => self.transfer.finish_review(),
            "/api/spotify/cancel" => self.transfer.cancel(),
            "/api/spotify/dismiss" => self.transfer.dismiss(),
            _ => return Err((404, "Not found.".to_owned())),
        }
        Ok(())
    }
}
