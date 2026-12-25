//! Which agents are at work, made from the events of the gateway.
//!
//! An event belongs to one request, and an app like Claude Code sends one after the other: a model
//! answers, the app runs the tool it asked for, and the next request follows. All of that is one
//! piece of work here.

use super::brand::Brand;
use super::gateway::Event;
use std::time::{Duration, Instant};

/// An answer without a tool call is the last one, unless the next request comes this soon.
const PAUSE: Duration = Duration::from_secs(4);
/// The longest an app may take for a tool. After that nobody is at work any more.
const TOOL: Duration = Duration::from_secs(180);
/// The longest a model may write without an event.
const SILENCE: Duration = Duration::from_secs(600);
/// Shorter work is no news when it is done.
const WORTH_TELLING: Duration = Duration::from_secs(30);

#[derive(Debug, Clone)]
pub struct Work {
    /// Of the agent, or of the provider.
    pub name: String,
    pub brand: Option<Brand>,
    pub model: String,
    phase: String,
    /// What the gateway says about a tool that it ran.
    detail: String,
    since: Instant,
    seen: Instant,
    /// Requests that are not answered yet.
    live: Vec<String>,
    /// The latest request, answered or not.
    last: String,
    /// Whether the last thing the model did was to ask for a tool.
    tool: bool,
}

impl Work {
    /// One word for the closed notch.
    pub fn word(&self) -> &'static str {
        match self.phase.as_str() {
            "generating" => "Writing",
            _ if self.tool => "Working",
            _ => "Thinking",
        }
    }

    pub fn doing(&self) -> &str {
        if self.tool && !self.detail.is_empty() { &self.detail } else { self.word() }
    }

    pub fn lasted(&self) -> Duration {
        self.seen - self.since
    }

    pub fn failed(&self) -> bool {
        self.phase == "failed"
    }
}

#[derive(Debug, Default)]
pub struct Works(pub Vec<Work>);

impl Works {
    pub fn note(&mut self, event: &Event, now: Instant) {
        let name = event.agent.clone().or_else(|| event.brand.as_ref().map(|b| b.name.clone()));
        let same_request = self.0.iter().position(|w| w.last == event.id || w.live.contains(&event.id));
        let found = same_request.or_else(|| self.0.iter().position(|w| Some(&w.name) == name.as_ref()));
        let i = match (found, name) {
            (Some(i), _) => i,
            (None, Some(name)) if !event.is_finished() => {
                self.0.push(Work {
                    name,
                    brand: None,
                    model: String::new(),
                    phase: String::new(),
                    detail: String::new(),
                    since: now,
                    seen: now,
                    live: Vec::new(),
                    last: String::new(),
                    tool: false,
                });
                self.0.len() - 1
            }
            // The first event of a request does not say who answers it. The next one does.
            _ => return,
        };
        let work = &mut self.0[i];
        work.seen = now;
        work.last.clone_from(&event.id);
        work.phase.clone_from(&event.phase);
        if event.brand.is_some() {
            work.brand.clone_from(&event.brand);
        }
        if let Some((_, model)) = event.target.as_deref().and_then(|t| t.rsplit_once('/')) {
            work.model = model.into();
        }
        if event.is_finished() {
            work.live.retain(|id| *id != event.id);
            if event.phase == "cancelled" && work.live.is_empty() {
                self.0.remove(i);
            }
            return;
        }
        if !work.live.contains(&event.id) {
            work.live.push(event.id.clone());
        }
        match event.phase.as_str() {
            "calling_tool" => {
                work.tool = true;
                // `Calling tool `mcp__server__name`...` before it runs, `Read src/app.rs` after.
                work.detail = match &event.tool {
                    Some(tool) if event.message.starts_with("Calling tool") => {
                        format!("Using {}", tool.rsplit("__").next().unwrap_or(tool).replace('_', " "))
                    }
                    _ => event.message.clone(),
                };
            }
            "thinking" | "generating" => work.tool = false,
            _ => {}
        }
    }

