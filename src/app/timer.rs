//! The focus timer.

use super::{Msg, Notch, Tab};
use crate::platform::system;
use eayui_core::spawn;
use std::time::Duration;

#[derive(Clone, PartialEq, Eq, Hash)]
pub enum TimerMsg {
    /// Minutes.
    Preset(u32),
    AddMinutes(u32),
    Toggle,
    Reset,
    Tick,
}

impl Notch {
    pub(super) fn update_timer(&mut self, msg: TimerMsg) {
        match msg {
            TimerMsg::Preset(minutes) => {
                self.timer_running = false;
                self.timer_total = minutes * 60;
                self.timer_left = self.timer_total;
            }
            TimerMsg::AddMinutes(minutes) => {
                self.timer_total = self.timer_total.saturating_add(minutes * 60);
                self.timer_left = self.timer_left.saturating_add(minutes * 60);
            }
            TimerMsg::Toggle if self.timer_running => self.timer_running = false,
            TimerMsg::Toggle => {
                if self.timer_left == 0 {
                    self.timer_left = self.timer_total;
                }
                self.timer_running = true;
                self.next_tick();
            }
            TimerMsg::Reset => {
                self.timer_running = false;
                self.timer_left = self.timer_total;
            }
            TimerMsg::Tick if !self.timer_running => {}
            TimerMsg::Tick if self.timer_left > 1 => {
                self.timer_left -= 1;
                self.next_tick();
            }
            TimerMsg::Tick => {
                self.timer_left = 0;
                self.timer_running = false;
                self.feedback = Some("Focus timer finished!".into());
                self.tab = Tab::Timer;
                self.set_expanded(true);
                system::notify("eay-notch", "Focus timer completed!");
            }
        }
    }

    fn next_tick(&self) {
        if let Some(handle) = self.handle.clone() {
            spawn(move || {
                std::thread::sleep(Duration::from_secs(1));
                handle.dispatch(Msg::Timer(TimerMsg::Tick));
            });
        }
    }
}
