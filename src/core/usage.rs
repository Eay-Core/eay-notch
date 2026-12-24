//! Tokens and estimated cost, from the gateway's analytics.

use super::brand::Brand;
use super::gateway::Gateway;
use serde_json::Value;
use std::time::{SystemTime, UNIX_EPOCH};

/// How far back to look, today included.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Range {
    #[default]
    Today,
    Week,
    Month,
}

impl Range {
    pub const ALL: [Self; 3] = [Self::Today, Self::Week, Self::Month];

    pub fn label(self) -> &'static str {
        match self {
            Self::Today => "Today",
            Self::Week => "7 days",
            Self::Month => "30 days",
        }
    }

    fn days(self) -> i64 {
        match self {
            Self::Today => 1,
            Self::Week => 7,
            Self::Month => 30,
        }
    }
}

/// Use of every app on this gateway together.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Usage {
    pub requests: u64,
    pub tokens: u64,
    /// Part of `tokens` that came from a provider's cache.
    pub cached: u64,
    /// Estimated cost, in millionths of a dollar. 0 if the gateway knows no price.
    pub micros: u64,
    /// Every day of the range, oldest first.
    pub days: Vec<Day>,
    /// Busiest first, like the lists below.
    pub providers: Vec<Share>,
    pub models: Vec<Share>,
    /// Empty before eay-core 0.20.
    pub apps: Vec<Share>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Day {
    /// Such as `24 Nov`.
    pub label: String,
    pub tokens: u64,
    pub requests: u64,
    pub micros: u64,
}

/// What one provider, model or app used.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Share {
    pub name: String,
    pub brand: Brand,
    pub tokens: u64,
    pub micros: u64,
}

impl Gateway {
    /// Use in `range`, for someone `utc_offset` minutes ahead of UTC.
    pub fn usage(&self, range: Range, utc_offset: i32) -> Result<Usage, String> {
        let v = self.get_json(&format!("/gateway/analytics?days={}&tz_offset_min={utc_offset}", range.days()))?;
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
        let today = (now + i64::from(utc_offset) * 60).div_euclid(86_400);
        Ok(parse(&v, range, today))
    }
}

/// `today` counts days since 1970.
fn parse(v: &Value, range: Range, today: i64) -> Usage {
    let count = |v: &Value| v.as_u64().unwrap_or(0);
    let micros = |v: &Value| (v["cost"].as_f64().unwrap_or(0.0) * 1e6).round() as u64;
    let list = |key: &str| v[key].as_array().map_or(&[][..], Vec::as_slice);
    let text = |v: &Value| v.as_str().unwrap_or("other").to_string();

    // The gateway leaves out days without requests.
    let days = (today - range.days() + 1..=today)
        .map(|day| {
            let (date, label) = date(day);
            let found = list("days").iter().find(|d| d["date"] == date.as_str());
            found.map_or(Day { label: label.clone(), ..Day::default() }, |d| Day {
                label,
                tokens: count(&d["input"]) + count(&d["output"]),
                requests: count(&d["requests"]),
                micros: micros(d),
            })
        })
        .collect();
    let mut usage = Usage { days, ..Usage::default() };
    for d in list("days") {
        usage.requests += count(&d["requests"]);
        usage.tokens += count(&d["input"]) + count(&d["output"]);
        usage.cached += count(&d["cached"]);
        usage.micros += micros(d);
    }

    for m in list("models") {
        let (provider, model) = (text(&m["provider"]), text(&m["model"]));
        let (tokens, micros) = (count(&m["tokens"]), micros(m));
        let brand = match usage.providers.iter_mut().find(|p| p.name == provider) {
            Some(p) => {
                p.tokens += tokens;
                p.micros += micros;
                p.brand.clone()
            }
            None => {
                let brand = Brand::of(&provider);
                usage.providers.push(Share { name: provider, brand: brand.clone(), tokens, micros });
                brand
            }
        };
        // `nvidia/nemotron-3` says no more than `nemotron-3` next to a logo.
        let name = model.rsplit('/').next().unwrap_or(&model).to_string();
        usage.models.push(Share { name, brand, tokens, micros });
    }
    usage.apps = list("apps")
        .iter()
        .map(|a| {
            let name = text(&a["app"]);
            Share { brand: Brand::of(&name), name, tokens: count(&a["tokens"]), micros: micros(a) }
        })
        .collect();
    for all in [&mut usage.providers, &mut usage.models, &mut usage.apps] {
        all.retain(|s| s.tokens > 0);
        all.sort_by_key(|s| std::cmp::Reverse(s.tokens));
    }
    usage
}

/// `2026-11-24` and `24 Nov` for a number of days since 1970.
fn date(days: i64) -> (String, String) {
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    // Howard Hinnant's civil_from_days: years start in March, so that a leap day comes last.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    (format!("{year}-{month:02}-{day:02}"), format!("{day} {}", MONTHS[month as usize - 1]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn dates_are_right_around_leap_days_and_new_year() {
        let cases = [(0, "1970-01-01"), (19_782, "2024-02-29"), (19_783, "2024-03-01"), (20_453, "2025-12-31"), (20_454, "2026-01-01")];
        for (days, expected) in cases {
            assert_eq!(date(days).0, expected);
        }
        assert_eq!(date(19_782).1, "29 Feb");
    }

    #[test]
    fn models_add_up_to_providers_and_quiet_days_are_filled_in() {
        let v = json!({
            "days": [
                { "date": "2025-12-30", "requests": 2, "input": 90, "output": 10, "cached": 40, "cost": 0.5 },
                { "date": "2026-01-01", "requests": 3, "input": 5, "output": 5, "cached": 0, "cost": 0.0019938 },
            ],
            "models": [
                { "provider": "claude", "model": "claude-sonnet-5-5", "tokens": 30, "cost": 0.5 },
                { "provider": "nvidia", "model": "nvidia/nemotron-3", "tokens": 50, "cost": 0.0 },
                { "provider": "nvidia", "model": "z-ai/glm-5.3-flash", "tokens": 30, "cost": 0.0 },
                { "provider": null, "model": null, "tokens": 0, "cost": 0.0 },
            ],
            "apps": [{ "app": null, "tokens": 2, "cost": 0.0 }, { "app": "eay-code", "tokens": 7, "cost": 0.0 }],
        });
        let u = parse(&v, Range::Week, 20_454);
        assert_eq!((u.requests, u.tokens, u.cached, u.micros), (5, 110, 40, 501_994));
        assert_eq!(u.days.iter().map(|d| d.tokens).collect::<Vec<_>>(), [0, 0, 0, 0, 100, 0, 10]);
        assert_eq!((u.days[4].requests, u.days[4].micros), (2, 500_000));
        assert_eq!((u.days[0].label.as_str(), u.days[6].label.as_str()), ("26 Dec", "1 Jan"));
        let names = |all: &[Share]| all.iter().map(|s| (s.name.clone(), s.tokens)).collect::<Vec<_>>();
        assert_eq!(names(&u.providers), [("nvidia".into(), 80), ("claude".into(), 30)]);
        assert_eq!(names(&u.models)[0], ("nemotron-3".into(), 50));
        assert_eq!(names(&u.apps), [("eay-code".into(), 7), ("other".into(), 2)]);
        // Without `apps`, and without anything at all.
        assert_eq!(parse(&json!({}), Range::Today, 0).days.len(), 1);
    }
}
