//! Tokens and estimated cost, from the gateway's analytics.

use super::brand::Brand;
use super::gateway::Gateway;
use serde_json::Value;
use std::collections::BTreeMap;
use std::time::{SystemTime, UNIX_EPOCH};

/// Which days to look at.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Range {
    #[default]
    Today,
    Week,
    Month,
    TwoMonths,
    /// Since the first request.
    All,
    /// First and last day, as days since 1970.
    Between(i64, i64),
}

impl Range {
    /// The ones that need no dates.
    pub const FIXED: [Self; 5] = [Self::Today, Self::Week, Self::Month, Self::TwoMonths, Self::All];

    pub fn label(self) -> &'static str {
        match self {
            Self::Today => "Today",
            Self::Week => "7 days",
            Self::Month => "30 days",
            Self::TwoMonths => "60 days",
            Self::All => "All",
            Self::Between(..) => "Custom",
        }
    }

    /// First and last day. `None` for the first means as far back as there is anything.
    fn days(self, today: i64) -> (Option<i64>, i64) {
        match self {
            Self::Today => (Some(today), today),
            Self::Week => (Some(today - 6), today),
            Self::Month => (Some(today - 29), today),
            Self::TwoMonths => (Some(today - 59), today),
            Self::All => (None, today),
            Self::Between(from, to) => (Some(from), to.min(today)),
        }
    }
}

/// Columns of the chart. Longer ranges have weeks, or several weeks, in a column.
const MAX_COLUMNS: usize = 62;

/// Use of every app on this gateway together.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Usage {
    pub requests: u64,
    pub tokens: u64,
    /// Part of `tokens` that came from a provider's cache.
    pub cached: u64,
    /// Estimated cost, in millionths of a dollar. 0 if the gateway knows no price.
    pub micros: u64,
    /// Every day of the range, oldest first. In a long range every week.
    pub days: Vec<Day>,
    /// Busiest first, like the lists below.
    pub providers: Vec<Share>,
    pub models: Vec<Share>,
    /// Empty before eay-core 0.20.
    pub apps: Vec<Share>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Day {
    /// Such as `24 Nov`, or `Today`.
    pub label: String,
    /// The last day, if this is more than one.
    pub until: Option<String>,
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
        let today = today(utc_offset);
        let (from, to) = range.days(today);
        let since = |day: Option<i64>| {
            let days = day.map_or_else(String::new, |day| format!("days={}&", today - day + 1));
            self.get_json(&format!("/gateway/analytics?{days}tz_offset_min={utc_offset}"))
        };
        let mut v = since(from)?;
        if to < today {
            // The gateway only counts up to today, so take away what came after the range.
            subtract(&mut v, &since(Some(to + 1))?);
        }
        Ok(parse(&v, from, to, today))
    }
}

// shortcut: the gateway lists its 12 busiest models, so one that is only in the first answer keeps
// what it used after the range. That is less than the smallest of the 12. Ask for the last day
// directly once the gateway takes one.
fn subtract(v: &mut Value, later: &Value) {
    for (list, keys) in [("models", &["provider", "model"][..]), ("apps", &["app"])] {
        for row in v[list].as_array_mut().into_iter().flatten() {
            let same = |other: &&Value| keys.iter().all(|k| other[k] == row[k]);
            let Some(other) = later[list].as_array().into_iter().flatten().find(same) else { continue };
            let tokens = row["tokens"].as_u64().unwrap_or(0).saturating_sub(other["tokens"].as_u64().unwrap_or(0));
            let cost = (row["cost"].as_f64().unwrap_or(0.0) - other["cost"].as_f64().unwrap_or(0.0)).max(0.0);
            row["tokens"] = tokens.into();
            row["cost"] = cost.into();
        }
    }
}

