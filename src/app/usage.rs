//! What all apps used, for the Usage tab.

use super::{Msg, Notch, Tab};
use crate::core::usage::{Range, Usage};
use crate::platform::system;

#[derive(Clone, PartialEq, Eq, Hash)]
pub enum UsageMsg {
    Range(Range),
    Loaded(Range, Result<Usage, String>),
}

#[derive(Default)]
pub struct UsageTab {
    pub range: Range,
    /// `None` until the gateway answered.
    pub data: Option<Usage>,
}

impl Notch {
    pub(super) fn update_usage(&mut self, msg: UsageMsg) {
        match msg {
            UsageMsg::Range(range) => {
                self.usage.range = range;
                self.refresh_usage();
            }
            // The answer for a range that was left in the meantime comes too late.
            UsageMsg::Loaded(range, _) if range != self.usage.range => {}
            UsageMsg::Loaded(_, Ok(usage)) => self.usage.data = Some(usage),
            UsageMsg::Loaded(_, Err(e)) => self.error = Some(e),
        }
    }

    /// Asks again, but only while someone can see it.
    pub(super) fn refresh_usage(&self) {
        if self.connected && self.expanded && self.tab == Tab::Usage {
            let range = self.usage.range;
            self.run(move |g| Msg::Usage(UsageMsg::Loaded(range, g.usage(range, system::clock().1))));
        }
    }
}
