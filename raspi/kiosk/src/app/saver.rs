//! The screen saver: after a while without a touch, the mouse or a key, what plays and the time,
//! dim and moving, so that nothing bright stays in one place on a TV. The screen stays on and keeps
//! its mode: the sound goes through it.

use std::io::Read as _;
use std::process::Command;
use std::sync::atomic::AtomicU64 as Stamp;

use super::*;
use crate::api::data_file;

const FILE: &str = "kiosk-saver.json";
pub const DEFAULT: u32 = 5;

/// When the screen or a key was last touched, in seconds since this program started.
static TOUCHED: Stamp = Stamp::new(0);

fn now() -> u64 {
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_secs()
}

pub fn touched() {
    TOUCHED.store(now(), Ordering::Relaxed);
}

/// Minutes of quiet before it comes; 0: never.
pub fn minutes() -> u32 {
    let kept = data_file(FILE).and_then(|f| std::fs::read(f).ok()).and_then(|b| serde_json::from_slice::<Value>(&b).ok());
    kept.and_then(|v| v["minutes"].as_u64()).map_or(DEFAULT, |m| m.min(120) as u32)
}

/// Whether an event of /dev/input is somebody: a key or button, a touch, or the mouse moved on.
/// `moved` adds up what the mouse moved, so that a mouse that only trembles counts for nothing.
fn somebody(event: &[u8], moved: &mut i32) -> bool {
    // After the time: its kind, code and value.
    let at = event.len() - 8;
    let kind = u16::from_ne_bytes([event[at], event[at + 1]]);
    let value = i32::from_ne_bytes([event[at + 4], event[at + 5], event[at + 6], event[at + 7]]);
    match kind {
        1 | 3 => true,
        2 => {
            *moved += value.abs();
            if *moved < 12 {
                return false;
            }
            *moved = 0;
            true
        }
        _ => false,
    }
}

/// Watches the mice, keyboards and touch screens, also those plugged in later. Where they can't be
/// read (in a window, or over VNC), only what the screen itself is told counts.
fn watch_input() {
    std::thread::spawn(|| {
        let mut open = HashSet::new();
        let (tx, rx) = channel::<std::path::PathBuf>();
        loop {
            for path in std::fs::read_dir("/dev/input").into_iter().flatten().flatten().map(|e| e.path()) {
                if !path.file_name().is_some_and(|n| n.to_string_lossy().starts_with("event")) || !open.insert(path.clone()) {
                    continue;
                }
                let gone = tx.clone();
                std::thread::spawn(move || {
                    let mut event = [0; 2 * size_of::<usize>() + 8];
                    let mut moved = 0;
                    if let Ok(mut file) = std::fs::File::open(&path) {
                        while file.read_exact(&mut event).is_ok() {
                            if somebody(&event, &mut moved) {
                                touched();
                            }
                        }
                    }
                    // Unplugged: looked for again. One that can't be opened is not asked for often.
                    std::thread::sleep(Duration::from_secs(30));
                    let _ = gone.send(path);
                });
            }
            while let Ok(path) = rx.try_recv() {
                open.remove(&path);
            }
            std::thread::sleep(Duration::from_secs(5));
        }
    });
}

/// The time and the date here, as the Pi's time zone has them.
fn clock() -> (String, String) {
    let said = Command::new("date").arg("+%H:%M|%A, %B %-d").env("LC_ALL", "C").output();
    let said = said.map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned()).unwrap_or_default();
    let (time, date) = said.split_once('|').unwrap_or_default();
    (time.into(), date.into())
}

/// Where the group stands in its `n`th minute, as parts of the room it has: never twice running.
fn place(n: u64) -> (f32, f32) {
    let of = |step: u64| (n.wrapping_mul(step) % 101) as f32 / 100.0;
    (of(37), of(61))
}

impl App {
    pub(super) fn watch_saver(&mut self) {
        touched();
        watch_input();
        self.idle.start(TimerMode::Repeated, Duration::from_secs(5), || with(App::idle_check));
    }

    fn idle_check(&mut self) {
        let quiet = now().saturating_sub(TOUCHED.load(Ordering::Relaxed));
        let wanted = u64::from(self.live.saver) * 60;
        // Not over something to answer or type, and not over the words being sung along to.
        let busy = self.fit_was.is_some() || self.ui.get_keyboard() || self.ui.get_question() || (self.playing && self.ui.get_now() && self.ui.get_lyrics());
        if wanted > 0 && quiet >= wanted && !busy && !self.ui.get_saver() {
            self.saver_on();
        }
    }

    pub(super) fn keep_saver(&mut self, minutes: u32) {
        self.live.saver = minutes;
        let kept = data_file(FILE).is_some_and(|f| std::fs::write(f, json!({ "minutes": minutes }).to_string()).is_ok());
        if !kept {
            self.say("The screen saver\u{2019}s time couldn\u{2019}t be saved.");
        }
        touched();
        self.redraw();
    }

    pub fn saver_on(&mut self) {
        self.close_menu();
        self.hide_ring();
        self.drop_carry();
        self.saver_minute = u64::MAX;
        self.ui.set_saver_shown(false);
        self.ui.set_saver(true);
        self.saver_tick();
        self.saving.start(TimerMode::Repeated, Duration::from_secs(1), || with(App::saver_tick));
    }

    /// Once a second: the line of the song; once a minute: the time, and another place.
    fn saver_tick(&mut self) {
        let (at, length) = (self.clock.now(), self.clock.duration);
        self.ui.set_saver_progress(if length > 0.0 { (at / length) as f32 } else { 0.0 });
        let minute = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs() / 60);
        if minute == self.saver_minute {
            return;
        }
        let first = self.saver_minute == u64::MAX;
        self.saver_minute = minute;
        if first {
            self.saver_move(minute);
        } else {
            // Out, to the new place, and in again.
            self.ui.set_saver_shown(false);
            Timer::single_shot(Duration::from_millis(if self.gpu() { 700 } else { 0 }), move || with(|a| if a.ui.get_saver() { a.saver_move(minute) }));
        }
    }

    fn saver_move(&mut self, minute: u64) {
        let (time, date) = clock();
        self.ui.set_saver_time(time.into());
        self.ui.set_saver_date(date.into());
        let (x, y) = place(minute);
        self.ui.set_saver_x(x);
        self.ui.set_saver_y(y);
        self.ui.set_saver_shown(true);
    }

    pub fn saver_off(&mut self) {
        touched();
        self.saving.stop();
        self.ui.set_saver(false);
        self.run_clock();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_trembling_mouse_is_nobody() {
        let event = |kind: u16, value: i32| {
            let mut e = [0; 24];
            e[16..18].copy_from_slice(&kind.to_ne_bytes());
            e[20..].copy_from_slice(&value.to_ne_bytes());
            e
        };
        let mut moved = 0;
        assert!(!somebody(&event(2, 1), &mut moved));
        assert!(!somebody(&event(0, 0), &mut moved));
        assert!(somebody(&event(2, -20), &mut moved));
        assert!(somebody(&event(1, 1), &mut moved));
        assert_ne!(place(5), place(6));
    }
}
