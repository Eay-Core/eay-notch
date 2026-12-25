//! What the agents on the gateway are doing, and what they wait for.

use super::{FIELD_ANSWER, Msg, Notch, Tab};
use crate::core::gateway::{Event, Question, Waiting};
use serde_json::{Map, Value, json};
use std::time::Instant;

#[derive(Clone, PartialEq, Eq, Hash)]
pub enum AgentsMsg {
    Event(Event),
    Waiting(Waiting),
    Decide(String, bool),
    ApproveAll,
    /// Picks or drops an option of the open question: number of the prompt, then of the option.
    Pick(usize, usize),
    Answer,
    Skip,
}

/// Answer to one prompt of the open question.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Reply {
    pub picked: Vec<usize>,
    pub text: String,
}

impl Notch {
    pub(super) fn update_agents(&mut self, msg: AgentsMsg) {
        match msg {
            AgentsMsg::Event(event) => {
                if event.is_finished() {
                    self.refresh_usage();
                }
                self.works.note(&event, Instant::now());
                self.track(event);
            }
            AgentsMsg::Waiting(waiting) => self.set_waiting(waiting),
            AgentsMsg::Decide(id, approve) => self.resolve(move |g| g.decide(&id, approve)),
            AgentsMsg::ApproveAll => {
                let ids: Vec<String> = self.approvals.iter().map(|a| a.id.clone()).collect();
                self.resolve(move |g| ids.iter().try_for_each(|id| g.decide(id, true)));
            }
            AgentsMsg::Pick(prompt, option) => {
                let several = self.questions.first().and_then(|q| q.questions.get(prompt)).is_some_and(|p| p.multi_select);
                if let Some(reply) = self.replies.get_mut(prompt) {
                    match reply.picked.iter().position(|o| *o == option) {
                        Some(i) => drop(reply.picked.remove(i)),
                        None if several => reply.picked.push(option),
                        None => reply.picked = vec![option],
                    }
                }
            }
            AgentsMsg::Answer => {
                if let Some(question) = self.questions.first()
                    && let Some(answers) = answers(question, &self.replies)
                {
                    let id = question.id.clone();
                    self.resolve(move |g| g.answer(&id, &answers));
                }
            }
            AgentsMsg::Skip => {
                if let Some(id) = self.questions.first().map(|q| q.id.clone()) {
                    self.resolve(move |g| g.answer(&id, &json!({ "_skipped": true })));
                }
            }
        }
    }

    /// Sends a decision, then asks what still waits. Even after an error: the usual one is that
    /// someone answered in another app.
    fn resolve(&mut self, send: impl FnOnce(&crate::core::gateway::Gateway) -> Result<(), String> + Send + 'static) {
        self.error = None;
        if let Some(handle) = self.handle.clone() {
            self.run(move |g| {
                if let Err(e) = send(g) {
                    handle.dispatch(Msg::Failed(e));
                }
                g.waiting().map_or_else(Msg::Failed, |w| Msg::Agents(AgentsMsg::Waiting(w)))
            });
        }
    }

    pub(super) fn set_waiting(&mut self, waiting: Waiting) {
        let has_new = waiting.approvals.iter().any(|a| !self.approvals.contains(a))
            || waiting.questions.iter().any(|q| !self.questions.contains(q));
        // What was typed belongs to the question on screen, so keep it only while that stays.
        if waiting.questions.first() != self.questions.first() {
            let prompts = waiting.questions.first().map_or(0, |q| q.questions.len());
            self.replies = vec![Reply::default(); prompts];
        }
        self.approvals = waiting.approvals;
        self.questions = waiting.questions;
        if has_new {
            self.open_for_news(Tab::Agents);
        }
    }

    /// Whether the open question can be sent.
    pub fn is_answered(&self) -> bool {
        self.questions.first().is_some_and(|q| answers(q, &self.replies).is_some())
    }

