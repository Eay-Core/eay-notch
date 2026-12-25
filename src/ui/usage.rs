//! Usage tab: tokens and estimated cost per day, provider, model and app, and what is left of the
//! subscriptions.

use crate::app::{Calendar as Months, Msg, Notch, Side, UsageMsg};
use crate::core::brand::Brand;
use crate::core::limits::{Account, Limits, Window};
use crate::core::usage::{Range, Share, Usage, date, day_number, label};
use crate::ui::chart;
use crate::ui::controls::{card, pill, segments};
use eayui_components::{Calendar, CalendarDate, CalendarStyle, ui};
use eayui_core::{AccessRole, Accessible, EayTheme, GpuShape, ImageFit, ImageId, NodeId, Rgba, Spring, UiArena, div, text_medium, text_no_wrap};
use std::f32::consts::TAU;
use std::time::{SystemTime, UNIX_EPOCH};

const TOKENS: u64 = 0xEA7_2F00;
const LOGO_IMAGES: u64 = 0xEA7_2000;
/// Percent left from which a limit is shown in red.
const LOW: u8 = 15;
const MAX_MODELS: usize = 6;
const MAX_APPS: usize = 6;

pub fn view(app: &Notch, arena: &mut UiArena, t: &EayTheme) -> NodeId {
    let c = &t.colors;
    let range = app.usage.range;
    // The dates do not matter for the choice, so every range of the user's own is the same one.
    const OWN: Range = Range::Between(0, 0);
    let own = app.usage.calendar.is_some() || matches!(range, Range::Between(..));
    let all: Vec<Range> = Range::FIXED.into_iter().chain([OWN]).collect();
    let choose = |r| Msg::Usage(if r == OWN { UsageMsg::Pick } else { UsageMsg::Range(r) });
    let ranges = segments(arena, t, 9, &all, if own { OWN } else { range }, |r| r.label().into(), choose);
    let empty = Usage::default();
    let data = app.usage.data.get(&range);
    let usage = data.unwrap_or(&empty);
    let loading = app.usage.loading.contains(&range);
    // Numbers of another range would be wrong, so there are none until the gateway answers.
    let waiting = loading && data.is_none();
    // Counts up from there when they arrive.
    let tokens = arena.animate_spring_with(TOKENS, usage.tokens as f32, Spring::SMOOTH).max(0.0) as u64;
    // Not the rounding of a spring that has arrived.
    let tokens = if tokens.abs_diff(usage.tokens) * 200 < usage.tokens { usage.tokens } else { tokens };

    let detail = if !app.connected {
        "Start eay-gateway to see what your apps use.".into()
    } else if waiting {
        "Adding up the numbers".into()
    } else if data.is_none() {
        "The gateway did not answer. Choose the range again to retry.".into()
    } else if usage.requests == 0 {
        "No requests yet.".into()
    } else {
        match range {
            Range::Between(from, to) => format!("{} to {}: {}", label(from), label(to), summary(usage)),
            _ => summary(usage),
        }
    };
    let headline = if waiting {
        let bone = bone(app, arena, t, 170.0, 24.0, 0.0);
        div().col().h(36.0).justify_center().child(bone).build(arena)
    } else {
        ui!(arena, t => Text(format!("{} tokens", short(tokens)), size: 26.0, weight: SemiBold, color: c.text, no_wrap))
    };
    let mut detail = vec![ui!(arena, t => Text(detail, size: t.type_scale.caption, color: c.text_secondary))];
    if loading && app.connected {
        detail.push(busy(app, arena, c.accent));
    }
    let mut parts = vec![ui!(arena, t =>
        Column(w_full, shrink_0, gap: 4.0, children: [
            Row(w_full, items_center, justify_between, gap: 12.0, children: [
                headline,
                ranges,
            ]),
            Row(items_center, gap: 7.0, children: [for one in detail { one }]),
        ])
    )];
    if let Some(calendar) = app.usage.calendar {
        parts.push(months(app, arena, t, calendar));
    }
    if waiting && range != Range::Today {
        parts.push(chart::waiting(app, arena, t));
    } else if usage.days.len() > 1 && usage.tokens > 0 {
        parts.push(chart::days(app, arena, t, usage));
    }
    let head = ui!(arena, t => Column(w_full, shrink_0, gap: 14.0, children: [for p in parts { p }]));
    let mut cards = vec![card(app, arena, t, head)];

    if let Some(l) = &app.usage.limits {
        let rows = limits(arena, t, l);
        if !rows.is_empty() {
            cards.push(section(app, arena, t, "Limits", rows));
        }
    }
    if waiting {
        let rows = (1..=3_u8).map(|i| waiting_row(app, arena, t, f32::from(i))).collect();
        cards.push(section(app, arena, t, "Providers", rows));
    }
    if !usage.providers.is_empty() {
        let mut rows = vec![split(arena, t, usage)];
        for p in &usage.providers {
            let percent = (p.tokens as f64 / usage.tokens.max(1) as f64 * 100.0).round();
            let detail = if percent < 1.0 { "under 1%".into() } else { format!("{percent}%") };
            rows.push(row(arena, t, p, &p.brand.name, Some(&detail), 26.0));
        }
        cards.push(section(app, arena, t, "Providers", rows));
    }
    if !usage.models.is_empty() {
        let rows = usage.models.iter().take(MAX_MODELS).map(|m| row(arena, t, m, &m.name, None, 18.0)).collect();
        cards.push(section(app, arena, t, "Top models", rows));
    }
    if !usage.apps.is_empty() {
        let rows = usage.apps.iter().take(MAX_APPS).map(|a| row(arena, t, a, &a.brand.name, None, 18.0)).collect();
        cards.push(section(app, arena, t, "Apps", rows));
    }
    ui!(arena, t => Column(w_full, gap: 12.0, children: [for one in cards { one }]))
}

