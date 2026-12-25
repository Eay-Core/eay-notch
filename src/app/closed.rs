//! What the closed notch shows: who is at work, news, and some life while nothing happens.

use super::{Msg, Notch, Tab};
use crate::core::brand::Brand;
use crate::core::usage::{self, Range};
use crate::core::work::{Work, span};
use crate::platform::{self, system};
use eayui_core::{Rgba, spawn};
use std::time::{Duration, Instant};

/// Between two steps of an animation. Following every frame of the screen would take several times
/// the power.
const BEAT: Duration = Duration::from_millis(50);
/// While nothing moves, only to notice when an agent is done.
const SLOW: Duration = Duration::from_secs(1);
const NEWS: Duration = Duration::from_secs(6);
/// How long the closed notch shows the time, the tokens or the battery before the next one.
const GLANCE: f64 = 8.0;
/// Another `z` of the sleeping face.
const SNORE: f64 = 1.25;

#[derive(Clone, PartialEq, Eq, Hash)]
pub enum ClosedMsg {
    Beat,
    /// Used today.
    Tokens(u64),
}

/// Something that just happened, for the closed notch.
pub struct News {
    pub brand: Option<Brand>,
    pub title: String,
    pub detail: String,
    pub good: bool,
    until: Instant,
}

pub struct Closed {
    started: Instant,
    beating: bool,
    /// Seconds. Everything that moves in steps takes its place from here.
    pub time: f64,
    pub news: Option<News>,
    pub tokens: u64,
}

