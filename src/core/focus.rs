//! How long the user focused on each day, at `~/.config/eay-notch/focus.json`.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// Minutes and sessions by day, which counts from 1970.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Log {
    days: BTreeMap<i64, (u32, u32)>,
}

impl Log {
    pub fn add(&mut self, day: i64, minutes: u32) {
        let (sum, sessions) = self.days.entry(day).or_default();
        *sum += minutes;
        *sessions += 1;
    }

    /// Minutes and sessions of `day`.
    pub fn day(&self, day: i64) -> (u32, u32) {
        self.days.get(&day).copied().unwrap_or_default()
    }

    /// Days in a row with a session. Today does not break it before it is over.
    pub fn streak(&self, today: i64) -> u32 {
        let start = if self.days.contains_key(&today) { today } else { today - 1 };
        (0..).take_while(|n| self.days.contains_key(&(start - n))).count() as u32
    }

    fn path() -> Option<PathBuf> {
        // Tests must not change what the user did.
        if cfg!(test) {
            return None;
        }
        Some(std::env::home_dir()?.join(".config/eay-notch/focus.json"))
    }

    pub fn load() -> Self {
        let raw = Self::path().and_then(|path| std::fs::read_to_string(path).ok());
        raw.and_then(|raw| serde_json::from_str(&raw).ok()).unwrap_or_default()
    }

    pub fn save(&self) {
        let Some(path) = Self::path() else { return };
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string(self) {
            // In one step, so that a crash in between does not lose the past.
            let new = path.with_extension("new");
            let _ = std::fs::write(&new, json).and_then(|()| std::fs::rename(&new, path));
        }
    }
}

/// `M` for a Monday. Day 0 was a Thursday.
pub fn weekday(day: i64) -> &'static str {
    ["T", "F", "S", "S", "M", "T", "W"][day.rem_euclid(7) as usize]
}

/// `45m`, or `1h 15m`.
pub fn length(minutes: u32) -> String {
    match (minutes / 60, minutes % 60) {
        (0, m) => format!("{m}m"),
        (h, 0) => format!("{h}h"),
        (h, m) => format!("{h}h {m}m"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::usage::date;

    #[test]
    fn adds_up_days_and_counts_a_streak() {
        let mut log = Log::default();
        for day in [10, 12, 13] {
            log.add(day, 25);
        }
        log.add(13, 50);
        assert_eq!((log.day(13), log.day(11)), ((75, 2), (0, 0)));
        assert_eq!((log.streak(13), log.streak(14), log.streak(15)), (2, 2, 0));
        let read: Log = serde_json::from_str(&serde_json::to_string(&log).unwrap()).unwrap();
        assert_eq!(read, log);
        // 1 January 2026 was a Thursday, and 2 February a Monday.
        assert_eq!((weekday(20_454), weekday(20_486), date(20_486)), ("T", "M", (2026, 2, 2)));
        assert_eq!([45, 60, 75].map(length), ["45m", "1h", "1h 15m"]);
    }
}