/// Reads the days `from` to `to`, which like `today` count from 1970.
fn parse(v: &Value, from: Option<i64>, to: i64, today: i64) -> Usage {
    let count = |v: &Value| v.as_u64().unwrap_or(0);
    let micros = |v: &Value| (v["cost"].as_f64().unwrap_or(0.0) * 1e6).round() as u64;
    let list = |key: &str| v[key].as_array().map_or(&[][..], Vec::as_slice);
    let text = |v: &Value| v.as_str().unwrap_or("other").to_string();

    let used: BTreeMap<i64, &Value> = list("days").iter().filter_map(|d| Some((parse_date(d["date"].as_str()?)?, d))).collect();
    let from = from.or_else(|| used.keys().next().copied()).unwrap_or(to).min(to);
    // The gateway leaves out days without requests.
    let days: Vec<Day> = (from..=to)
        .map(|day| {
            let label = if day == today { "Today".into() } else { label(day) };
            used.get(&day).map_or(Day { label: label.clone(), ..Day::default() }, |d| Day {
                label,
                until: None,
                tokens: count(&d["input"]) + count(&d["output"]),
                requests: count(&d["requests"]),
                micros: micros(d),
            })
        })
        .collect();
    let days = group(days);
    let mut usage = Usage { days, ..Usage::default() };
    for d in used.range(from..=to).map(|(_, d)| *d) {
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

/// Joins days to weeks, or to several weeks, until they fit the chart. The last one always ends
/// with the range.
fn group(days: Vec<Day>) -> Vec<Day> {
    if days.len() <= MAX_COLUMNS {
        return days;
    }
    let size = 7 * days.len().div_ceil(7 * MAX_COLUMNS);
    let mut weeks: Vec<Day> = days
        .rchunks(size)
        .map(|week| Day {
            label: week[0].label.clone(),
            until: week.last().filter(|_| week.len() > 1).map(|d| d.label.clone()),
            tokens: week.iter().map(|d| d.tokens).sum(),
            requests: week.iter().map(|d| d.requests).sum(),
            micros: week.iter().map(|d| d.micros).sum(),
        })
        .collect();
    weeks.reverse();
    weeks
}

/// Days since 1970, for someone `utc_offset` minutes ahead of UTC.
pub fn today(utc_offset: i32) -> i64 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    (now + i64::from(utc_offset) * 60).div_euclid(86_400)
}

/// `24 Nov` for a number of days since 1970.
pub fn label(day: i64) -> String {
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let (_, month, day) = date(day);
    format!("{day} {}", MONTHS[month as usize - 1])
}

/// Year, month and day for a number of days since 1970.
pub fn date(days: i64) -> (i32, u32, u32) {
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
    (year as i32, month as u32, day as u32)
}

/// The way back from [`date`].
pub fn day_number(year: i32, month: u32, day: u32) -> i64 {
    let year = i64::from(year) - i64::from(month <= 2);
    let yoe = year.rem_euclid(400);
    let mp = i64::from((month + 9) % 12);
    let doy = (153 * mp + 2) / 5 + i64::from(day) - 1;
    year.div_euclid(400) * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

/// Reads `2026-11-24`.
fn parse_date(text: &str) -> Option<i64> {
    let mut parts = text.splitn(3, '-');
    let year = parts.next()?.parse().ok()?;
    let month = parts.next()?.parse().ok().filter(|m| (1..=12).contains(m))?;
    Some(day_number(year, month, parts.next()?.parse().ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn dates_are_right_around_leap_days_and_new_year() {
        let cases = [(0, "1970-01-01"), (19_782, "2024-02-29"), (19_783, "2024-03-01"), (20_453, "2025-12-31"), (20_454, "2026-01-01")];
        for (days, expected) in cases {
            let (year, month, day) = date(days);
            assert_eq!(format!("{year}-{month:02}-{day:02}"), expected);
            assert_eq!(parse_date(expected), Some(days));
        }
        assert_eq!(label(19_782), "29 Feb");
        assert_eq!((parse_date("2026-13-01"), parse_date("soon")), (None, None));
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
        let u = parse(&v, Some(20_448), 20_454, 20_454);
        assert_eq!((u.requests, u.tokens, u.cached, u.micros), (5, 110, 40, 501_994));
        assert_eq!(u.days.iter().map(|d| d.tokens).collect::<Vec<_>>(), [0, 0, 0, 0, 100, 0, 10]);
        assert_eq!((u.days[4].requests, u.days[4].micros), (2, 500_000));
        assert_eq!((u.days[0].label.as_str(), u.days[6].label.as_str()), ("26 Dec", "Today"));
        let names = |all: &[Share]| all.iter().map(|s| (s.name.clone(), s.tokens)).collect::<Vec<_>>();
        assert_eq!(names(&u.providers), [("nvidia".into(), 80), ("claude".into(), 30)]);
        assert_eq!(names(&u.models)[0], ("nemotron-3".into(), 50));
        assert_eq!(names(&u.apps), [("eay-code".into(), 7), ("other".into(), 2)]);
        // Without `apps`, and without anything at all.
        assert_eq!(parse(&json!({}), None, 0, 0).days.len(), 1);
    }

    #[test]
    fn a_long_range_shows_weeks_that_end_today() {
        let v = json!({ "days": [
            { "date": "2025-10-01", "requests": 1, "input": 7, "output": 0 },
            { "date": "2025-12-31", "requests": 1, "input": 2, "output": 0 },
            { "date": "2026-01-01", "requests": 1, "input": 3, "output": 0 },
        ] });
        let u = parse(&v, None, 20_454, 20_454);
        assert_eq!((u.tokens, u.days.len()), (12, 14), "93 days since the first request");
        let last = u.days.last().unwrap();
        assert_eq!((last.label.as_str(), last.until.as_deref(), last.tokens), ("26 Dec", Some("Today"), 5));
        assert_eq!(group(vec![Day::default(); 2_000]).len(), 58);
    }

    #[test]
    fn a_range_in_the_past_leaves_out_what_came_later() {
        let day = |date: &str, n: u64| json!({ "date": date, "requests": 1, "input": n, "output": 0, "cost": 0.0 });
        let model = |name: &str, tokens: u64| json!({ "provider": "claude", "model": name, "tokens": tokens, "cost": 1.0 });
        let mut v = json!({ "days": [day("2025-12-30", 10), day("2026-01-01", 5)], "models": [model("a", 13), model("b", 2)] });
        subtract(&mut v, &json!({ "models": [model("a", 3), model("b", 2)] }));
        let u = parse(&v, Some(20_451), 20_453, 20_454);
        assert_eq!((u.tokens, u.requests, u.days.len()), (10, 1, 3));
        assert_eq!(u.models.iter().map(|m| (m.name.as_str(), m.tokens)).collect::<Vec<_>>(), [("a", 10)]);
    }
}
