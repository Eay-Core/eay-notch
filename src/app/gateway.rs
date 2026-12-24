//! Looks after the shared `eay-gateway`: starting and updating it, and what opens at login.

use super::{Msg, Notch};
use crate::platform::{gateway, login};

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum GatewayMsg {
    Start,
    Install,
    Started(Result<(), String>),
    Update,
    Updated(Result<String, String>),
    ToggleAutoStart,
    ToggleLogin,
    Login(Result<bool, String>),
    /// Whether the gateway is installed, and whether the notch opens at login.
    Checked(bool, bool),
}

#[derive(Default)]
pub struct Service {
    pub installed: bool,
    /// Of the gateway the notch is connected to.
    pub version: Option<String>,
    /// What is being done to the gateway right now.
    pub busy: Option<&'static str>,
    /// Starting it failed, so do not keep trying on our own.
    failed: bool,
    pub opens_at_login: bool,
}

impl Notch {
    pub(super) fn gateway_connected(&mut self, version: String) {
        self.connected = true;
        self.service.version = Some(version);
        self.service.failed = false;
    }

    pub(super) fn gateway_lost(&mut self, reason: String, installed: bool) {
        // A dropped connection gets one more attempt first: another app may be restarting it.
        let gone = !self.connected;
        self.connected = false;
        self.offline = reason;
        self.service.installed = installed;
        self.service.version = None;
        if gone && self.prefs.start_gateway && installed && self.service.busy.is_none() && !self.service.failed {
            self.update_gateway(GatewayMsg::Start);
        }
    }

    pub(super) fn update_gateway(&mut self, msg: GatewayMsg) {
        match msg {
            GatewayMsg::Start => {
                self.service.busy = Some("Starting");
                self.error = None;
                self.run(|_| Msg::Gateway(GatewayMsg::Started(gateway::start())));
            }
            GatewayMsg::Install => {
                self.service.busy = Some("Installing");
                self.error = None;
                self.run(|_| Msg::Gateway(GatewayMsg::Started(gateway::install())));
            }
            GatewayMsg::Started(result) => {
                self.service.busy = None;
                self.service.failed = result.is_err();
                self.error = result.err();
            }
            GatewayMsg::Update => {
                self.service.busy = Some("Updating");
                self.error = None;
                self.feedback = None;
                let running = self.service.version.clone();
                let wanted = self.gateway_update().map(String::from);
                self.run(|g| Msg::Gateway(GatewayMsg::Updated(gateway::update(running, wanted, g.port()))));
            }
            GatewayMsg::Updated(result) => {
                self.service.busy = None;
                match result {
                    Ok(text) => self.feedback = Some(text),
                    Err(e) => self.error = Some(e),
                }
            }
            GatewayMsg::ToggleAutoStart => {
                self.prefs.start_gateway = !self.prefs.start_gateway;
                self.service.failed = false;
                self.save_prefs();
            }
            GatewayMsg::ToggleLogin => {
                let on = !self.service.opens_at_login;
                self.run(move |_| Msg::Gateway(GatewayMsg::Login(login::set(on))));
            }
            GatewayMsg::Login(Ok(on)) => {
                self.service.opens_at_login = on;
                self.error = None;
            }
            GatewayMsg::Login(Err(e)) => self.error = Some(e),
            GatewayMsg::Checked(installed, login) => {
                self.service.installed = installed;
                self.service.opens_at_login = login;
            }
        }
    }

    /// Both can change outside the notch, so Settings asks again when it opens.
    pub(super) fn check_service(&self) {
        self.run(|_| Msg::Gateway(GatewayMsg::Checked(gateway::find().is_some(), login::is_on())));
    }
}

#[cfg(test)]
mod tests {
    use super::super::Tab;
    use super::*;
    use crate::core::gateway::{Event, Gateway};
    use eayui_core::{AccessRole, EayApp, TestHarness};

    #[test]
    fn offline_offers_to_start_or_install_the_gateway() {
        for (installed, label) in [(true, "Start eay-gateway"), (false, "Install eay-gateway")] {
            let mut app = Notch::new(Gateway::new(String::new()));
            app.expanded = true;
            app.update(Msg::Disconnected("refused".into(), installed));
            assert!(app.service.busy.is_none(), "starting is opt-in");
            let ui = TestHarness::with_size(app, 660.0, 480.0);
            assert!(ui.find_by_role_and_label(AccessRole::Button, label).is_some(), "{label}");
        }
    }

    #[test]
    fn auto_start_waits_for_a_second_failure_and_gives_up_after_one_try() {
        let mut app = Notch::new(Gateway::new(String::new()));
        app.prefs.start_gateway = true;
        let lost = || Msg::Disconnected("refused".into(), true);
        app.update(Msg::Connected("0.19.0".into(), crate::core::gateway::Waiting::default()));
        app.update(lost());
        assert_eq!(app.service.busy, None, "another app may be restarting it");
        app.update(lost());
        assert_eq!(app.service.busy, Some("Starting"));
        app.update(Msg::Gateway(GatewayMsg::Started(Err("locked".into()))));
        app.update(lost());
        assert_eq!(app.service.busy, None, "no retry loop");
    }

    #[test]
    fn updating_is_blocked_while_an_agent_runs() {
        let running = Event { id: "a".into(), agent: None, phase: "thinking".into(), message: String::new() };
        for (runs, enabled) in [(vec![], true), (vec![running], false)] {
            let mut app = Notch::new(Gateway::new(String::new()));
            (app.expanded, app.tab, app.runs) = (true, Tab::Prefs, runs);
            app.update(Msg::Gateway(GatewayMsg::Checked(true, false)));
            let ui = TestHarness::with_size(app, 660.0, 480.0);
            let button = ui.find_by_role_and_label(AccessRole::Button, "Update").unwrap();
            assert_eq!(ui.arena().nodes[button].on_click.is_some(), enabled);
        }
    }
}
