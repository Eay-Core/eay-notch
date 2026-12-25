//! Workflow runs on GitHub that are not finished yet.

use serde::Deserialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum State {
    Running,
    Queued,
    /// For someone to approve a deployment.
    Waiting,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Run {
    pub repo: String,
    /// The commit or pull request it runs for.
    pub title: String,
    pub workflow: String,
    pub branch: String,
    pub state: State,
    /// Since it started.
    pub seconds: i64,
    pub url: String,
}

#[derive(Deserialize)]
struct Answer {
    workflow_runs: Vec<Raw>,
}

#[derive(Deserialize)]
struct Raw {
    name: Option<String>,
    display_title: Option<String>,
    head_branch: Option<String>,
    status: Option<String>,
    run_started_at: Option<String>,
    html_url: String,
    repository: Repo,
}

#[derive(Deserialize)]
struct Repo {
    full_name: String,
}

/// The unfinished runs in an answer of `/actions/runs`. `now` is in seconds since 1970.
pub fn read_runs(answer: &[u8], now: i64) -> Result<Vec<Run>, String> {
    let answer: Answer = serde_json::from_slice(answer).map_err(|_| "GitHub sent an answer that cannot be read")?;
    let unfinished = answer.workflow_runs.into_iter().filter_map(|r| {
        let state = match r.status.as_deref()? {
            "completed" => return None,
            "in_progress" => State::Running,
            "waiting" => State::Waiting,
            _ => State::Queued,
        };
        let started = r.run_started_at.as_deref().and_then(unix_time).unwrap_or(now);
        Some(Run {
            repo: r.repository.full_name,
            title: r.display_title.unwrap_or_default(),
            workflow: r.name.unwrap_or_default(),
            branch: r.head_branch.unwrap_or_default(),
            state,
            seconds: (now - started).max(0),
            url: r.html_url,
        })
    });
    Ok(unfinished.collect())
}

/// Names of the repositories in an answer of `/user/repos`.
pub fn read_repos(answer: &[u8]) -> Result<Vec<String>, String> {
    let repos: Vec<Repo> = serde_json::from_slice(answer).map_err(|_| "GitHub sent an answer that cannot be read")?;
    Ok(repos.into_iter().map(|r| r.full_name).collect())
}

/// What the user typed, as `owner/name` each. Links to a repository work too.
pub fn parse_repos(text: &str) -> Result<Vec<String>, String> {
    let mut repos: Vec<String> = Vec::new();
    for word in text.split([',', ' ', '\n']).filter(|w| !w.is_empty()) {
        let name = word.trim_start_matches("https://github.com/").trim_end_matches('/');
        // They become a part of a web address.
        let is_name = |s: &str| !matches!(s, "" | "." | "..") && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
        if !name.split_once('/').is_some_and(|(owner, repo)| is_name(owner) && is_name(repo)) {
            return Err(format!("“{word}” is not a repository. Write owner/name."));
        }
        if !repos.iter().any(|r| r.eq_ignore_ascii_case(name)) {
            repos.push(name.into());
        }
    }
    Ok(repos)
}

/// `2026-12-25T10:13:32Z` in seconds since 1970.
fn unix_time(time: &str) -> Option<i64> {
    let number = |from: usize, to: usize| time.get(from..to)?.parse::<i64>().ok();
    let (year, month, day) = (number(0, 4)?, number(5, 7)?, number(8, 10)?);
    // Howard Hinnant's days_from_civil, the way back from `usage::date`.
    let year = year - i64::from(month <= 2);
    let era = year.div_euclid(400);
    let yoe = year.rem_euclid(400);
    let doy = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let days = era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468;
    Some(days * 86_400 + number(11, 13)? * 3_600 + number(14, 16)? * 60 + number(17, 19)?)
}

/// How long something runs, in words.
pub fn duration(seconds: i64) -> String {
    match seconds / 60 {
        0 => "under 1 min".into(),
        m @ 1..60 => format!("{m} min"),
        m @ 60..1_440 => format!("{} h {} min", m / 60, m % 60),
        m => format!("{} d {} h", m / 1_440, m / 60 % 24),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn times_are_right_around_leap_days_and_new_year() {
        for (time, seconds) in [
            ("1970-01-01T00:00:00Z", 0),
            ("2024-02-29T00:00:00Z", 19_782 * 86_400),
            ("2024-03-01T00:00:01Z", 19_783 * 86_400 + 1),
            ("2025-12-31T23:59:59Z", 20_454 * 86_400 - 1),
        ] {
            assert_eq!(unix_time(time), Some(seconds), "{time}");
        }
        assert_eq!(unix_time("soon"), None);
    }

    #[test]
    fn only_unfinished_runs_are_kept() {
        let run = |status: &str| {
            json!({
                "name": "CI", "display_title": "fix: a bug", "head_branch": "main", "status": status, "conclusion": null,
                "run_started_at": "1970-01-01T00:10:00Z", "html_url": "https://github.com/a/b/actions/runs/1",
                "repository": { "full_name": "a/b", "private": false },
            })
        };
        let answer = json!({ "total_count": 4, "workflow_runs": [run("completed"), run("in_progress"), run("pending"), run("waiting")] });
        let runs = read_runs(answer.to_string().as_bytes(), 780).unwrap();
        assert_eq!(runs.iter().map(|r| r.state).collect::<Vec<_>>(), [State::Running, State::Queued, State::Waiting]);
        assert_eq!((runs[0].repo.as_str(), runs[0].seconds), ("a/b", 180));
        assert!(read_runs(b"<html>", 0).is_err());
    }

    #[test]
    fn typed_repositories_are_checked() {
        assert_eq!(parse_repos("a/b, https://github.com/c/d.rs/ A/B"), Ok(vec!["a/b".into(), "c/d.rs".into()]));
        assert_eq!(parse_repos(" "), Ok(vec![]));
        for wrong in ["name", "a/b/c", "a/..", "a/b?x=1", "/b"] {
            assert!(parse_repos(wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn durations_read_well() {
        for (seconds, text) in [(5, "under 1 min"), (60, "1 min"), (3_900, "1 h 5 min"), (90_000, "1 d 1 h")] {
            assert_eq!(duration(seconds), text);
        }
    }
}
