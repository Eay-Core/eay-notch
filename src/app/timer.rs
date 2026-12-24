//! The focus timer.

use super::{Msg, Notch, Tab};
use crate::core::timer::Phase;
use crate::platform::system;
use eayui_core::spawn;
use std::time::{Duration, SystemTime};

#[derive(Clone, PartialEq, Eq, Hash)]
pub enum TimerMsg {
    Phase(Phase),
    /// Minutes.
    Preset(u32),
    AddMinutes(u32),
    Toggle,
    Reset,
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
            TimerMsg::Tick(start) if start != self.timer_start || !self.timer.is_running() => {}
            TimerMsg::Tick(_) => match self.timer.tick(SystemTime::now()) {
                None => self.next_tick(),
                Some(over) => {
                    let text = match (over, self.timer.phase) {
                        (Phase::Focus, Phase::LongBreak) => "Four sessions done. Take a long break.",
                        (Phase::Focus, _) => "Focus session done. Time for a break.",
                        _ => "The break is over. Ready to focus?",
                    };
                    self.feedback = Some(text.into());
                    self.tab = Tab::Timer;
                    self.set_expanded(true);
                    system::notify("eay-notch", text);
                }
            },
        }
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
