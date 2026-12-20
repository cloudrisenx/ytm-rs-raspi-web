//! The play queue of the app without a screen. Standalone, so it tests by itself:
//! `rustc --edition 2024 --test raspi/src/play_queue.rs`.

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Repeat {
    Off,
    All,
    One,
}

pub struct PlayQueue<T> {
    pub repeat: Repeat,
    pub items: Vec<T>,
    pub at: usize,
}

impl<T> PlayQueue<T> {
    pub fn new() -> Self {
        Self { repeat: Repeat::Off, items: Vec::new(), at: 0 }
    }

    pub fn current(&self) -> Option<&T> {
        self.items.get(self.at)
    }

    /// Moves to `at`; false, staying put, when there's nothing there.
    pub fn jump(&mut self, at: usize) -> bool {
        let there = at < self.items.len();
        if there {
            self.at = at;
        }
        there
    }

    /// The next song, round to the first one with repeat all.
    pub fn next(&mut self) -> bool {
        self.jump(self.at + 1) || (self.repeat == Repeat::All && self.jump(0))
    }

    /// Takes the song at `at` out, the current one excepted.
    pub fn remove(&mut self, at: usize) -> bool {
        let can = at < self.items.len() && at != self.at;
        if can {
            self.items.remove(at);
            self.at -= usize::from(at < self.at);
        }
        can
    }

    /// Mixes the songs still to come; `random` gives any number.
    pub fn shuffle_upcoming(&mut self, mut random: impl FnMut() -> usize) {
        let start = (self.at + 1).min(self.items.len());
        let rest = &mut self.items[start..];
        for i in (1..rest.len()).rev() {
            rest.swap(i, random() % (i + 1));
        }
    }

    pub fn prev(&mut self) -> bool {
        self.at.checked_sub(1).is_some_and(|at| self.jump(at))
    }
}

/// Where to jump to from `position` when it is inside a segment (start, end), in seconds.
/// One the song was opened inside of (`from`, a seek) was picked to be heard.
pub fn skip_to(segments: &[(f64, f64)], position: f64, from: f64) -> Option<f64> {
    segments.iter().find(|&&(start, end)| position >= start && position < end - 0.3 && !(from > start && from < end)).map(|&(_, end)| end)
}

/// Where the playing song is after the one at `from` is moved to `to`.
pub fn moved(playing: usize, from: usize, to: usize) -> usize {
    if playing == from {
        to
    } else if from < playing && to >= playing {
        playing - 1
    } else if from > playing && to <= playing {
        playing + 1
    } else {
        playing
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_move_keeps_the_same_song_playing() {
        for from in 0..4 {
            for to in 0..4 {
                for playing in 0..4 {
                    let mut songs = vec![0, 1, 2, 3];
                    let song = songs.remove(from);
                    songs.insert(to, song);
                    assert_eq!(songs[moved(playing, from, to)], playing, "{from} to {to}, {playing} playing");
                }
            }
        }
    }

    #[test]
    fn stops_at_both_ends() {
        let mut q = PlayQueue::new();
        assert!(q.current().is_none() && !q.next() && !q.prev());
        q.items = vec![1, 2];
        assert!(!q.prev() && q.next() && !q.next());
        assert_eq!(q.current(), Some(&2));
        assert!(!q.jump(2) && q.prev());
        assert_eq!(q.current(), Some(&1));
    }

    #[test]
    fn repeats_removes_and_shuffles() {
        let mut q = PlayQueue::new();
        q.items = vec![1, 2, 3, 4];
        q.jump(1);
        assert!(!q.remove(1) && !q.remove(9) && q.remove(0));
        assert_eq!((q.current(), q.at), (Some(&2), 0));
        q.shuffle_upcoming(|| 0);
        assert_eq!(q.items, vec![2, 4, 3]);
        q.jump(2);
        q.shuffle_upcoming(|| 0);
        assert!(!q.next());
        q.repeat = Repeat::All;
        assert!(q.next() && q.at == 0);
    }

    #[test]
    fn segments_are_skipped_unless_opened_inside() {
        let segments = [(0.0, 10.0), (50.0, 60.0)];
        assert_eq!(super::skip_to(&segments, 0.0, 0.0), Some(10.0));
        assert_eq!(super::skip_to(&segments, 30.0, 0.0), None);
        assert_eq!(super::skip_to(&segments, 55.0, 10.0), Some(60.0));
        assert_eq!(super::skip_to(&segments, 55.0, 52.0), None);
        assert_eq!(super::skip_to(&segments, 59.9, 0.0), None);
    }
}
