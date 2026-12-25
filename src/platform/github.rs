//! Signing in to GitHub, and asking it for workflow runs. Blocks; call it off the UI thread.

use super::gateway::{curl_with, program_dirs, run};
use super::keychain;
use crate::core::actions::{Run, read_repos, read_runs};
use std::time::{SystemTime, UNIX_EPOCH};

/// Name of the token in the keychain.
const TOKEN: &str = "github";
const API: &str = "https://api.github.com";
const CLI: &str = if cfg!(windows) { "gh.exe" } else { "gh" };
/// How many of the repositories the user pushed to last are watched.
pub const RECENT: usize = 10;

/// How the user is signed in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Login {
    Out,
    /// The GitHub CLI is signed in on this computer.
    Cli,
    /// A personal access token in the keychain.
    Token,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Found {
    pub login: Login,
    /// The newest first.
    pub runs: Vec<Run>,
    /// Repositories from the settings that GitHub did not show.
    pub hidden: Vec<String>,
}

pub fn login() -> Login {
    secret().map_or(Login::Out, |(login, _)| login)
}

fn secret() -> Option<(Login, String)> {
    let cli = || {
        let gh = program_dirs().map(|dir| dir.join(CLI)).find(|bin| bin.is_file())?;
        run(&gh, &["auth", "token", "--hostname", "github.com"]).ok()
    };
    let token = |login, text: String| is_token(text.trim()).then(|| (login, text.trim().to_string()));
    cli().and_then(|t| token(Login::Cli, t)).or_else(|| token(Login::Token, keychain::read(TOKEN)?))
}

/// Tokens are written between quotes for `curl` and the keychain.
fn is_token(text: &str) -> bool {
    !text.is_empty() && text.chars().all(|c| c.is_ascii_graphic() && !matches!(c, '"' | '\\'))
}

/// Keeps `token` in the keychain, if GitHub accepts it.
pub fn save(token: &str) -> Result<(), String> {
    let token = token.trim();
    if !is_token(token) {
        return Err("That is not a GitHub token".into());
    }
    get(token, "/user")?;
    keychain::write(TOKEN, token)
}

pub fn forget() -> Result<(), String> {
    keychain::delete(TOKEN)
}

/// Unfinished runs in the repositories the user pushed to last and in `more`.
pub fn runs(more: &[String]) -> Result<Found, String> {
    let Some((login, token)) = secret() else {
        return Ok(Found { login: Login::Out, runs: Vec::new(), hidden: Vec::new() });
    };
    let mut repos = read_repos(&get(&token, &format!("/user/repos?sort=pushed&per_page={RECENT}"))?)?;
    let more: Vec<&String> = more.iter().filter(|m| !repos.iter().any(|r| r.eq_ignore_ascii_case(m))).collect();
    let recent = repos.len();
    repos.extend(more.into_iter().cloned());

    // shortcut: reads the 10 newest runs of each repository, so an older one that still runs is
    // missed. Ask with `status=` for each state once that happens, at twice the requests.
    let answers: Vec<_> = std::thread::scope(|s| {
        let ask = |repo: &str| get(&token, &format!("/repos/{repo}/actions/runs?per_page=10&exclude_pull_requests=true"));
        let threads: Vec<_> = repos.iter().map(|repo| s.spawn(move || ask(repo))).collect();
        threads.into_iter().map(|t| t.join().unwrap_or_else(|_| Err("GitHub could not be asked".into()))).collect()
    });
    if let Some(Err(e)) = answers.first()
        && answers.iter().all(Result::is_err)
    {
        return Err(e.clone());
    }
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    let mut found = Found { login, runs: Vec::new(), hidden: Vec::new() };
    for (i, (repo, answer)) in repos.into_iter().zip(answers).enumerate() {
        match answer {
            Ok(answer) => found.runs.extend(read_runs(&answer, now)?),
            // Actions can be turned off in a repository. Only the ones the user typed need a word.
            Err(_) if i < recent => {}
            Err(_) => found.hidden.push(repo),
        }
    }
    found.runs.sort_by_key(|r| r.seconds);
    Ok(found)
}

fn get(token: &str, path: &str) -> Result<Vec<u8>, String> {
    // Through stdin, because every program can read the arguments of another.
    let config = format!("header = \"Authorization: Bearer {token}\"");
    let mut args = vec!["-fsS", "--max-time", "20", "-H", "Accept: application/vnd.github+json", "-K", "-"];
    if cfg!(not(windows)) {
        // The `curl` of Windows cannot unpack.
        args.push("--compressed");
    }
    let url = format!("{API}{path}");
    args.push(&url);
    curl_with(&args, &config).map_err(|e| match e {
        e if e.contains("error: 401") => "GitHub did not accept the login. It may have expired.".into(),
        e if e.contains("error: 403") || e.contains("error: 429") => "GitHub refused: too many requests, or the login may not read this.".into(),
        e => format!("Could not ask GitHub. {e}"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_token_cannot_break_out_of_its_quotes() {
        assert!(is_token("ghp_aB3") && is_token("github_pat_11A_b.c-d"));
        for wrong in ["", "a b", "a\"b", "a\\b", "a\nurl = x"] {
            assert!(!is_token(wrong), "{wrong:?}");
        }
    }

    #[test]
    fn the_keychain_gives_back_what_it_got() {
        let name = "test";
        keychain::write(name, "first").unwrap();
        keychain::write(name, "second_-.").unwrap();
        assert_eq!(keychain::read(name).as_deref(), Some("second_-."));
        keychain::delete(name).unwrap();
        assert_eq!(keychain::read(name), None);
    }

    #[test]
    #[ignore = "needs the network and a login of the GitHub CLI"]
    fn asks_the_real_github() {
        let found = runs(&["Eay-Core/does-not-exist".into()]).unwrap();
        if found.login == Login::Out {
            // CI runs the ignored tests too, but has no login.
            return;
        }
        assert_eq!(found.hidden, ["Eay-Core/does-not-exist"]);
    }
}
