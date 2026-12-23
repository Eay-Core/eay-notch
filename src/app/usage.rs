//! What all apps used, for the Usage tab.

use super::{Msg, Notch, Tab};
use crate::core::limits::Limits;
use crate::core::usage::{Range, Usage};
use crate::platform::system;

#[derive(Clone, PartialEq, Eq, Hash)]
pub enum UsageMsg {
    Range(Range),
    Loaded(Range, Result<Usage, String>),
    Limits(Result<Limits, String>),
}

#[derive(Default)]
pub struct UsageTab {
    pub range: Range,
    /// `None` until the gateway answered.
    pub data: Option<Usage>,
    /// The same.
    pub limits: Option<Limits>,
}

impl Notch {
    pub(super) fn update_usage(&mut self, msg: UsageMsg) {
        match msg {
            UsageMsg::Range(range) => {
                self.usage.range = range;
                self.load_range();
            }
            // The answer for a range that was left in the meantime comes too late.
            UsageMsg::Loaded(range, _) if range != self.usage.range => {}
            UsageMsg::Loaded(_, Ok(usage)) => self.usage.data = Some(usage),
            UsageMsg::Limits(Ok(limits)) => self.usage.limits = Some(limits),
            UsageMsg::Loaded(_, Err(e)) | UsageMsg::Limits(Err(e)) => self.error = Some(e),
        }
    }

    /// Asks again, but only while someone can see it.
    pub(super) fn refresh_usage(&self) {
        if self.connected && self.expanded && self.tab == Tab::Usage {
            self.load_range();
            self.run(|g| Msg::Usage(UsageMsg::Limits(g.limits())));
        }
    }

    fn load_range(&self) {
        let range = self.usage.range;
        self.run(move |g| Msg::Usage(UsageMsg::Loaded(range, g.usage(range, system::clock().1))));
    }
}
