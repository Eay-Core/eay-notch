//! Sends one task and reads the answer while it is written.
//!
//! This speaks HTTP/1.0 over its own socket, because a task has to stop the moment the user says
//! so: the gateway ends a run when its client hangs up, and `ureq` cannot hang up while it waits.

use super::gateway::{ADMIN_TOKEN, Gateway};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::sync::{Arc, Mutex};

/// What to do, and who does it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Task {
    pub prompt: String,
    /// Earlier prompts and answers, oldest first.
    pub history: Vec<(String, String)>,
    /// A saved agent. Without one, `EAY_NOTCH_MODEL` or `auto`.
    pub agent: Option<String>,
    /// Id of the project whose files the agent may work on, or `EAY_NOTCH_PROJECT`.
    pub project: Option<String>,
}

/// Hangs up on a running task, from any thread.
#[derive(Clone, Default)]
pub struct Stop(Arc<Mutex<(bool, Option<TcpStream>)>>);

impl Stop {
    pub fn stop(&self) {
        if let Ok(mut state) = self.0.lock() {
            state.0 = true;
            if let Some(stream) = state.1.take() {
                let _ = stream.shutdown(Shutdown::Both);
            }
        }
    }

    /// Fails if the task was stopped before it got this far.
    fn watch(&self, stream: &TcpStream) -> Result<(), String> {
        let mut state = self.0.lock().map_err(|e| e.to_string())?;
        if state.0 {
            return Err("Stopped".into());
        }
        state.1 = Some(stream.try_clone().map_err(|e| e.to_string())?);
        Ok(())
    }
}

impl Task {
    fn body(&self) -> String {
        let model = self.agent.as_ref().map_or_else(Gateway::model_name, |a| format!("agent/{a}"));
        let mut messages = Vec::new();
        for (prompt, answer) in &self.history {
            messages.push(json!({ "role": "user", "content": prompt }));
            messages.push(json!({ "role": "assistant", "content": answer }));
        }
        messages.push(json!({ "role": "user", "content": self.prompt }));
        json!({ "model": model, "messages": messages, "stream": true }).to_string()
    }

    fn head(&self, host: &str, length: usize) -> Result<String, String> {
        let mut head = format!(
            "POST /v1/chat/completions HTTP/1.0\r\nhost: {host}\r\ncontent-type: application/json\r\n\
             content-length: {length}\r\nx-eay-app: eay-notch\r\nx-eay-approval: manual_for_writes\r\n"
        );
        let project = self.project.clone().or_else(|| std::env::var("EAY_NOTCH_PROJECT").ok());
        for (name, value) in [("x-eay-project", project), ("x-admin-token", std::env::var(ADMIN_TOKEN).ok())] {
            if let Some(value) = value {
                if value.contains(['\r', '\n']) {
                    return Err(format!("{name} contains a line break"));
                }
                head += &format!("{name}: {value}\r\n");
            }
        }
        Ok(head + "\r\n")
    }
}

impl Gateway {
    /// Runs one task to completion, with each piece of the answer passed to `on_text`. Tools that
    /// write wait for approval in the notch.
    pub fn ask(&self, task: &Task, stop: &Stop, mut on_text: impl FnMut(String)) -> Result<(), String> {
        let host = self.base_url().trim_start_matches("http://");
        let mut stream = TcpStream::connect(host).map_err(|e| e.to_string())?;
        stop.watch(&stream)?;
        let body = task.body();
        let head = task.head(host, body.len())?;
        stream.write_all((head + &body).as_bytes()).map_err(|e| e.to_string())?;

        let mut reader = BufReader::new(stream);
        let ok = read_head(&mut reader)?;
        if !ok {
            let mut error = String::new();
            reader.read_to_string(&mut error).map_err(|e| e.to_string())?;
            let error = serde_json::from_str(&error).unwrap_or_default();
            return Err(super::gateway::error_message(&error).unwrap_or_else(|| "The gateway refused the task".into()));
        }
        let mut wrote = false;
        for line in reader.lines() {
            let line = line.map_err(|e| e.to_string())?;
            let Some(data) = line.strip_prefix("data:").map(str::trim) else {
                continue;
            };
            if data == "[DONE]" {
                return if wrote { Ok(()) } else { Err("The agent returned no text".into()) };
            }
            let chunk: Value = serde_json::from_str(data).unwrap_or_default();
            if let Some(error) = super::gateway::error_message(&chunk) {
                return Err(error);
            }
            if let Some(text) = chunk["choices"][0]["delta"]["content"].as_str().filter(|t| !t.is_empty()) {
                wrote = true;
                on_text(text.into());
            }
        }
        Err("The answer was cut off".into())
    }
}

