//! A move held down, repeated on the app's own clock.

use std::time::Duration;
use web_time::Instant;

/// A move held in the menus (a key, a pad's direction), repeated as the games' menus repeat a held button: after 16
/// of their frames, then every 5th. The system's repeat of a key isn't used: it may be far quicker (macOS's quickest
/// is every 30 ms).
pub struct Held<T> {
    /// What is held, and when it next repeats.
    held: Option<(T, Instant)>,
}

/// How long until a held move first repeats, and then each time (of the GBA's frames, 59.7275 a second).
pub const DELAY: Duration = Duration::from_micros(267_883);
pub const PERIOD: Duration = Duration::from_micros(83_714);

impl<T> Default for Held<T> {
    fn default() -> Held<T> {
        Held { held: None }
    }
}

impl<T: Copy + PartialEq> Held<T> {
    /// `what` was pressed at `now`: it is the one held.
    pub fn start(&mut self, what: T, now: Instant) {
        self.held = Some((what, now + DELAY));
    }

    /// Nothing is held.
    pub fn stop(&mut self) {
        self.held = None;
    }

    /// `what` was let go: nothing is held, if it was the one.
    pub fn let_go(&mut self, what: T) {
        if self.held.is_some_and(|(held, _)| held == what) {
            self.held = None;
        }
    }

    /// What repeats at `now`, if it's time. (The repeats keep their beat from the press, not from the frame that last
    /// repeated, so a display whose frames don't divide it doesn't slow it; after a stall they start again from `now`
    /// rather than catching up.)
    pub fn due(&mut self, now: Instant) -> Option<T> {
        let (what, next) = self.held.as_mut()?;
        if now < *next {
            return None;
        }
        *next = if now >= *next + PERIOD {
            now + PERIOD
        } else {
            *next + PERIOD
        };
        Some(*what)
    }

    /// What is held.
    pub fn what(&self) -> Option<T> {
        self.held.map(|(what, _)| what)
    }

    /// When it next repeats, if something is held. (For an app that sleeps until then.)
    pub fn next(&self) -> Option<Instant> {
        self.held.map(|(_, next)| next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_held_move_repeats_on_its_beat() {
        let start = Instant::now();
        let mut held = Held::default();
        held.start(1, start);
        assert_eq!(held.due(start + DELAY / 2), None);
        assert_eq!(held.due(start + DELAY), Some(1));
        assert_eq!(held.due(start + DELAY + PERIOD / 2), None);
        assert_eq!(held.due(start + DELAY + PERIOD), Some(1));
        // (After a stall it repeats once, not once for each beat missed.)
        let late = start + DELAY + PERIOD * 20;
        assert_eq!(held.due(late), Some(1));
        assert_eq!(held.due(late), None);
        held.let_go(2);
        assert_eq!(held.what(), Some(1));
        assert_eq!(held.next(), Some(late + PERIOD));
        held.let_go(1);
        assert_eq!(held.due(late + PERIOD * 9), None);
    }
}