/// Stands in for something that is not there yet, and breathes. `delay` lets it run down the panel.
fn bone(app: &Notch, arena: &mut UiArena, t: &EayTheme, w: f32, h: f32, delay: f32) -> NodeId {
    let time = if arena.reduced_motion { 0.0 } else { app.closed.time as f32 % 3_600.0 };
    let light = 0.5 + 0.5 * (time * 4.0 - delay).sin();
    div().w(w).h(h).shrink_0().rounded((h / 2.0).min(8.0)).bg(t.colors.text.with_alpha(0.07 + 0.09 * light)).build(arena)
}

fn waiting_row(app: &Notch, arena: &mut UiArena, t: &EayTheme, delay: f32) -> NodeId {
    let logo = bone(app, arena, t, 26.0, 26.0, delay);
    let name = bone(app, arena, t, 150.0 - delay * 22.0, 12.0, delay + 0.4);
    let tokens = bone(app, arena, t, 96.0, 12.0, delay + 0.8);
    ui!(arena, t =>
        Row(w_full, h: 26.0, shrink_0, items_center, justify_between, children: [
            Row(items_center, gap: 12.0, children: [logo, name]),
            tokens,
        ])
    )
}

/// A small turning arc: the numbers beside it are being asked for again.
fn busy(app: &Notch, arena: &mut UiArena, color: Rgba) -> NodeId {
    let start_rad = (app.closed.time * 1.1).fract() as f32 * TAU;
    let shape = GpuShape::Arc { inner_ratio: 0.72, start_rad, sweep_rad: TAU * 0.3, gap_px: 0.0, rounded_caps: true };
    let label = Accessible::new(AccessRole::Image, "Loading");
    div().w(12.0).h(12.0).shrink_0().bg(color).gpu_shape(shape).accessible(label).build(arena)
}

/// A calendar for the first day of a range, and one for the last.
fn months(app: &Notch, arena: &mut UiArena, t: &EayTheme, open: Months) -> NodeId {
    let on = |day: i64| {
        let (year, month, day) = date(day);
        CalendarDate::new(year, month, day)
    };
    let clear = t.colors.text.with_alpha(0.0);
    let both = [(Side::First, "From"), (Side::Last, "To")].map(|(side, name)| {
        let (year, month) = open.months[side as usize];
        let first = day_number(year, month, 1);
        let calendar = Calendar::new(year, month)
            .cell_size(30.0)
            .style(CalendarStyle { bg: Some(clear), border: Some(clear), ..CalendarStyle::default() })
            .selected_date_range(Some((on(open.days[0]), on(open.days[1]))))
            .max_date(Some(on(app.today)))
            .today_date(Some(on(app.today)))
            .on_navigate(Msg::Usage(UsageMsg::Turn(side, -1)), Msg::Usage(UsageMsg::Turn(side, 1)))
            .on_select_day(move |i| Msg::Usage(UsageMsg::Day(side, first + i as i64)))
            .build(arena, t);
        let day = open.days[side as usize];
        let chosen = format!("{name} {} {}", label(day), date(day).0);
        ui!(arena, t =>
            Column(items_center, gap: 2.0, children: [
                Text(chosen, size: t.type_scale.small, weight: SemiBold, color: t.colors.text, no_wrap),
                calendar,
            ])
        )
    });
    let show = pill("Show", true, Msg::Usage(UsageMsg::Show)).build(arena, t);
    ui!(arena, t =>
        Column(w_full, shrink_0, items_center, gap: 6.0, children: [
            Row(gap: 20.0, children: [for month in both { month }]),
            show,
        ])
    )
}

