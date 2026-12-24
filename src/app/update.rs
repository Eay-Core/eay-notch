//! New versions of the notch and of `eay-gateway`: looking for them and saying so.

use super::{Msg, Notch};
use crate::platform::{system, update};
use eayui_core::{AppHandle, spawn};
use std::time::Duration;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, PartialEq, Eq, Hash)]
pub enum UpdateMsg {
    Check,
    /// Newest versions of the notch and of the gateway, and whether the user asked for them.
    Checked(Result<(String, String), String>, bool),
    Install,
    /// Why it did not work. Otherwise the new version is running by now.
    Failed(String),
}

#[derive(Default)]
pub struct Updates {
    /// Newest versions of the notch and of the gateway. `None` until GitHub answered.
    pub latest: Option<(String, String)>,
    pub checking: bool,
    pub installing: bool,
    /// The last notification, so that it comes only once.
    announced: String,
}

impl Notch {
    /// A version of the notch that is newer than this one.
    pub fn notch_update(&self) -> Option<&str> {
        self.updates.latest.as_ref().map(|(notch, _)| notch.as_str()).filter(|v| update::is_newer(v, VERSION))
    }

    /// A version of the gateway that is newer than the running one.
    pub fn gateway_update(&self) -> Option<&str> {
        let running = self.service.version.as_deref()?;
        self.updates.latest.as_ref().map(|(_, gateway)| gateway.as_str()).filter(|v| update::is_newer(v, running))
    }

    pub(super) fn update_updates(&mut self, msg: UpdateMsg) {
        match msg {
            UpdateMsg::Check => {
                self.updates.checking = true;
                self.error = None;
                self.run(|_| Msg::Update(UpdateMsg::Checked(update::latest(), true)));
            }
            UpdateMsg::Checked(result, asked) => {
                self.updates.checking &= !asked;
                match result {
                    Ok(latest) => self.updates.latest = Some(latest),
                    Err(e) if asked => self.error = Some(e),
                    // Offline, most likely. The next check comes by itself.
                    Err(_) => {}
                }
                self.announce_updates();
            }
            UpdateMsg::Install => {
                if let Some(version) = self.notch_update().map(String::from) {
                    self.updates.installing = true;
                    self.error = None;
                    self.run(move |_| Msg::Update(UpdateMsg::Failed(update::install(&version).err().unwrap_or_default())));
                }
            }
            UpdateMsg::Failed(e) => {
                self.updates.installing = false;
                self.error = Some(e);
            }
        }
    }

    /// Also after connecting, because only then the version of the gateway is known.
    pub(super) fn announce_updates(&mut self) {
        let found = [("eay-notch", self.notch_update()), ("eay-gateway", self.gateway_update())];
        let found: Vec<String> = found.into_iter().filter_map(|(name, v)| Some(format!("{name} {}", v?))).collect();
        let text = found.join(" and ");
        if self.handle.is_some() && !text.is_empty() && text != self.updates.announced {
            system::notify("Update available", &format!("{text}. Install it in the settings of the notch."));
            self.updates.announced = text;
        }
    }
}

/// Looks for new versions now and every six hours.
pub(super) fn watch(handle: AppHandle) {
    spawn(move || loop {
        handle.dispatch(Msg::Update(UpdateMsg::Checked(update::latest(), false)));
        std::thread::sleep(Duration::from_secs(6 * 3_600));
    });
}
