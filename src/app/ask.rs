//! Tasks handed to an agent from the notch.

use super::{FIELD_TASK, Msg, Notch, Tab};
use crate::core::ask::{Stop, Task};
use crate::core::gateway::Targets;
use eayui_core::{UiArena, spawn};

/// Answers kept, and sent along as the conversation so far.
const MAX_HISTORY: usize = 8;

pub const QUICK_PROMPTS: &[(&str, &str)] = &[
    ("Repo status", "Give a short status check on the current project."),
    ("Summarize diff", "Summarize the most recent changes concisely."),
    ("Find risks", "Point out any likely bugs or risks to double check."),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Picker {
    Agent,
    Project,
}

#[derive(Clone, PartialEq, Eq, Hash)]
pub enum AskMsg {
    Send,
    Preset(String),
    /// Next piece of the answer to the task with this number.
    Text(u64, String),
    Finished(u64, Result<(), String>),
    Stop,
    Clear,
    Targets(Targets),
    /// Shows the choices, or hides them again.
    Pick(Picker),
    Agent(Option<String>),
    Project(Option<String>),
    /// The global shortcut was pressed.
    Summon,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AskEntry {
    pub prompt: String,
    pub answer: String,
}

/// A task under way, with as much of its answer as there is.
pub struct Running {
    id: u64,
    stop: Stop,
    pub entry: AskEntry,
}

#[derive(Default)]
pub struct Ask {
    pub draft: String,
    pub running: Option<Running>,
    /// Newest first.
    pub history: Vec<AskEntry>,
    pub targets: Targets,
    pub picker: Option<Picker>,
    next_id: u64,
    /// Put the cursor in the task field as soon as it is on screen.
    focus: bool,
}

impl Notch {
    pub(super) fn update_ask(&mut self, msg: AskMsg) {
        match msg {
            AskMsg::Send => self.start_task(self.ask.draft.clone()),
            AskMsg::Preset(prompt) => self.start_task(prompt),
            AskMsg::Text(id, text) => {
                if let Some(running) = self.ask.running.as_mut().filter(|r| r.id == id) {
                    running.entry.answer += &text;
                }
            }
            AskMsg::Finished(id, result) => {
                // A stopped task still reports back, when nobody is waiting for it any more.
                if self.ask.running.as_ref().is_some_and(|r| r.id == id) {
                    self.finish_task();
                    self.error = result.err();
                    self.tab = Tab::Ask;
                    self.set_expanded(true);
                }
            }
            AskMsg::Stop => {
                if let Some(running) = &self.ask.running {
                    running.stop.stop();
                    self.finish_task();
                    self.feedback = Some("Stopped".into());
                }
            }
            AskMsg::Clear => self.ask.history.clear(),
            AskMsg::Targets(targets) => {
                // One that was deleted would make every task fail.
                let (agent, project) = (self.prefs.agent.clone(), self.prefs.project.clone());
                self.prefs.agent = agent.filter(|a| targets.agents.contains(a));
                self.prefs.project = project.filter(|p| targets.projects.iter().any(|(id, _)| id == p));
                self.ask.targets = targets;
            }
            AskMsg::Pick(picker) => {
                self.ask.picker = (self.ask.picker != Some(picker)).then_some(picker);
            }
            AskMsg::Agent(agent) => {
                self.prefs.agent = agent;
                self.picked();
            }
            AskMsg::Project(project) => {
                self.prefs.project = project;
                self.picked();
            }
            AskMsg::Summon => {
                if self.expanded && self.tab == Tab::Ask {
                    self.dismiss();
                } else {
                    self.open_tab(Tab::Ask);
                    self.set_expanded(true);
                    self.ask.focus = true;
                    self.summoned = true;
                    crate::platform::window::focus();
                }
            }
        }
    }

    fn picked(&mut self) {
        self.ask.picker = None;
        self.save_prefs();
    }

    fn start_task(&mut self, prompt: String) {
        let prompt = prompt.trim().to_string();
        if prompt.is_empty() || self.ask.running.is_some() || !self.connected {
            return;
        }
        self.ask.draft.clear();
        self.ask.picker = None;
        self.error = None;
        self.feedback = None;
        self.tab = Tab::Ask;
        self.ask.next_id += 1;
        let (id, stop) = (self.ask.next_id, Stop::default());
        let earlier = self.ask.history.iter().rev().filter(|e| !e.answer.is_empty());
        let task = Task {
            prompt: prompt.clone(),
            history: earlier.map(|e| (e.prompt.clone(), e.answer.clone())).collect(),
            agent: self.prefs.agent.clone(),
            project: self.prefs.project.clone(),
        };
        let entry = AskEntry { prompt, answer: String::new() };
        self.ask.running = Some(Running { id, stop: stop.clone(), entry });
        if let Some(handle) = self.handle.clone() {
            let gateway = self.gateway.clone();
            spawn(move || {
                let result = gateway.ask(&task, &stop, |text| handle.dispatch(Msg::Ask(AskMsg::Text(id, text))));
                handle.dispatch(Msg::Ask(AskMsg::Finished(id, result)));
            });
        }
    }

    /// Keeps what was answered so far. A task without any answer goes back into the field.
    fn finish_task(&mut self) {
        let Some(running) = self.ask.running.take() else {
            return;
        };
        if running.entry.answer.is_empty() {
            if self.ask.draft.is_empty() {
                self.ask.draft = running.entry.prompt;
            }
            return;
        }
        self.ask.history.insert(0, running.entry);
        self.ask.history.truncate(MAX_HISTORY);
    }

    pub(super) fn load_targets(&self) {
        if self.connected {
            self.run(|g| g.targets().map_or_else(Msg::Failed, |t| Msg::Ask(AskMsg::Targets(t))));
        }
    }

    /// The field can take the cursor only once it has been drawn.
    pub(super) fn step_focus(&mut self, arena: &mut UiArena) {
        if self.ask.focus {
            arena.focus_auto_field(FIELD_TASK);
            self.ask.focus = arena.focused_auto_field() != Some(FIELD_TASK);
            self.remeasure = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::gateway::Gateway;
    use crate::platform::CANVAS;
    use eayui_core::{AccessRole, EayApp, NamedKey, TestHarness};

    fn app() -> Notch {
        let mut app = Notch::new(Gateway::new(String::new()));
        app.connected = true;
        app
    }

    fn send(app: &mut Notch, msg: AskMsg) {
        app.update(Msg::Ask(msg));
    }

    #[test]
    fn an_answer_grows_and_a_stopped_task_ignores_what_comes_later() {
        let mut app = app();
        send(&mut app, AskMsg::Preset("one".into()));
        send(&mut app, AskMsg::Text(1, "Half".into()));
        assert_eq!(app.ask.running.as_ref().unwrap().entry.answer, "Half");
        send(&mut app, AskMsg::Stop);
        assert_eq!(app.ask.history, [AskEntry { prompt: "one".into(), answer: "Half".into() }]);

        send(&mut app, AskMsg::Preset("two".into()));
        send(&mut app, AskMsg::Text(1, "late".into()));
        send(&mut app, AskMsg::Finished(1, Err("Stopped".into())));
        assert_eq!(app.error, None);
        assert_eq!(app.ask.running.as_ref().unwrap().entry.answer, "", "the second task is still going");

        send(&mut app, AskMsg::Finished(2, Err("no provider".into())));
        assert_eq!((app.ask.draft.as_str(), app.error.as_deref()), ("two", Some("no provider")));
    }

    #[test]
    fn a_deleted_agent_is_no_longer_picked() {
        let mut app = app();
        app.prefs.agent = Some("gone".into());
        app.prefs.project = Some("prj_1".into());
        let projects = vec![("prj_1".into(), "Shop".into())];
        send(&mut app, AskMsg::Targets(Targets { agents: vec!["builder".into()], projects }));
        assert_eq!((app.prefs.agent, app.prefs.project), (None, Some("prj_1".into())));
    }

    #[test]
    fn the_shortcut_opens_a_field_that_is_ready_to_type_in_and_escape_closes_it() {
        let mut ui = TestHarness::with_size(app(), CANVAS.0, CANVAS.1);
        send(ui.app_mut(), AskMsg::Summon);
        for _ in 0..30 {
            ui.advance(1.0 / 30.0);
        }
        ui.type_text("hi");
        assert_eq!(ui.app().ask.draft, "hi");
        ui.press_key(NamedKey::Escape);
        assert!(!ui.app().expanded);
        assert_eq!(ui.app().ask.draft, "hi", "nothing typed is lost");
    }

    #[test]
    fn who_does_the_task_can_be_picked() {
        let mut app = app();
        (app.expanded, app.tab) = (true, Tab::Ask);
        app.ask.targets.agents = vec!["builder".into()];
        let mut ui = TestHarness::with_size(app, CANVAS.0, CANVAS.1);
        ui.advance(2.0);
        assert!(ui.click("Agent: auto"));
        ui.advance(0.1);
        assert!(ui.click("builder"));
        ui.advance(0.1);
        assert!(ui.find_by_role_and_label(AccessRole::Button, "Agent: builder").is_some());
        assert_eq!(ui.app().ask.picker, None);
    }
}
