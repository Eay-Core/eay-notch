//! Agentic Dynamic Island / Notch for `eay-core`, on macOS and Windows.

// No console window next to the notch.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod app;
mod core;
mod platform;
mod ui;

use app::Notch;
use core::gateway::Gateway;
use eayui_core::run_app;

fn main() -> eayui_core::Result<()> {
    run_app(Notch::new(Gateway::from_env()))
}

#[cfg(test)]
mod tests {
    use super::app::{Msg, Notch, Page, Tab, TimerMsg};
    use super::{platform, ui};
    use super::core::gateway::{Approval, Event, Gateway, Waiting};
    use eayui_core::element::NodeKind;
    use eayui_core::{AccessRole, EayApp, TestHarness};

    fn event(id: &str, phase: &str) -> Event {
        Event {
            id: id.into(),
            agent: None,
            phase: phase.into(),
            message: String::new(),
        }
    }

    #[test]
    fn tracks_runs_until_they_finish() {
        let mut app = Notch::new(Gateway::new(String::new()));
        for e in [
            event("a", "queued"),
            event("b", "queued"),
            event("a", "thinking"),
        ] {
            app.track(e);
        }
        assert_eq!(app.runs, [event("a", "thinking"), event("b", "queued")]);
        app.track(event("a", "failed"));
        app.track(event("gone", "completed"));
        assert_eq!(app.runs, [event("b", "queued")]);
        assert_eq!(app.recent_runs.len(), 2);
    }

    #[test]
    fn new_approval_opens_the_panel_with_the_full_call() {
        let mut app = Notch::new(Gateway::new(String::new()));
        let approval = Approval {
            id: "apr_1".into(),
            agent: Some("builder".into()),
            tool: "run_command".into(),
            arguments: serde_json::json!({ "command": "rm -r build" }),
        };
        app.update(Msg::Connected("0.19.0".into(), Waiting { approvals: vec![approval], ..Waiting::default() }));
        let ui = TestHarness::with_size(app, 660.0, 480.0);
        for label in ["Approve", "Deny"] {
            assert!(
                ui.find_by_role_and_label(AccessRole::Button, label)
                    .is_some(),
                "{label}"
            );
        }
        assert!(ui.arena().nodes.iter().any(
            |n| matches!(&n.kind, NodeKind::Text { content, .. } if content.contains("rm -r build"))
        ));
    }

    #[test]
    fn tab_switching_and_timer_tick_work() {
        let mut app = Notch::new(Gateway::new(String::new()));
        app.expanded = true;
        app.update(Msg::SelectTab(Tab::Timer));
        assert_eq!(app.tab, Tab::Timer);
        app.update(Msg::Timer(TimerMsg::Preset(1)));
        assert_eq!(app.timer.left, 60);
        app.update(Msg::Timer(TimerMsg::Toggle));
        app.update(Msg::Timer(TimerMsg::Tick(0)));
        assert!(app.timer.is_running() && app.timer.left == 60, "a tick of an earlier start");
    }

    #[test]
    fn every_settings_page_shows_its_controls() {
        let glass = platform::window::has_glass().then_some(platform::window::GLASS_NAME);
        for (page, role, label) in [
            (Page::General, AccessRole::Switch, Some("Open on hover")),
            (Page::General, AccessRole::Button, Some("Quit eay-notch")),
            (Page::Appearance, AccessRole::Button, Some("Preview animation")),
            (Page::Appearance, AccessRole::Switch, glass),
            (Page::Music, AccessRole::Switch, Some("Show what is playing")),
            (Page::Updates, AccessRole::Button, Some("Check now")),
        ] {
            let mut app = Notch::new(Gateway::new(String::new()));
            app.page = page;
            let ui = ui::alone(app);
            assert!(label.is_none_or(|l| ui.find_by_role_and_label(role, l).is_some()), "{page:?}: {label:?}");
        }
    }
}