impl Default for Closed {
    fn default() -> Self {
        Self { started: Instant::now(), beating: false, time: 0.0, news: None, tokens: 0 }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Glance {
    Clock,
    Tokens,
    Battery,
}

/// Seconds in a round of five at which the face may change. A blink and a look to the side are a
/// few pictures each: a spring would draw every frame of the screen, all day long.
const FACE: [f64; 14] = [0.05, 0.15, 0.2, 0.3, 0.35, 0.45, 0.5, 2.0, 2.05, 2.1, 3.3, 3.35, 3.4, 5.0];
/// Just after a change. Exactly on it the old picture may come again.
const AFTER: f64 = 0.005;

/// How far the eyes are open, and where they look: -1 is left, 1 is right.
pub fn face(time: f64) -> (f32, f32) {
    let (round, at) = ((time / 5.0) as u64, time % 5.0);
    let blink = |at: f64| match at {
        0.0..0.05 | 0.15..0.2 => 0.5,
        0.05..0.15 => 0.0,
        _ => 1.0,
    };
    let open = if round % 3 == 2 && at >= 0.3 { blink(at - 0.3) } else { blink(at) };
    let look = match at {
        2.0..2.05 | 3.35..3.4 => 0.35,
        2.05..2.1 | 3.3..3.35 => 0.75,
        2.1..3.3 => 1.0,
        _ => 0.0,
    };
    (open, look * [0.0, -1.0, 0.0, 1.0][(round % 4) as usize])
}

/// How many `z` the sleeping face says.
pub fn snores(time: f64) -> usize {
    (time / SNORE) as usize % 4
}

/// Time until [`face`], [`snores`] or the glance changes.
fn next_change(time: f64, asleep: bool, still: bool) -> Duration {
    let glance = GLANCE - time % GLANCE;
    let face = match (still, asleep) {
        (true, _) => glance,
        (_, true) => SNORE - time % SNORE,
        _ => {
            let (round, now) = (time - time % 5.0, face(time));
            let next = FACE.iter().map(|at| round + at).find(|at| *at > time && face(at + AFTER) != now);
            next.unwrap_or(round + 5.0) - time
        }
    };
    Duration::from_secs_f64(face.min(glance) + AFTER)
}

impl Notch {
    /// Short text and dot colour for the closed notch.
    pub fn status(&self) -> (String, Rgba) {
        const GREEN: Rgba = Rgba::rgba8(48, 209, 88, 255);
        if !self.approvals.is_empty() {
            ("Approve".into(), Rgba::rgba8(255, 159, 10, 255))
        } else if !self.questions.is_empty() {
            ("Question".into(), Rgba::rgba8(255, 159, 10, 255))
        } else if let [one] = self.works.0.as_slice() {
            (one.word().into(), Rgba::rgba8(10, 132, 255, 255))
        } else if !self.works.0.is_empty() {
            (format!("{} agents", self.works.0.len()), Rgba::rgba8(10, 132, 255, 255))
        } else if self.timer.is_running() {
            (platform::format_timer(self.timer.left), GREEN)
        } else if !self.connected {
            ("Offline".into(), Rgba::rgba8(142, 142, 147, 255))
        } else {
            (if self.prefs.show_clock { self.clock.clone() } else { String::new() }, GREEN)
        }
    }

    pub fn is_working(&self) -> bool {
        !self.works.0.is_empty()
    }

    /// What the closed notch shows on the right while nothing goes on. They take turns.
    pub fn glance(&self) -> Option<Glance> {
        let low = self.battery.as_ref().is_some_and(|b| b.charging || b.percent <= 20);
        let all = [
            (Glance::Clock, self.prefs.show_clock),
            (Glance::Tokens, self.prefs.show_tokens && self.connected && self.closed.tokens > 0),
            (Glance::Battery, self.prefs.show_battery && low),
        ];
        let shown: Vec<Glance> = all.into_iter().filter(|(_, on)| *on).map(|(glance, _)| glance).collect();
        shown.get((self.closed.time / GLANCE) as usize % shown.len().max(1)).copied()
    }

    pub(super) fn update_closed(&mut self, msg: ClosedMsg) {
        match msg {
            ClosedMsg::Beat => {
                let now = Instant::now();
                self.closed.beating = false;
                self.closed.time = self.closed.started.elapsed().as_secs_f64();
                let before = self.works.0.len();
                for work in self.works.settle(now) {
                    self.announce(work);
                }
                if self.works.0.len() != before {
                    self.remeasure = true;
                    self.load_tokens();
                }
                if self.closed.news.as_ref().is_some_and(|n| n.until <= now) {
                    self.closed.news = None;
                }
            }
            ClosedMsg::Tokens(tokens) => self.closed.tokens = tokens,
        }
    }

    pub(crate) fn announce(&mut self, work: Work) {
        // Whoever looks at the panel sees it there.
        if self.expanded {
            return;
        }
        let (good, time) = (!work.failed(), span(work.lasted()));
        if self.prefs.tell_done {
            let title = format!("{} {}", work.name, if good { "is done" } else { "could not finish" });
            let body = format!("After {time}, with {}", work.model);
            spawn(move || system::notify(&title, &body));
        }
        let detail = format!("{} {time}", if good { "Done" } else { "Failed" });
        self.closed.news = Some(News { brand: work.brand, title: work.name, detail, good, until: Instant::now() + NEWS });
    }

    /// Keeps moving what is on screen. Called every frame.
    pub(super) fn step_closed(&mut self, still: bool) {
        if self.closed.beating || self.handle.is_none() {
            return;
        }
        if let Some(pause) = self.next_beat(still) {
            self.closed.beating = true;
            self.later(pause, Msg::Closed(ClosedMsg::Beat));
        }
    }

    fn next_beat(&self, still: bool) -> Option<Duration> {
        let strip = !self.expanded && !self.is_tucked();
        if self.is_working() {
            let seen = strip || (self.expanded && matches!(self.tab, Tab::Agents | Tab::Timer | Tab::Usage));
            return Some(if seen && !still { BEAT } else { SLOW });
        }
        if self.expanded {
            let moves = match self.tab {
                Tab::Timer => self.timer.is_running(),
                Tab::Usage => self.usage.loading.contains(&self.usage.range),
                _ => false,
            };
            return (moves && !still).then_some(BEAT);
        }
        if let Some(news) = &self.closed.news {
            return Some(news.until.saturating_duration_since(Instant::now()) + Duration::from_millis(5));
        }
        let idle = self.is_waiting() || !self.timer.is_running() && self.strip_song().is_none();
        (strip && idle).then(|| next_change(self.closed.time, !self.connected, still || !self.prefs.face))
    }

    /// Battery, clock and date, off the UI thread.
    pub(super) fn snapshot() -> Msg {
        let (clock, utc_offset) = system::clock();
        Msg::SystemSnapshot(system::read_battery(), clock, usage::today(utc_offset))
    }

    pub(super) fn new_day(&mut self, today: i64) {
        if self.today != today {
            self.today = today;
            self.closed.tokens = 0;
            self.usage.data.clear();
            self.load_tokens();
        }
    }

    pub(super) fn load_tokens(&self) {
        let Some(handle) = self.handle.clone().filter(|_| self.connected && self.prefs.show_tokens) else {
            return;
        };
        let gateway = self.gateway.clone();
        spawn(move || {
            if let Ok(usage) = gateway.usage(Range::Today, system::clock().1) {
                handle.dispatch(Msg::Closed(ClosedMsg::Tokens(usage.tokens)));
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::gateway::{Event, Gateway};
    use crate::platform::BatteryInfo;
    use eayui_core::EayApp;

    #[test]
    fn the_face_blinks_and_looks_around_and_never_misses_a_change() {
        assert_eq!((face(0.1), face(1.0)), ((0.0, 0.0), (1.0, 0.0)));
        assert_eq!((face(7.5).1, face(17.5).1), (-1.0, 1.0));
        assert!(face(10.4).0 < 0.1 && face(5.4).0 == 1.0, "it blinks twice only now and then");
        let (mut time, mut pictures) = (0.0, 0);
        while time < 60.0 {
            let next = time + next_change(time, false, false).as_secs_f64();
            // Nothing in between was missed.
            for i in 1..50 {
                let between = time + (next - AFTER - time) * f64::from(i) / 50.0;
                assert_eq!(face(time), face(between), "{time} {between}");
            }
            (time, pictures) = (next, pictures + 1);
        }
        assert!(pictures < 130, "{pictures} in a minute");
    }

    #[test]
    fn idle_information_takes_turns() {
        let mut app = Notch::new(Gateway::new(String::new()));
        assert_eq!(app.glance(), Some(Glance::Clock));
        (app.connected, app.closed.tokens) = (true, 5);
        app.battery = Some(BatteryInfo { percent: 12, charging: false });
        let shown = [0.0, 8.0, 16.0, 24.0].map(|time| {
            app.closed.time = time;
            app.glance().unwrap()
        });
        assert_eq!(shown, [Glance::Clock, Glance::Tokens, Glance::Battery, Glance::Clock]);
    }

    #[test]
    fn an_agent_that_is_done_is_news_only_for_the_closed_notch() {
        for (expanded, news) in [(false, true), (true, false)] {
            let mut app = Notch::new(Gateway::new(String::new()));
            // No banner on the screen of whoever runs the tests.
            (app.prefs.tell_done, app.expanded) = (false, expanded);
            let long_ago = Instant::now() - Duration::from_secs(100);
            let event = |phase: &str| Event { id: "a".into(), agent: Some("builder".into()), phase: phase.into(), ..Event::default() };
            app.works.note(&event("thinking"), long_ago);
            app.works.note(&event("completed"), long_ago + Duration::from_secs(65));
            app.update(Msg::Closed(ClosedMsg::Beat));
            assert!(!app.is_working());
            assert_eq!(app.closed.news.as_ref().map(|n| n.detail.as_str()), news.then_some("Done 1m 05s"));
        }
    }
}
