//! What is left of the subscriptions connected to the gateway.

use super::brand::Brand;
use super::gateway::{Gateway, list};
use serde::Deserialize;
use serde_json::Value;

#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Limits {
    /// Accounts that used some of a limit, the tightest first.
    pub accounts: Vec<Account>,
    /// Accounts with everything left.
    pub full: Vec<Brand>,
    /// Accounts whose provider did not say, usually because they have to sign in again.
    pub unknown: Vec<Brand>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Account {
    pub brand: Brand,
    pub plan: String,
    pub windows: Vec<Window>,
}

/// One limit, such as five hours or a week.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Window {
    pub name: String,
    /// Percent.
    pub left: u8,
    /// Seconds since 1970.
    pub resets_at: Option<u64>,
}

#[derive(Deserialize)]
struct Entry {
    provider: String,
    #[serde(default)]
    plan: Option<String>,
    enabled: bool,
    #[serde(default)]
    quotas: Vec<Quota>,
    #[serde(default)]
    quota_message: Option<String>,
}

#[derive(Deserialize)]
struct Quota {
    name: String,
    total: f64,
    remaining_percentage: f64,
    #[serde(default)]
    reset_at: Option<f64>,
    #[serde(default)]
    unlimited: bool,
}

impl Gateway {
    /// Asks every provider, unless the gateway did in the last two minutes, so this can take seconds.
    pub fn limits(&self) -> Result<Limits, String> {
        Ok(parse(&self.get_json("/gateway/accounts/usage?days=1")?))
    }
}

fn parse(v: &Value) -> Limits {
    let entries: Vec<Entry> = list(&v["usage"]);
    // Paused accounts are not used, so their limits do not matter now.
    let entries: Vec<Entry> = entries.into_iter().filter(|e| e.enabled).collect();
    let mut limits = Limits::default();
    for (i, e) in entries.iter().enumerate() {
        let mut brand = Brand::of(&e.provider);
        // A number and not the label: that is mostly an email address, and the notch is always on screen.
        let same = |all: &[Entry]| all.iter().filter(|o| o.provider == e.provider).count();
        if same(&entries) > 1 {
            brand.name = format!("{} {}", brand.name, same(&entries[..=i]));
        }
        // Some providers list limits that the plan does not have, with a total of 0.
        let windows: Vec<Window> = e
            .quotas
            .iter()
            .filter(|q| !q.unlimited && q.total > 0.0)
            .map(|q| Window { name: title(&q.name), left: q.remaining_percentage.round() as u8, resets_at: q.reset_at.map(|at| at as u64) })
            .collect();
        if windows.iter().any(|w| w.left < 100) {
            limits.accounts.push(Account { brand, plan: title(e.plan.as_deref().unwrap_or_default()), windows });
        } else if !windows.is_empty() {
            limits.full.push(brand);
        } else if e.quota_message.is_some() {
            limits.unknown.push(brand);
        }
    }
    limits.accounts.sort_by_key(|a| a.windows.iter().map(|w| w.left).min());
    limits
}

/// `premium_interactions` as `Premium interactions`.
fn title(name: &str) -> String {
    let name = name.replace('_', " ");
    let mut letters = name.chars();
    letters.next().map_or_else(String::new, |first| first.to_uppercase().chain(letters).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_tightest_account_comes_first_and_emails_stay_out() {
        let account = |provider: &str, enabled: bool, quotas: Value, message: Value| {
            json!({ "provider": provider, "email": "me@example.com", "label": "me@example.com", "plan": "KIRO FREE", "enabled": enabled,
                "quotas": quotas, "quota_message": message })
        };
        let quota = |name: &str, total: f64, left: f64| json!({ "name": name, "used": 0.0, "total": total, "remaining_percentage": left, "reset_at": 1798057200.5, "unlimited": false });
        let limits = parse(&json!({ "usage": [
            account("antigravity", true, json!([quota("Gemini (Weekly)", 100.0, 51.3)]), json!(null)),
            account("claude", true, json!([quota("session (5h)", 100.0, 30.0), quota("weekly (7d)", 100.0, 21.0)]), json!(null)),
            account("claude", false, json!([quota("session (5h)", 100.0, 1.0)]), json!(null)),
            account("codex", true, json!([]), json!("refresh failed")),
            account("codex", true, json!([quota("session", 100.0, 100.0)]), json!(null)),
            account("copilot", true, json!([quota("premium_interactions", 0.0, 0.0)]), json!(null)),
            account("zed", true, json!([]), json!(null)),
        ] }));
        let names: Vec<_> = limits.accounts.iter().map(|a| a.brand.name.as_str()).collect();
        assert_eq!(names, ["Claude", "Antigravity"]);
        assert_eq!(limits.accounts[0].windows[1], Window { name: "Weekly (7d)".into(), left: 21, resets_at: Some(1_798_057_200) });
        assert_eq!((limits.full[0].name.as_str(), limits.full.len()), ("Codex 2", 1));
        assert_eq!((limits.unknown[0].name.as_str(), limits.unknown.len()), ("Codex 1", 1));
        assert!(!format!("{:?}", limits.accounts.iter().map(|a| (&a.brand.name, &a.plan)).collect::<Vec<_>>()).contains('@'));
        assert_eq!(parse(&json!({})), Limits::default());
    }
}
