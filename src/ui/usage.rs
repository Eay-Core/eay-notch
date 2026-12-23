//! Usage tab: tokens and estimated cost per day, provider, model and app.

use crate::app::{Msg, Notch, UsageMsg};
use crate::core::brand::Brand;
use crate::core::usage::{Range, Share, Usage};
use crate::ui::controls::{card, segments};
use eayui_components::ui;
use eayui_core::{AccessRole, Accessible, EayTheme, ImageFit, ImageId, NodeId, Rgba, UiArena, div, text_medium, text_no_wrap};

const LOGO_IMAGES: u64 = 0xEA7_2000;
const MAX_MODELS: usize = 6;
const MAX_APPS: usize = 6;

pub fn view(app: &Notch, arena: &mut UiArena, t: &EayTheme) -> NodeId {
    let c = &t.colors;
    let range = app.usage.range;
    let ranges = segments(arena, t, 9, &Range::ALL, range, |r| r.label().into(), |r| Msg::Usage(UsageMsg::Range(r)));
    let empty = Usage::default();
    let usage = app.usage.data.as_ref().unwrap_or(&empty);

    let detail = if !app.connected {
        "Start eay-gateway to see what your apps use.".into()
    } else if usage.requests == 0 {
        "No requests yet.".into()
    } else {
        summary(usage)
    };
    let mut parts = vec![ui!(arena, t =>
        Row(w_full, shrink_0, items_center, justify_between, gap: 12.0, children: [
            Column(grow: 1.0, min_w: 0.0, gap: 2.0, children: [
                Text(format!("{} tokens", short(usage.tokens)), size: 26.0, weight: SemiBold, color: c.text, no_wrap),
                Text(detail, size: t.type_scale.caption, color: c.text_secondary),
            ]),
            ranges,
        ])
    )];
    if usage.days.len() > 1 && usage.tokens > 0 {
        parts.push(days(arena, t, usage));
    }
    let head = ui!(arena, t => Column(w_full, shrink_0, gap: 14.0, children: [for p in parts { p }]));
    let mut cards = vec![card(app, arena, t, head)];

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

/// One bar per day. The last one is today.
fn days(arena: &mut UiArena, t: &EayTheme, usage: &Usage) -> NodeId {
    const HEIGHT: f32 = 64.0;
    let c = &t.colors;
    let busiest = usage.days.iter().max_by_key(|d| d.tokens);
    let most = busiest.map_or(1, |d| d.tokens).max(1);
    let last = usage.days.len() - 1;
    let mut bars = Vec::with_capacity(usage.days.len());
    for (i, day) in usage.days.iter().enumerate() {
        let (height, color) = match day.tokens {
            0 => (2.0, c.border_strong),
            // Tall enough to tell a quiet day from an empty one.
            n => ((n as f32 / most as f32 * HEIGHT).max(5.0), if i == last { c.accent } else { c.accent.with_alpha(0.5) }),
        };
        let bar = div()
            .grow(1.0)
            .basis_0()
            .h(height)
            .rounded(3.0)
            .bg(color)
            .accessible(Accessible::new(AccessRole::Image, format!("{}: {} tokens", day.label, short(day.tokens))));
        bars.push(bar.build(arena));
    }
    let gap = if bars.len() > 7 { 3.0 } else { 8.0 };
    let bars = div().row().w_full().shrink_0().h(HEIGHT).items_end().gap(gap).children(bars).build(arena);
    let first = usage.days[0].label.as_str();
    let peak = busiest.map_or_else(String::new, |d| format!("Busiest: {}, {}", d.label, short(d.tokens)));
    ui!(arena, t =>
        Column(w_full, shrink_0, gap: 6.0, children: [
            bars,
            Row(w_full, shrink_0, justify_between, children: [
                Text(first, size: t.type_scale.caption, color: c.text_muted, no_wrap),
                Text(peak, size: t.type_scale.caption, color: c.text_secondary, no_wrap),
                Text("Today", size: t.type_scale.caption, color: c.text_muted, no_wrap),
            ])
        ])
    )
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
fn logo(arena: &mut UiArena, t: &EayTheme, brand: &Brand, size: f32) -> NodeId {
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

fn cost(micros: u64) -> Option<String> {
    match micros {
        0 => None,
        1..10_000 => Some("< $0.01".into()),
        _ => Some(format!("${:.2}", micros as f64 / 1e6)),
    }
}

/// `1234567` as `1.2M`.
fn short(n: u64) -> String {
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
    fn large_numbers_are_shortened() {
        let cases = [(0, "0"), (999, "999"), (1_000, "1.0K"), (999_949, "999.9K"), (999_950, "1.0M"), (147_049_788, "147.0M"), (999_950_000, "1.0B")];
        for (n, text) in cases {
            assert_eq!(short(n), text);
        }
        assert_eq!((cost(0), cost(1_994).as_deref(), cost(35_145_200).as_deref()), (None, Some("< $0.01"), Some("$35.15")));
    }
}
