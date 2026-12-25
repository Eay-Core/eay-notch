//! What all apps used, for the Usage tab.

use super::{Msg, Notch, Tab};
use crate::core::limits::Limits;
use crate::core::usage::{Range, Usage, date};
use crate::platform::system;
use std::collections::HashMap;

#[derive(Clone, PartialEq, Eq, Hash)]
pub enum UsageMsg {
    Range(Range),
    /// Opens or closes the calendar for a range of the user's own.
    Pick,
    /// Turns the month of one side by so many.
    Turn(Side, i32),
    Day(Side, i64),
    /// Loads the range in the calendar.
    Show,
    Loaded(Range, Result<Usage, String>),
    Limits(Result<Limits, String>),
}

/// Each has a calendar of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Side {
    First,
    Last,
}

/// The two calendars while they are open, by [`Side`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Calendar {
    /// Year and month on screen.
    pub months: [(i32, u32); 2],
    pub days: [i64; 2],
}

impl Calendar {
    fn new(first: i64, last: i64) -> Self {
        Self { months: [first, last].map(month_of), days: [first, last] }
    }

    fn choose(&mut self, side: Side, day: i64) {
        self.days[side as usize] = day;
        // A range cannot end before it starts, so the other end comes along.
        if self.days[0] > self.days[1] {
            *self = Self::new(day, day);
        }
    }
}

#[derive(Default)]
pub struct UsageTab {
    pub range: Range,
    pub calendar: Option<Calendar>,
    /// The last answer for each range. The gateway can take seconds for a long one, so the old numbers
    /// stay on screen while it adds up the new ones.
    pub data: HashMap<Range, Usage>,
    /// Ranges the gateway has not answered yet.
    pub loading: Vec<Range>,
    /// `None` until the gateway answered.
    pub limits: Option<Limits>,
}

impl Notch {
    pub(super) fn update_usage(&mut self, msg: UsageMsg) {
        match msg {
            UsageMsg::Range(range) => {
                self.usage.range = range;
                self.usage.calendar = None;
                self.load_range();
            }
            UsageMsg::Pick if self.usage.calendar.is_some() => self.usage.calendar = None,
            UsageMsg::Pick => {
                let (first, last) = match self.usage.range {
                    Range::Between(first, last) => (first, last),
                    _ => (self.today - 29, self.today),
                };
                self.usage.calendar = Some(Calendar::new(first, last));
            }
            UsageMsg::Turn(side, by) => {
                if let Some(calendar) = &mut self.usage.calendar {
                    let month = &mut calendar.months[side as usize];
                    *month = turned(*month, by);
                }
            }
            UsageMsg::Day(side, day) => {
                if let Some(calendar) = &mut self.usage.calendar {
                    calendar.choose(side, day);
                }
            }
            UsageMsg::Show => {
                if let Some(Calendar { days: [first, last], .. }) = self.usage.calendar {
                    self.update_usage(UsageMsg::Range(Range::Between(first, last)));
                }
            }
            UsageMsg::Loaded(range, answer) => {
                self.usage.loading.retain(|r| *r != range);
                match answer {
                    Ok(usage) => drop(self.usage.data.insert(range, usage)),
                    // Nobody looks at the others any more.
                    Err(e) if range == self.usage.range => self.error = Some(e),
                    Err(_) => {}
                }
            }
            UsageMsg::Limits(Ok(limits)) => self.usage.limits = Some(limits),
            UsageMsg::Limits(Err(e)) => self.error = Some(e),
        }
    }

    /// Asks again, but only while someone can see it.
    pub(super) fn refresh_usage(&mut self) {
        if self.connected && self.expanded && self.tab == Tab::Usage {
            self.load_range();
            self.run(|g| Msg::Usage(UsageMsg::Limits(g.limits())));
        }
    }

    fn load_range(&mut self) {
        let range = self.usage.range;
        // Without a handle nobody would answer.
        if self.handle.is_none() || self.usage.loading.contains(&range) {
            return;
        }
        self.usage.loading.push(range);
        self.run(move |g| Msg::Usage(UsageMsg::Loaded(range, g.usage(range, system::clock().1))));
    }
}

fn month_of(day: i64) -> (i32, u32) {
    let (year, month, _) = date(day);
    (year, month)
}

/// The month that is `by` months away.
fn turned((year, month): (i32, u32), by: i32) -> (i32, u32) {
    let months = year * 12 + month as i32 - 1 + by;
    (months.div_euclid(12), months.rem_euclid(12) as u32 + 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::gateway::Gateway;

    #[test]
    fn a_range_keeps_its_numbers_while_others_load() {
        let mut app = Notch::new(Gateway::new(String::new()));
        let usage = |tokens| Usage { tokens, ..Usage::default() };
        app.usage.loading = vec![Range::Week, Range::All];
        app.update_usage(UsageMsg::Loaded(Range::Week, Ok(usage(7))));
        app.update_usage(UsageMsg::Loaded(Range::All, Err("slow".into())));
        assert!(app.usage.loading.is_empty() && app.error.is_none(), "nobody looks at that range");
        app.update_usage(UsageMsg::Range(Range::Week));
        assert_eq!(app.usage.data[&Range::Week].tokens, 7);
    }

    #[test]
    fn each_side_of_a_range_has_its_own_calendar() {
        assert_eq!((turned((2026, 1), -1), turned((2025, 12), 1)), ((2025, 12), (2026, 1)));
        let mut app = Notch::new(Gateway::new(String::new()));
        // 1 January 2026.
        app.today = 20_454;
        app.update_usage(UsageMsg::Pick);
        let open = |app: &Notch| app.usage.calendar.unwrap();
        assert_eq!(open(&app).months, [(2025, 12), (2026, 1)]);
        app.update_usage(UsageMsg::Turn(Side::First, -2));
        assert_eq!(open(&app).months, [(2025, 10), (2026, 1)], "the other one stays where it is");
        app.update_usage(UsageMsg::Turn(Side::Last, -1));
        assert_eq!(open(&app).months, [(2025, 10), (2025, 12)]);

        app.update_usage(UsageMsg::Day(Side::First, 20_370));
        app.update_usage(UsageMsg::Day(Side::Last, 20_440));
        assert_eq!((open(&app).days, app.usage.range), ([20_370, 20_440], Range::Today), "nothing loads before Show");
        app.update_usage(UsageMsg::Show);
        assert_eq!((app.usage.range, app.usage.calendar), (Range::Between(20_370, 20_440), None));

        app.update_usage(UsageMsg::Pick);
        app.update_usage(UsageMsg::Day(Side::Last, 20_360));
        assert_eq!(open(&app).days, [20_360; 2]);
    }
}
