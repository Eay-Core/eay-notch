//! The focus timer: stretches of focus with breaks in between.

use std::time::{Duration, SystemTime};

/// Focus sessions before the long break.
pub const ROUNDS: u32 = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Phase {
    Focus,
    Break,
    LongBreak,
}

impl Phase {
    pub const ALL: [Self; 3] = [Self::Focus, Self::Break, Self::LongBreak];

    pub fn label(self) -> &'static str {
        match self {
            Self::Focus => "Focus",
            Self::Break => "Break",
            Self::LongBreak => "Rest",
        }
    }

    /// Lengths to choose from, in minutes. The middle one is the usual one.
    pub fn minutes(self) -> [u32; 3] {
        match self {
            Self::Focus => [15, 25, 50],
            Self::Break => [3, 5, 10],
            Self::LongBreak => [10, 15, 30],
        }
    }
}

pub struct Timer {
    pub phase: Phase,
    /// Seconds, like `left`.
    pub total: u32,
    pub left: u32,
    /// Focus sessions finished since the notch started.
    pub done: u32,
    /// `None` while it stands still. A point in time, so that it is right after the computer slept.
    ends: Option<SystemTime>,
}

impl Default for Timer {
    fn default() -> Self {
        let mut timer = Self { phase: Phase::Focus, total: 0, left: 0, done: 0, ends: None };
        timer.enter(Phase::Focus);
        timer
    }
}

impl Timer {
    pub fn is_running(&self) -> bool {
        self.ends.is_some()
    }

    pub fn enter(&mut self, phase: Phase) {
        self.phase = phase;
        self.set(phase.minutes()[1]);
    }

    pub fn set(&mut self, minutes: u32) {
        self.total = minutes * 60;
        self.reset();
    }

    pub fn reset(&mut self) {
        self.ends = None;
        self.left = self.total;
    }

    pub fn add(&mut self, minutes: u32) {
        self.total += minutes * 60;
        self.left += minutes * 60;
        self.ends = self.ends.map(|at| at + Duration::from_secs(u64::from(minutes) * 60));
    }

    pub fn start(&mut self, now: SystemTime) {
        self.ends = Some(now + Duration::from_secs(u64::from(self.left)));
    }

    pub fn pause(&mut self) {
        self.ends = None;
    }

    /// Counts down to `now`. At the end it returns the phase that is over and gets the next one
    /// ready, without starting it.
    pub fn tick(&mut self, now: SystemTime) -> Option<Phase> {
        let left = self.ends?.duration_since(now).unwrap_or_default();
        self.left = left.as_secs_f64().round() as u32;
        if self.left > 0 {
            return None;
        }
        let over = self.phase;
        self.done += u32::from(over == Phase::Focus);
        self.enter(match over {
            Phase::Focus if self.done.is_multiple_of(ROUNDS) => Phase::LongBreak,
            Phase::Focus => Phase::Break,
            _ => Phase::Focus,
        });
        Some(over)
    }

    /// Finished sessions of the current round.
    pub fn round(&self) -> u32 {
        match self.done % ROUNDS {
            0 if self.done > 0 && self.phase == Phase::LongBreak => ROUNDS,
            n => n,
        }
    }

    /// When it would end, for a clock that shows `HH:MM` now.
    pub fn ends_at(&self, clock: &str) -> Option<String> {
        let (h, m) = clock.split_once(':')?;
        let now = h.parse::<u32>().ok()? * 60 + m.parse::<u32>().ok()?;
        let end = now + self.left.div_ceil(60);
        Some(format!("{:02}:{:02}", end / 60 % 24, end % 60))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: SystemTime = SystemTime::UNIX_EPOCH;

    fn after(minutes: u64) -> SystemTime {
        START + Duration::from_secs(minutes * 60)
    }

    #[test]
    fn counts_real_time_also_after_a_pause_or_a_nap() {
        let mut t = Timer::default();
        t.start(START);
        assert_eq!(t.tick(after(10)), None);
        assert_eq!(t.left, 15 * 60);
        t.pause();
        assert_eq!(t.tick(after(20)), None);
        t.start(after(20));
        t.add(5);
        t.tick(after(21));
        assert_eq!((t.left, t.total), (19 * 60, 30 * 60));
        // The computer slept past the end.
        assert_eq!(t.tick(after(900)), Some(Phase::Focus));
        assert!(!t.is_running());
    }

    #[test]
    fn the_fourth_session_earns_the_long_break() {
        let mut t = Timer::default();
        let mut breaks = Vec::new();
        for _ in 0..ROUNDS {
            assert_eq!(t.phase, Phase::Focus);
            t.start(START);
            t.tick(after(25));
            breaks.push((t.phase, t.round()));
            t.start(START);
            t.tick(after(15));
        }
        assert_eq!(breaks, [(Phase::Break, 1), (Phase::Break, 2), (Phase::Break, 3), (Phase::LongBreak, 4)]);
        assert_eq!((t.phase, t.round(), t.done), (Phase::Focus, 0, 4));
    }

    #[test]
    fn knows_when_it_ends_past_midnight() {
        let t = Timer::default();
        assert_eq!(t.ends_at("23:50").as_deref(), Some("00:15"));
        assert_eq!(t.ends_at("--:--"), None);
    }
}
