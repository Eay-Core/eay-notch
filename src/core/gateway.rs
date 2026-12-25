//! Blocking client for a local `eay-core` gateway. Call it off the UI thread.

use super::brand::Brand;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::time::{Duration, Instant};
use ureq::{Agent, Body, http::Response};

/// Latest activity of one agent run, from `/gateway/events`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Deserialize)]
pub struct Event {
    pub id: String,
    pub agent: Option<String>,
    pub phase: String,
    pub message: String,
    /// Provider and model, such as `claude/claude-sonnet-5-5`.
    #[serde(default)]
    pub target: Option<String>,
    #[serde(default)]
    pub tool: Option<String>,
    /// Of the provider in `target`.
    #[serde(skip)]
    pub brand: Option<Brand>,
}

impl Event {
    pub fn is_finished(&self) -> bool {
        matches!(self.phase.as_str(), "completed" | "failed" | "cancelled")
    }

    /// Whether an agent is at work. The gateway also reports changes of tasks and settings here,
    /// which never finish.
    pub fn is_work(&self) -> bool {
        const PHASES: [&str; 8] =
            ["queued", "preparing", "routing", "waiting_upstream", "thinking", "calling_tool", "generating", "failover"];
        self.is_finished() || self.changes_waiting() || PHASES.contains(&self.phase.as_str())
    }

    /// Phases after which something else is waiting for a person.
    fn changes_waiting(&self) -> bool {
        matches!(
            self.phase.as_str(),
            "awaiting_approval" | "approved" | "denied" | "awaiting_answer" | "answered" | "question_timeout"
        )
    }
}

/// A tool call waiting for a person.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Deserialize)]
pub struct Approval {
    pub id: String,
    pub agent: Option<String>,
    pub tool: String,
    pub arguments: Value,
}

/// One thing an agent wants to know.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Deserialize)]
pub struct Prompt {
    pub question: String,
    /// Empty for a free answer.
    #[serde(default)]
    pub options: Vec<String>,
    #[serde(default)]
    pub multi_select: bool,
}

/// An agent that waits for answers.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Deserialize)]
pub struct Question {
    pub id: String,
    pub agent: Option<String>,
    pub questions: Vec<Prompt>,
}

/// Everything that waits for a person.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Waiting {
    pub approvals: Vec<Approval>,
    pub questions: Vec<Question>,
}

/// Who can do a task, and where.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Targets {
    pub agents: Vec<String>,
    /// Id and name.
    pub projects: Vec<(String, String)>,
}

pub const ADMIN_TOKEN: &str = "EAY_GATEWAY_ADMIN_TOKEN";

#[derive(Clone)]
pub struct Gateway {
    base: String,
    http: Agent,
}

type Result<T> = std::result::Result<T, String>;

impl Gateway {
    /// Uses the gateway's own `EAY_GATEWAY_PORT` and `EAY_GATEWAY_ADMIN_TOKEN` variables.
    pub fn from_env() -> Self {
        let port = std::env::var("EAY_GATEWAY_PORT").unwrap_or_else(|_| "20129".into());
        Self::new(format!("http://127.0.0.1:{port}"))
    }

    pub fn new(base: String) -> Self {
        // Error bodies carry the gateway's explanation, so read them instead of failing early.
        // No proxy: the admin token must only ever go to this machine.
        let config = Agent::config_builder()
            .http_status_as_error(false)
            .proxy(None)
            .build();
        Self {
            base,
            http: config.into(),
        }
    }

    pub fn port(&self) -> &str {
        self.base.rsplit(':').next().unwrap_or_default()
    }

    pub fn base_url(&self) -> &str {
        &self.base
    }

    pub fn model_name() -> String {
        std::env::var("EAY_NOTCH_MODEL").unwrap_or_else(|_| "auto".into())
    }

    fn get(&self, path: &str) -> Result<Response<Body>> {
        let mut req = self.http.get(format!("{}{path}", self.base));
        if let Ok(token) = std::env::var(ADMIN_TOKEN) {
            req = req.header("x-admin-token", token);
        }
        check(req.call())
    }

    pub(super) fn get_json(&self, path: &str) -> Result<Value> {
        self.get(path)?.body_mut().read_json().map_err(|e| e.to_string())
    }