    pub(super) fn type_answer(&mut self, field: u64, text: &str) {
        let index = field.checked_sub(FIELD_ANSWER).map(|i| i as usize);
        if let Some(reply) = index.and_then(|i| self.replies.get_mut(i)) {
            reply.text = text.into();
        }
    }

    pub fn track(&mut self, event: Event) {
        let known = self.runs.iter().position(|r| r.id == event.id);
        if !event.is_finished() {
            match known {
                Some(i) => self.runs[i] = event,
                None => self.runs.push(event),
            }
            return;
        }
        if let Some(i) = known {
            self.runs.remove(i);
        }
        if !self.recent_runs.iter().any(|r| r.id == event.id) {
            self.recent_runs.insert(0, event);
            self.recent_runs.truncate(5);
        }
    }
}

/// The answers in the form the gateway wants, or `None` while a prompt has none.
fn answers(question: &Question, replies: &[Reply]) -> Option<Value> {
    let mut all = Map::new();
    for (prompt, reply) in question.questions.iter().zip(replies) {
        let mut given: Vec<&str> = reply.picked.iter().filter_map(|i| prompt.options.get(*i)).map(String::as_str).collect();
        let text = reply.text.trim();
        if !text.is_empty() {
            // Typing something else replaces a single choice, and adds to several.
            if !prompt.multi_select {
                given.clear();
            }
            given.push(text);
        }
        let answer = if prompt.multi_select { json!(given) } else { json!(given.first()?) };
        if given.is_empty() {
            return None;
        }
        all.insert(prompt.question.clone(), answer);
    }
    Some(Value::Object(all))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::gateway::{Gateway, Prompt};
    use crate::platform::CANVAS;
    use eayui_core::{EayApp, TestHarness};

    fn question() -> Question {
        let prompt = |question: &str, options: &[&str], multi_select| Prompt {
            question: question.into(),
            options: options.iter().map(|o| (*o).into()).collect(),
            multi_select,
        };
        let questions = vec![prompt("Which?", &["A", "B"], false), prompt("Where?", &["X", "Y"], true), prompt("Why?", &[], false)];
        Question { id: "ask_1".into(), agent: None, questions }
    }

    #[test]
    fn a_question_opens_the_panel_and_needs_every_answer() {
        let mut app = Notch::new(Gateway::new(String::new()));
        app.connected = true;
        let waiting = Waiting { questions: vec![question()], ..Waiting::default() };
        app.update(Msg::Agents(AgentsMsg::Waiting(waiting.clone())));
        assert!(app.expanded && app.tab == Tab::Agents);

        let mut ui = TestHarness::with_size(app, CANVAS.0, CANVAS.1);
        ui.advance(2.0);
        for option in ["A", "B", "X", "Y"] {
            assert!(ui.click(option), "{option}");
            ui.advance(0.1);
        }
        assert!(!ui.app().is_answered());
        ui.app_mut().on_field_change(FIELD_ANSWER + 2, " because ");
        assert!(ui.app().is_answered());
        let sent = answers(&question(), &ui.app().replies).unwrap();
        assert_eq!(sent, json!({ "Which?": "B", "Where?": ["X", "Y"], "Why?": "because" }));

        ui.app_mut().update(Msg::Agents(AgentsMsg::Waiting(waiting)));
        assert!(ui.app().is_answered(), "news about something else keeps the answers");
        ui.app_mut().update(Msg::Agents(AgentsMsg::Waiting(Waiting::default())));
        assert!(ui.app().replies.is_empty());
    }

    #[test]
    fn own_words_replace_a_single_choice_and_add_to_several() {
        let reply = |picked: &[usize], text: &str| Reply { picked: picked.to_vec(), text: text.into() };
        let replies = [reply(&[0], "C"), reply(&[0], "Z"), reply(&[], "w")];
        assert_eq!(answers(&question(), &replies).unwrap(), json!({ "Which?": "C", "Where?": ["X", "Z"], "Why?": "w" }));
    }
}