fn summary(usage: &Usage) -> String {
    let requests = if usage.requests == 1 { "1 request".into() } else { format!("{} requests", short(usage.requests)) };
    let cost = cost(usage.micros).map_or_else(String::new, |cost| format!(", about {cost}"));
    let cached = match usage.cached * 100 / usage.tokens.max(1) {
        0 => String::new(),
        percent => format!(", {percent}% from cache"),
    };
    format!("{requests}{cost}{cached}")
}

fn section(app: &Notch, arena: &mut UiArena, t: &EayTheme, title: &str, rows: Vec<NodeId>) -> NodeId {
    let body = ui!(arena, t =>
        Column(w_full, shrink_0, gap: 10.0, children: [
            Text(title, size: t.type_scale.caption, color: t.colors.text_muted),
            for r in rows { r }
        ])
    );
    card(app, arena, t, body)
}

fn limits(arena: &mut UiArena, t: &EayTheme, limits: &Limits) -> Vec<NodeId> {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let mut rows: Vec<NodeId> = limits.accounts.iter().map(|a| account(arena, t, a, now)).collect();
    for (label, brands) in [("Nothing used", &limits.full), ("Could not check", &limits.unknown)] {
        if !brands.is_empty() {
            let logos: Vec<NodeId> = brands.iter().map(|b| logo(arena, t, b, 18.0)).collect();
            let names: Vec<&str> = brands.iter().map(|b| b.name.as_str()).collect();
            let names = Accessible::new(AccessRole::Image, format!("{label}: {}", names.join(", ")));
            let logos = div().row().grow(1.0).min_w(0.0).wrap().gap(6.0).accessible(names).children(logos).build(arena);
            rows.push(ui!(arena, t =>
                Row(w_full, shrink_0, items_center, gap: 12.0, children: [
                    Container(w: 100.0, shrink_0, child: Text(label, size: t.type_scale.caption, color: t.colors.text_muted, no_wrap)),
                    logos,
                ])
            ));
        }
    }
    rows
}

fn account(arena: &mut UiArena, t: &EayTheme, account: &Account, now: u64) -> NodeId {
    let c = &t.colors;
    let mark = logo(arena, t, &account.brand, 26.0);
    let windows: Vec<NodeId> = account.windows.iter().map(|w| window(arena, t, w, color(t, &account.brand), now)).collect();
    ui!(arena, t =>
        Row(w_full, shrink_0, items_center, gap: 10.0, children: [
            mark,
            Column(grow: 1.0, min_w: 0.0, gap: 1.0, children: [
                Text(account.brand.name.as_str(), size: t.type_scale.small, color: c.text, max_lines: 1),
                Text(account.plan.as_str(), size: t.type_scale.caption, color: c.text_muted, max_lines: 1),
            ]),
            Column(w: 420.0, shrink_0, gap: 5.0, children: [for w in windows { w }]),
        ])
    )
}

fn window(arena: &mut UiArena, t: &EayTheme, window: &Window, brand: Rgba, now: u64) -> NodeId {
    let c = &t.colors;
    let (fill, text) = if window.left <= LOW { (c.danger, c.danger) } else { (brand, c.text) };
    let share = f32::from(window.left.min(100)) / 100.0;
    let full = div().grow(share).basis_0().h(6.0).rounded(3.0).bg(fill).build(arena);
    let rest = div().grow(1.0 - share).basis_0().build(arena);
    let resets = window.resets_at.and_then(|at| at.checked_sub(now)).map_or_else(String::new, |s| format!("resets in {}", span(s)));
    let left = format!("{}% left", window.left);
    let bar = div()
        .row()
        .grow(1.0)
        .basis_0()
        .h(6.0)
        .rounded(3.0)
        .bg(c.surface)
        .accessible(Accessible::new(AccessRole::Image, format!("{}: {left}", window.name)))
        .children([full, rest])
        .build(arena);
    let left = number(arena, t, &left, text, 58.0);
    let resets = number(arena, t, &resets, c.text_muted, 112.0);
    ui!(arena, t =>
        Row(w_full, shrink_0, items_center, gap: 8.0, children: [
            Container(w: 132.0, shrink_0, child: Text(window.name.as_str(), size: t.type_scale.caption, color: c.text_secondary, max_lines: 1)),
            bar,
            left,
            resets,
        ])
    )
}

