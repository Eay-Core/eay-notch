//! Blocking client for a local `eay-core` gateway. Call it off the UI thread.

use serde::Deserialize;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader};
use std::time::{Duration, Instant};
use ureq::{Agent, Body, http::Response};

/// Latest activity of one agent run, from `/gateway/events`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Deserialize)]
pub struct Event {
    pub id: String,
    pub agent: Option<String>,
    pub phase: String,
    pub message: String,
}

impl Event {
    pub fn is_finished(&self) -> bool {
        matches!(self.phase.as_str(), "completed" | "failed" | "cancelled")
    }

    /// Phases after which the pending approval list differs.
    fn changes_approvals(&self) -> bool {
        matches!(
            self.phase.as_str(),
            "awaiting_approval" | "approved" | "denied"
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
        if let Ok(token) = std::env::var("EAY_GATEWAY_ADMIN_TOKEN") {
            req = req.header("x-admin-token", token);
        }
        check(req.call())
    }

    fn post(&self, path: &str, headers: &[(&str, String)], body: &Value) -> Result<Value> {
        let mut req = self.http.post(format!("{}{path}", self.base));
        if let Ok(token) = std::env::var("EAY_GATEWAY_ADMIN_TOKEN") {
            req = req.header("x-admin-token", token);
        }
        for (name, value) in headers {
            req = req.header(*name, value);
        }
        check(req.send_json(body))?
            .body_mut()
            .read_json()
            .map_err(|e| e.to_string())
    }

    /// Follows the event stream until it drops. `on_event` also gets the approval list
    /// when the event changed it. `on_connect` gets the gateway's version and the open approvals.
    ///
    /// Asks for `/health` every minute as well. An open stream does not count as use, so
    /// `--idle-exit` would stop the gateway under us, and a gateway that is shutting down waits
    /// for the stream to close, so holding on to it blocks the next one from starting.
    pub fn follow(
        &self,
        on_connect: impl FnOnce(String, Vec<Approval>),
        mut on_event: impl FnMut(Event, Option<Vec<Approval>>),
    ) -> Result<()> {
        let stream = self.get("/gateway/events")?;
        let health: Value = self.get("/health")?.body_mut().read_json().map_err(|e| e.to_string())?;
        on_connect(health["version"].as_str().unwrap_or("unknown").into(), self.approvals()?);
        let mut checked = Instant::now();
        for line in BufReader::new(stream.into_body().into_reader()).lines() {
            let line = line.map_err(|e| e.to_string())?;
            // The gateway sends a comment line at least every 15 seconds, so this comes around.
            if checked.elapsed() > Duration::from_secs(60) {
                self.get("/health")?;
                checked = Instant::now();
            }
            let Some(event) = parse_event(&line) else {
                continue;
            };
            let approvals = if event.changes_approvals() {
                Some(self.approvals()?)
            } else {
                None
            };
            on_event(event, approvals);
        }
        Ok(())
    }

    pub fn approvals(&self) -> Result<Vec<Approval>> {
        #[derive(Deserialize)]
        struct List {
            approvals: Vec<Approval>,
        }
        let list: List = self
            .get("/gateway/approvals")?
            .body_mut()
            .read_json()
            .map_err(|e| e.to_string())?;
        Ok(list.approvals)
    }

    pub fn decide(&self, id: &str, approve: bool) -> Result<()> {
        self.post(
            &format!("/gateway/approvals/{id}"),
            &[],
            &json!({ "approve": approve }),
        )?;
        Ok(())
    }

    /// Runs one task to completion. Tools that write wait for approval in the notch.
    pub fn ask(&self, prompt: &str) -> Result<String> {
        let model = std::env::var("EAY_NOTCH_MODEL").unwrap_or_else(|_| "auto".into());
        let mut headers = vec![
            ("x-eay-app", "eay-notch".to_string()),
            ("x-eay-approval", "manual_for_writes".to_string()),
        ];
        if let Ok(project) = std::env::var("EAY_NOTCH_PROJECT") {
            headers.push(("x-eay-project", project));
        }
        let body = json!({ "model": model, "messages": [{ "role": "user", "content": prompt }] });
        let reply = self.post("/v1/chat/completions", &headers, &body)?;
        reply["choices"][0]["message"]["content"]
            .as_str()
            .map(String::from)
            .ok_or_else(|| "The agent returned no text".into())
    }
}

fn check(res: std::result::Result<Response<Body>, ureq::Error>) -> Result<Response<Body>> {
    let mut res = res.map_err(|e| e.to_string())?;
    if res.status().is_success() {
        return Ok(res);
    }
    let body: Value = res.body_mut().read_json().unwrap_or_default();
    let error = &body["error"];
    Err(match error["message"].as_str().or(error.as_str()) {
        Some(message) => message.into(),
        None => format!("Gateway returned {}", res.status()),
    })
}

fn parse_event(line: &str) -> Option<Event> {
    serde_json::from_str(line.strip_prefix("data:")?).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_only_event_data_lines() {
        let line = r#"data: {"id":"r1","parent_id":null,"agent":"builder","phase":"awaiting_approval","message":"m","target":null,"tool":"run_command","ts":1.5}"#;
        let event = parse_event(line).unwrap();
        assert_eq!(event.agent.as_deref(), Some("builder"));
        assert!(event.changes_approvals() && !event.is_finished());
        assert!(parse_event("event: awaiting_approval").is_none());
        assert!(parse_event(": keep-alive").is_none());
    }

    /// Answers one request and returns what the client sent.
    fn serve(status: &str, body: &str) -> (Gateway, std::thread::JoinHandle<String>) {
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
    fn ask_requires_approval_for_writes_and_returns_the_answer() {
        let (gateway, server) = serve("200 OK", r#"{"choices":[{"message":{"content":"Done"}}]}"#);
        assert_eq!(gateway.ask("ship it"), Ok("Done".into()));
        let request = server.join().unwrap();
        assert!(
            request.contains("x-eay-approval: manual_for_writes"),
            "{request}"
        );
        assert!(request.contains("x-eay-app: eay-notch"), "{request}");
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