/// Reads up to the blank line after the headers. Whether the status is a success.
fn read_head(reader: &mut impl BufRead) -> Result<bool, String> {
    let mut status = String::new();
    reader.read_line(&mut status).map_err(|e| e.to_string())?;
    loop {
        let mut line = String::new();
        let n = reader.read_line(&mut line).map_err(|e| e.to_string())?;
        if n == 0 {
            return Err("The gateway closed the connection".into());
        }
        if line.trim().is_empty() {
            return Ok(status.split(' ').nth(1).is_some_and(|code| code.starts_with('2')));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::gateway::tests::serve;
    use super::*;
    use std::time::Duration;

    fn collect(gateway: &Gateway, task: &Task) -> (Result<(), String>, String) {
        let mut text = String::new();
        let result = gateway.ask(task, &Stop::default(), |t| text += &t);
        (result, text)
    }

    #[test]
    fn a_follow_up_carries_the_conversation_and_asks_for_approval_of_writes() {
        let sse = "data: {\"choices\":[{\"delta\":{\"role\":\"assistant\"}}]}\n\n\
                   data: {\"choices\":[{\"delta\":{\"content\":\"All \"}}]}\n\n: ping\n\n\
                   data: {\"choices\":[{\"delta\":{\"content\":\"done\"}}]}\n\ndata: [DONE]\n\n";
        let (gateway, server) = serve("200 OK", sse);
        let task = Task {
            prompt: "and now?".into(),
            history: vec![("ship it".into(), "Shipped".into())],
            agent: Some("builder".into()),
            project: Some("prj_1".into()),
        };
        assert_eq!(collect(&gateway, &task), (Ok(()), "All done".into()));
        let request = server.join().unwrap();
        for part in ["x-eay-approval: manual_for_writes", "x-eay-app: eay-notch", "x-eay-project: prj_1", r#""model":"agent/builder""#] {
            assert!(request.contains(part), "{part} in {request}");
        }
        let order = ["ship it", "Shipped", "and now?"].map(|t| request.find(t).unwrap());
        assert!(order.is_sorted());
    }

    #[test]
    fn errors_are_passed_on_before_and_during_the_answer() {
        let task = Task { prompt: "x".into(), ..Task::default() };
        let (gateway, _s) = serve("502 Bad Gateway", r#"{"error":{"message":"no provider"}}"#);
        assert_eq!(collect(&gateway, &task).0, Err("no provider".into()));
        let late = "data: {\"choices\":[{\"delta\":{\"content\":\"Half\"}}]}\n\ndata: {\"error\":{\"message\":\"quota\"}}\n\n";
        let (gateway, _s) = serve("200 OK", late);
        assert_eq!(collect(&gateway, &task), (Err("quota".into()), "Half".into()));
        let (gateway, _s) = serve("200 OK", "data: {\"choices\":[{\"delta\":{\"content\":\"Half\"}}]}\n\n");
        assert!(collect(&gateway, &task).0.is_err(), "a cut-off answer is not a finished one");
        let bad = Task { project: Some("a\r\nx-eay-approval: auto".into()), ..task };
        assert!(bad.head("h", 0).is_err());
    }

    #[test]
    fn stopping_hangs_up_on_a_silent_gateway() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let gateway = Gateway::new(format!("http://{}", listener.local_addr().unwrap()));
        let stop = Stop::default();
        let remote = stop.clone();
        let asking = std::thread::spawn(move || {
            gateway.ask(&Task { prompt: "x".into(), ..Task::default() }, &stop, |_| {})
        });
        let (mut client, _) = listener.accept().unwrap();
        client.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        // The request has arrived, so the task is under way.
        assert!(client.read(&mut [0; 16]).unwrap() > 0);
        remote.stop();
        assert!(asking.join().unwrap().is_err());
        assert!(client.read_to_end(&mut Vec::new()).is_ok(), "the gateway sees the connection close");
    }
}