/// The two largest units of a time in seconds, such as `3h 25m`.
fn span(seconds: u64) -> String {
    let minutes = seconds.div_ceil(60);
    let (days, hours) = (minutes / 1_440, minutes / 60 % 24);
    match (days, hours, minutes % 60) {
        (0, 0, m) => format!("{m}m"),
        (0, h, m) => format!("{h}h {m}m"),
        (d, h, _) => format!("{d}d {h}h"),
    }
}

fn color(t: &EayTheme, brand: &Brand) -> Rgba {
    brand.logo.as_ref().and_then(|l| l.color()).unwrap_or(t.colors.text_secondary)
}

/// All providers in one bar, each in the colour of its logo.
fn split(arena: &mut UiArena, t: &EayTheme, usage: &Usage) -> NodeId {
    let most = usage.providers.iter().map(|p| p.tokens).max().unwrap_or(1).max(1) as f32;
    let parts: Vec<NodeId> = usage
        .providers
        .iter()
        // Never so small that a provider is missing.
        .map(|p| div().grow((p.tokens as f32 / most).max(0.01)).basis_0().h(8.0).bg(color(t, &p.brand)).build(arena))
        .collect();
    div().row().w_full().shrink_0().gap(2.0).h(8.0).rounded(4.0).clip().children(parts).build(arena)
}

fn row(arena: &mut UiArena, t: &EayTheme, share: &Share, name: &str, detail: Option<&str>, size: f32) -> NodeId {
    let c = &t.colors;
    let logo = logo(arena, t, &share.brand, size);
    let tokens = number(arena, t, &short(share.tokens), c.text, 60.0);
    let cost = number(arena, t, &cost(share.micros).unwrap_or_default(), c.text_secondary, 72.0);
    let mut label = vec![ui!(arena, t => Text(name, size: t.type_scale.small, color: c.text, max_lines: 1))];
    if let Some(detail) = detail {
        label.push(ui!(arena, t => Text(detail, size: t.type_scale.caption, color: c.text_muted, no_wrap)));
    }
    let label = div().row().grow(1.0).min_w(0.0).items_center().gap(8.0).children(label).build(arena);
    div().row().w_full().shrink_0().items_center().gap(10.0).children([logo, label, tokens, cost]).build(arena)
}

/// Right-aligned in a column of its own.
fn number(arena: &mut UiArena, t: &EayTheme, text: &str, color: Rgba, width: f32) -> NodeId {
    let text = text_medium(arena, text, color, t.type_scale.caption);
    let text = text_no_wrap(arena, text);
    div().row().w(width).shrink_0().justify_end().child(text).build(arena)
}

/// The real logo, or the first letter of a provider without one.
pub fn logo(arena: &mut UiArena, t: &EayTheme, brand: &Brand, size: f32) -> NodeId {
    let tile = div().row().items_center().justify_center().w(size).h(size).shrink_0().rounded(size * 0.24);
    if let Some(logo) = &brand.logo {
        let id = ImageId(LOGO_IMAGES + logo.id);
        arena.images.ensure_with(id, || (logo.width, logo.height, logo.pixels.clone()));
        return tile.bg_image(id, ImageFit::Cover).build(arena);
    }
    let letter: String = brand.name.chars().take(1).collect();
    let letter = text_medium(arena, letter.as_str(), t.colors.text_secondary, size * 0.5);
    tile.bg(t.colors.elevated).child(letter).build(arena)
}

pub fn cost(micros: u64) -> Option<String> {
    match micros {
        0 => None,
        1..10_000 => Some("< $0.01".into()),
        _ => Some(format!("${:.2}", micros as f64 / 1e6)),
    }
}

/// `1234567` as `1.2M`.
pub fn short(n: u64) -> String {
    match n {
        0..1_000 => n.to_string(),
        1_000..999_950 => format!("{:.1}K", n as f64 / 1e3),
        999_950..999_950_000 => format!("{:.1}M", n as f64 / 1e6),
        _ => format!("{:.1}B", n as f64 / 1e9),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_show_their_two_largest_units() {
        let cases = [(0, "0m"), (59, "1m"), (3_600, "1h 0m"), (12_300, "3h 25m"), (86_400, "1d 0h"), (554_000, "6d 9h")];
        for (seconds, text) in cases {
            assert_eq!(span(seconds), text);
        }
    }

    #[test]
    fn large_numbers_are_shortened() {
        let cases = [(0, "0"), (999, "999"), (1_000, "1.0K"), (999_949, "999.9K"), (999_950, "1.0M"), (147_049_788, "147.0M"), (999_950_000, "1.0B")];
        for (n, text) in cases {
            assert_eq!(short(n), text);
        }
        assert_eq!((cost(0), cost(1_994).as_deref(), cost(35_145_200).as_deref()), (None, Some("< $0.01"), Some("$35.15")));
    }
}
