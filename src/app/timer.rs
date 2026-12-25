//! The focus timer.

use super::{Msg, Notch, Tab};
use crate::core::timer::Phase;
use crate::platform::system;
use eayui_core::spawn;
use std::f32::consts::TAU;
use std::time::{Duration, SystemTime};

#[derive(Clone, PartialEq, Eq, Hash)]
pub enum TimerMsg {
    Phase(Phase),
    /// Minutes.
    Preset(u32),
    AddMinutes(u32),
    Toggle,
    Reset,
    /// Turning the dial. Comes with a position, see `turn_dial`.
    Dial,
    /// Of the start with this number. Ticks of earlier starts are ignored.
    Tick(u64),
}

impl Notch {
    pub(super) fn update_timer(&mut self, msg: TimerMsg) {
        match msg {
            TimerMsg::Phase(phase) => self.timer.enter(phase),
            TimerMsg::Preset(minutes) => self.timer.set(minutes),
            TimerMsg::AddMinutes(minutes) => self.timer.add(minutes),
            TimerMsg::Toggle if self.timer.is_running() => self.timer.pause(),
            TimerMsg::Toggle => {
                self.feedback = None;
                self.timer.start(SystemTime::now());
                self.timer_start += 1;
                self.next_tick();
            }
            TimerMsg::Reset => self.timer.reset(),
            TimerMsg::Dial => {}
            TimerMsg::Tick(start) if start != self.timer_start || !self.timer.is_running() => {}
            TimerMsg::Tick(_) => {
                let minutes = self.timer.total.div_ceil(60);
                let Some(over) = self.timer.tick(SystemTime::now()) else { return self.next_tick() };
                if over == Phase::Focus {
                    self.focus.add(self.today, minutes);
                    let log = self.focus.clone();
                    spawn(move || log.save());
                }
                let text = match (over, self.timer.phase) {
                    (Phase::Focus, Phase::LongBreak) => "Four sessions done. Take a long break.",
                    (Phase::Focus, _) => "Focus session done. Time for a break.",
                    _ => "The break is over. Ready to focus?",
                };
                self.feedback = Some(text.into());
                self.open_for_news(Tab::Timer);
                system::notify("eay-notch", text);
            }
        }
    }

    /// Sets the length by the place on the dial, where a full turn is an hour.
    pub(super) fn turn_dial(&mut self, x: f32, y: f32) {
        let (x, y) = (x - 0.5, 0.5 - y);
        // Near the middle a small move would be a big turn.
        if self.timer.is_running() || x.hypot(y) < 0.3 {
            return;
        }
        let minutes = ((x.atan2(y) / TAU).rem_euclid(1.0) * 60.0).round() as u32;
        // Past twelve o'clock a turn stops instead of jumping between nothing and an hour.
        let before = self.timer.total / 60;
        let minutes = match std::mem::replace(&mut self.dialing, true) {
            true if before >= 45 && minutes <= 15 => 60,
            true if before <= 15 && minutes >= 45 => 1,
            _ => minutes,
        };
        self.timer.set(minutes.max(1));
    }

    fn next_tick(&self) {
        if let Some(handle) = self.handle.clone() {
            let start = self.timer_start;
            spawn(move || {
                std::thread::sleep(Duration::from_secs(1));
                handle.dispatch(Msg::Timer(TimerMsg::Tick(start)));
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::gateway::Gateway;

    #[test]
    fn the_dial_sets_minutes_and_stops_at_twelve_o_clock() {
        let mut app = Notch::new(Gateway::new(String::new()));
        let minutes = |app: &Notch| app.timer.total / 60;
        app.turn_dial(1.0, 0.5);
        assert_eq!(minutes(&app), 15);
        app.turn_dial(0.5, 0.45);
        assert_eq!(minutes(&app), 15, "too close to the middle");
        app.turn_dial(0.45, 0.0);
        assert_eq!(minutes(&app), 1, "turned back past twelve");
        app.dialing = false;
        app.turn_dial(0.0, 0.5);
        assert_eq!(minutes(&app), 45, "a click goes straight there");
        app.turn_dial(0.55, 0.0);
        assert_eq!(minutes(&app), 60);
        app.update_timer(TimerMsg::Toggle);
        app.turn_dial(1.0, 0.5);
        assert_eq!(minutes(&app), 60, "not while it runs");
    }
}