    /// Takes out the work that is over, and returns what the user may want to hear about.
    pub fn settle(&mut self, now: Instant) -> Vec<Work> {
        let mut news = Vec::new();
        self.0.retain(|w| {
            let quiet = now.saturating_duration_since(w.seen);
            let limit = match (w.live.is_empty(), w.tool && !w.failed()) {
                (true, false) => PAUSE,
                (true, true) => TOOL,
                (false, _) => SILENCE,
            };
            if quiet < limit {
                return true;
            }
            if limit == PAUSE && w.lasted() >= WORTH_TELLING {
                news.push(w.clone());
            }
            false
        });
        news
    }
}

/// `5m 12s`, or `1h 05m`.
pub fn span(time: Duration) -> String {
    let s = time.as_secs();
    match (s / 3_600, s / 60 % 60, s % 60) {
        (0, 0, s) => format!("{s}s"),
        (0, m, s) => format!("{m}m {s:02}s"),
        (h, m, _) => format!("{h}h {m:02}m"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(id: &str, phase: &str) -> Event {
        let brand = Some(Brand { name: "Claude".into(), logo: None });
        Event { id: id.into(), phase: phase.into(), target: Some("cc/claude-sonnet-5-5".into()), brand, ..Event::default() }
    }

    fn after(seconds: u64) -> Instant {
        static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
        *START.get_or_init(Instant::now) + Duration::from_secs(seconds)
    }

    #[test]
    fn requests_with_tools_between_them_are_one_piece_of_work() {
        let mut works = Works::default();
        works.note(&Event { id: "a".into(), phase: "preparing".into(), ..Event::default() }, after(0));
        assert!(works.0.is_empty(), "nobody knows yet who answers");
        works.note(&event("a", "thinking"), after(1));
        assert_eq!((works.0[0].word(), works.0[0].model.as_str()), ("Thinking", "claude-sonnet-5-5"));
        let tool = Event { tool: Some("mcp__files__read_file".into()), message: "Calling tool `x`...".into(), ..event("a", "calling_tool") };
        works.note(&tool, after(2));
        assert_eq!(works.0[0].doing(), "Using read file");
        works.note(&event("a", "completed"), after(3));
        assert!(works.settle(after(60)).is_empty());
        assert_eq!((works.0.len(), works.0[0].word()), (1, "Working"), "the app runs the tool");

        works.note(&event("b", "generating"), after(61));
        works.note(&event("b", "completed"), after(70));
        assert!(works.settle(after(72)).is_empty() && works.0.len() == 1, "the next request may follow");
        let news = works.settle(after(75));
        assert_eq!((news.len(), news[0].name.as_str(), span(news[0].lasted())), (1, "Claude", "1m 09s".into()));
        assert!(works.0.is_empty());
    }

    #[test]
    fn short_or_abandoned_work_ends_without_news() {
        let mut works = Works::default();
        works.note(&event("a", "generating"), after(0));
        works.note(&event("a", "completed"), after(5));
        assert!(works.settle(after(20)).is_empty() && works.0.is_empty());

        works.note(&event("b", "calling_tool"), after(30));
        works.note(&event("b", "completed"), after(90));
        assert!(works.settle(after(300)).is_empty() && works.0.is_empty(), "the user stopped the app in the middle");

        works.note(&event("c", "thinking"), after(400));
        works.note(&event("c", "cancelled"), after(500));
        assert!(works.0.is_empty());
    }

    #[test]
    fn two_agents_are_two_pieces_of_work_and_a_failure_is_news() {
        let mut works = Works::default();
        for (id, agent) in [("a", "builder"), ("b", "reviewer")] {
            works.note(&Event { agent: Some(agent.into()), ..event(id, "thinking") }, after(0));
        }
        assert_eq!(works.0.len(), 2);
        // Does not say who failed.
        works.note(&Event { id: "b".into(), phase: "failed".into(), ..Event::default() }, after(40));
        let news = works.settle(after(50));
        assert!(news.len() == 1 && news[0].name == "reviewer" && news[0].failed());
        assert_eq!(works.0.len(), 1);
    }
}
