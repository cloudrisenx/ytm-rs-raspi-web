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

    /// The next song's place, past those to `skip`, round to the first ones with repeat all.
    pub fn following(&self, skip: impl Fn(&T) -> bool) -> Option<usize> {
        let around = if self.repeat == Repeat::All { self.items.len().min(self.at + 1) } else { 0 };
        (self.at + 1..self.items.len()).chain(0..around).find(|&i| !skip(&self.items[i]))
    }

    /// The place of the song before, past those to `skip`.
    pub fn preceding(&self, skip: impl Fn(&T) -> bool) -> Option<usize> {
        (0..self.at.min(self.items.len())).rev().find(|&i| !skip(&self.items[i]))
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

    /// Takes out every song at a place that is `gone`, the current one excepted.
    pub fn remove_all(&mut self, gone: impl Fn(usize) -> bool) {
        let (playing, mut place) = (self.at, 0);
        self.items.retain(|_| {
            let out = place != playing && gone(place);
            self.at -= usize::from(out && place < playing);
            place += 1;
            !out
        });
    }

    /// Moves the song at `from` to `to`; false when either isn't a place in the queue.
    pub fn shift(&mut self, from: usize, to: usize) -> bool {
        let can = from.max(to) < self.items.len();
        if can {
            let song = self.items.remove(from);
            self.items.insert(to, song);
            self.at = moved(self.at, from, to);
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

    /// `next` and `prev` as the player does them, past the songs `skip` says.
    fn step(q: &mut PlayQueue<i32>, ahead: bool, skip: impl Fn(&i32) -> bool) -> bool {
        let to = if ahead { q.following(skip) } else { q.preceding(skip) };
        to.is_some_and(|at| q.jump(at))
    }

    #[test]
    fn steps_past_songs_to_skip() {
        let mut q = PlayQueue::new();
        q.items = vec![1, 2, 3, 4];
        let even = |s: &i32| s % 2 == 0;
        assert!(step(&mut q, true, even) && q.at == 2);
        // Only one to skip is left: the queue stays, or goes round.
        assert!(!step(&mut q, true, even) && q.at == 2);
        q.repeat = Repeat::All;
        assert!(step(&mut q, true, even) && q.at == 0);
        q.jump(2);
        assert!(step(&mut q, false, even) && q.at == 0);
        assert!(!step(&mut q, false, even) && !step(&mut q, true, |_| true) && q.at == 0);
    }

    #[test]
    fn removes_and_moves_several_around_the_playing_song() {
        let mut q = PlayQueue::new();
        q.remove_all(|_| true);
        assert!(!q.shift(0, 0));
        q.items = vec![1, 2, 3, 4, 5];
        q.jump(2);
        // The playing one stays, though named; a place that isn't there is nothing.
        q.remove_all(|i| [0, 2, 4, 9].contains(&i));
        assert_eq!((q.items.as_slice(), q.current()), (&[2, 3, 4][..], Some(&3)));
        assert!(!q.shift(0, 3) && !q.shift(3, 0) && q.shift(2, 0));
        assert_eq!((q.items.as_slice(), q.current()), (&[4, 2, 3][..], Some(&3)));
        assert!(q.shift(2, 0) && q.at == 0);
        q.remove_all(|_| true);
        assert_eq!((q.items.as_slice(), q.at), (&[3][..], 0));
    }

    #[test]
    fn a_move_keeps_the_same_song_playing() {
        for from in 0..4 {
            for to in 0..4 {
                for playing in 0..4 {
                    let mut q = PlayQueue::new();
                    q.items = vec![0, 1, 2, 3];
                    q.jump(playing);
                    assert!(q.shift(from, to));
                    assert_eq!(q.current(), Some(&playing), "{from} to {to}, {playing} playing");
                }
            }
        }
    }

    #[test]
    fn stops_at_both_ends() {
        let mut q = PlayQueue::new();
        let (next, prev) = (|q: &mut _| step(q, true, |_| false), |q: &mut _| step(q, false, |_| false));
        assert!(q.current().is_none() && !next(&mut q) && !prev(&mut q));
        q.items = vec![1, 2];
        assert!(!prev(&mut q) && next(&mut q) && !next(&mut q));
        assert_eq!(q.current(), Some(&2));
        assert!(!q.jump(2) && prev(&mut q));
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
        assert!(!step(&mut q, true, |_| false));
        q.repeat = Repeat::All;
        assert!(step(&mut q, true, |_| false) && q.at == 0);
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
