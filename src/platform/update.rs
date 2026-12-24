//! Newest versions of the notch and of `eay-gateway`. Blocks; call it off the UI thread.

use super::gateway::curl;
pub use super::installer::install;

/// Versions of the newest releases: the notch and the gateway.
pub fn latest() -> Result<(String, String), String> {
    Ok((release("eay-notch")?, release("eay-core")?))
}

/// GitHub sends `releases/latest` on to the newest release. Its API would allow 60 requests an hour.
fn release(repo: &str) -> Result<String, String> {
    let headers = curl(&["-fsSI", "--max-time", "20", &format!("https://github.com/Eay-Core/{repo}/releases/latest")])
        .map_err(|e| format!("Could not look for updates. {e}"))?;
    version_in(&String::from_utf8_lossy(&headers)).ok_or_else(|| format!("GitHub names no release of {repo}"))
}

fn version_in(headers: &str) -> Option<String> {
    let (_, target) = headers.lines().filter_map(|l| l.split_once(": ")).find(|(name, _)| name.eq_ignore_ascii_case("location"))?;
    let (_, version) = target.trim().rsplit_once("/releases/tag/v")?;
    numbers(version).map(|_| version.into())
}

fn numbers(version: &str) -> Option<Vec<u32>> {
    version.split('.').map(|n| n.parse().ok()).collect()
}

/// Whether `latest` is a later version than `current`. Not for versions such as `0.4.0-rc.1`.
pub fn is_newer(latest: &str, current: &str) -> bool {
    matches!((numbers(latest), numbers(current)), (Some(l), Some(c)) if l > c)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_compared_by_number() {
        for (latest, current, newer) in [
            ("0.20.0", "0.19.0", true),
            ("0.10.0", "0.9.1", true),
            ("1.0.0", "0.99.9", true),
            ("0.3.0", "0.3.0", false),
            ("0.3.0", "0.4.0", false),
            ("0.4.0", "0.4.0-rc.1", false),
            ("0.4.0", "unknown", false),
        ] {
            assert_eq!(is_newer(latest, current), newer, "{latest} {current}");
        }
    }

    #[test]
    fn reads_the_version_github_redirects_to() {
        let to = |url: &str| version_in(&format!("HTTP/2 302 \r\nserver: github.com\r\nLocation: {url}\r\n\r\n"));
        assert_eq!(to("https://github.com/Eay-Core/eay-core/releases/tag/v0.20.0").as_deref(), Some("0.20.0"));
        assert_eq!(to("https://github.com/Eay-Core/eay-core/releases"), None);
        assert_eq!(to("https://github.com/Eay-Core/eay-core/releases/tag/v$(reboot)"), None);
    }

    #[test]
    #[ignore = "needs the network"]
    fn finds_the_real_releases() {
        let (notch, gateway) = latest().unwrap();
        assert!(!is_newer("0.3.0", &notch) && !is_newer("0.20.0", &gateway), "{notch} {gateway}");
    }
}