    fn post(&self, path: &str, body: &Value) -> Result<()> {
        let mut req = self.http.post(format!("{}{path}", self.base));
        if let Ok(token) = std::env::var(ADMIN_TOKEN) {
            req = req.header("x-admin-token", token);
        }
        check(req.send_json(body)).map(drop)
    }

    /// Follows the event stream until it drops. `on_event` also gets what waits for a
    /// person when the event changed it. `on_connect` gets the gateway's version and the same.
    ///
    /// Asks for `/health` every minute as well. An open stream does not count as use, so
    /// `--idle-exit` would stop the gateway under us, and a gateway that is shutting down waits
    /// for the stream to close, so holding on to it blocks the next one from starting.
    pub fn follow(
        &self,
        on_connect: impl FnOnce(String, Waiting),
        mut on_event: impl FnMut(Event, Option<Waiting>),
    ) -> Result<()> {
        let stream = self.get("/gateway/events")?;
        let health = self.get_json("/health")?;
        on_connect(health["version"].as_str().unwrap_or("unknown").into(), self.waiting()?);
        let mut checked = Instant::now();
        let ids = self.provider_ids();
        let mut brands: HashMap<String, Brand> = HashMap::new();
        for line in BufReader::new(stream.into_body().into_reader()).lines() {
            let line = line.map_err(|e| e.to_string())?;
            // The gateway sends a comment line at least every 15 seconds, so this comes around.
            if checked.elapsed() > Duration::from_secs(60) {
                self.get("/health")?;
                checked = Instant::now();
            }
            let Some(mut event) = parse_event(&line).filter(Event::is_work) else {
                continue;
            };
            if let Some((short, _)) = event.target.as_deref().and_then(|t| t.split_once('/')) {
                let brand = brands.entry(short.into()).or_insert_with(|| Brand::of(ids.get(short).map_or(short, String::as_str)));
                event.brand = Some(brand.clone());
            }
            let waiting = if event.changes_waiting() { Some(self.waiting()?) } else { None };
            on_event(event, waiting);
        }
        Ok(())
    }

    /// Ids of the providers by the short names that events have.
    fn provider_ids(&self) -> HashMap<String, String> {
        #[derive(Deserialize)]
        struct Provider {
            id: String,
            alias: String,
        }
        // The gateway only lists the ones with an API key, not the subscriptions.
        const SUBSCRIPTIONS: [(&str, &str); 18] = [
            ("cc", "claude"), ("cx", "codex"), ("gh", "copilot"), ("gc", "gemini-cli"), ("km", "kimi"), ("mu", "muse"),
            ("ns", "nous"), ("kc", "kilocode"), ("cl", "cline"), ("mmc", "minimax-code"), ("mmcg", "minimax-code-global"),
            ("ag", "antigravity"), ("gcli", "grok-cli"), ("cbcn", "codebuddy-cn"), ("cbi", "codebuddy-intl"),
            ("zc", "glm-coding"), ("kr", "kiro"), ("oc", "opencode"),
        ];
        // Without the list only some logos are missing.
        let listed: Vec<Provider> = self.get_json("/gateway/providers").map(|v| list(&v["providers"])).unwrap_or_default();
        let subscriptions = SUBSCRIPTIONS.map(|(alias, id)| (alias.into(), id.into()));
        listed.into_iter().map(|p| (p.alias, p.id)).chain(subscriptions).collect()
    }

    pub fn waiting(&self) -> Result<Waiting> {
        let mut approvals = self.get_json("/gateway/approvals")?;
        let approvals = serde_json::from_value(approvals["approvals"].take()).map_err(|e| e.to_string())?;
        // Older gateways have no questions, and one in an unknown form must not hide the rest.
        let questions = self.get_json("/gateway/questions").map(|v| list(&v["questions"])).unwrap_or_default();
        Ok(Waiting { approvals, questions })
    }

    pub fn decide(&self, id: &str, approve: bool) -> Result<()> {
        self.post(&format!("/gateway/approvals/{id}"), &json!({ "approve": approve }))
    }

    /// Sends the answers to a [`Question`], by question text.
    pub fn answer(&self, id: &str, answers: &Value) -> Result<()> {
        self.post(&format!("/gateway/questions/{id}"), &json!({ "answers": answers }))
    }

    pub fn targets(&self) -> Result<Targets> {
        #[derive(Deserialize)]
        struct Agent {
            name: String,
            #[serde(default = "yes")]
            enabled: bool,
        }
        fn yes() -> bool {
            true
        }
        #[derive(Deserialize)]
        struct Project {
            id: String,
            name: String,
        }
        let agents: Vec<Agent> = list(&self.get_json("/gateway/agents")?["agents"]);
        let projects: Vec<Project> = list(&self.get_json("/gateway/projects")?["projects"]);
        Ok(Targets {
            agents: agents.into_iter().filter(|a| a.enabled).map(|a| a.name).collect(),
            projects: projects.into_iter().map(|p| (p.id, p.name)).collect(),
        })
    }
}

/// The items of a JSON list that can be read.
pub(super) fn list<T: serde::de::DeserializeOwned>(value: &Value) -> Vec<T> {
    let items = value.as_array().into_iter().flatten();
    items.filter_map(|item| T::deserialize(item).ok()).collect()
}

/// The gateway's own explanation, if `body` is an error.
pub fn error_message(body: &Value) -> Option<String> {
    let error = &body["error"];
    error["message"].as_str().or(error.as_str()).map(String::from)
}

fn check(res: std::result::Result<Response<Body>, ureq::Error>) -> Result<Response<Body>> {
    let mut res = res.map_err(|e| e.to_string())?;
    if res.status().is_success() {
        return Ok(res);
    }
    let body: Value = res.body_mut().read_json().unwrap_or_default();
    Err(error_message(&body).unwrap_or_else(|| format!("Gateway returned {}", res.status())))
}

fn parse_event(line: &str) -> Option<Event> {
    serde_json::from_str(line.strip_prefix("data:")?).ok()
}

#[cfg(test)]
pub mod tests {
    use super::*;

    #[test]
    fn parses_only_event_data_lines() {
        let line = r#"data: {"id":"r1","parent_id":null,"agent":"builder","phase":"awaiting_approval","message":"m","target":null,"tool":"run_command","ts":1.5}"#;
        let event = parse_event(line).unwrap();
        assert_eq!(event.agent.as_deref(), Some("builder"));
        assert!(event.changes_waiting() && !event.is_finished());
        let task = parse_event(r#"data: {"id":"prj_1","agent":"tasks","phase":"task_created","message":"m"}"#).unwrap();
        assert!(event.is_work() && !task.is_work());
        assert!(parse_event("event: awaiting_approval").is_none());
        assert!(parse_event(": keep-alive").is_none());
    }

    /// Answers one request and returns what the client sent.
    pub fn serve(status: &str, body: &str) -> (Gateway, std::thread::JoinHandle<String>) {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let response = format!(
            "HTTP/1.1 {status}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
            body.len()
        );
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = String::new();
            // Requests here are JSON objects, so the body ends at its closing brace.
            while !request.contains("\r\n\r\n") || !request.trim_end().ends_with('}') {
                let mut buf = [0; 4096];
                let n = stream.read(&mut buf).unwrap();
                request.push_str(std::str::from_utf8(&buf[..n]).unwrap());
                if n == 0 {
                    break;
                }
            }
            stream.write_all(response.as_bytes()).unwrap();
            request
        });
        (Gateway::new(base), server)
    }

    #[test]
    fn a_question_in_an_unknown_form_does_not_hide_the_others() {
        let ask = |options: Value| json!({ "id": "ask_1", "run_id": "r", "agent": null, "questions": [{ "question": "Which?", "options": options }] });
        let found: Vec<Question> = list(&json!([ask(json!(["A", "B"])), ask(json!("A")), { "id": 3 }]));
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].questions[0].options, ["A", "B"]);
        assert!(!found[0].questions[0].multi_select);
    }

    #[test]
    fn decide_sends_the_choice_and_reports_the_gateway_error() {
        let (gateway, server) = serve("200 OK", r#"{"status":"denied"}"#);
        assert_eq!(gateway.decide("apr_1", false), Ok(()));
        let request = server.join().unwrap();
        assert!(
            request.starts_with("POST /gateway/approvals/apr_1 "),
            "{request}"
        );
        assert!(request.contains(r#""approve": false"#), "{request}");

        let (gateway, _server) = serve("404 Not Found", r#"{"error":{"message":"expired"}}"#);
        assert_eq!(gateway.decide("apr_1", true), Err("expired".into()));
    }
}
