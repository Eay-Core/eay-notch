//! Columns for the tokens of each day. Pointing at a day shows its numbers.

use super::usage::{cost, short};
use crate::app::Notch;
use crate::core::usage::Usage;
use eayui_components::{Easing, ui};
use eayui_core::{AccessRole, Accessible, EayTheme, NodeId, UiArena, div, text, text_medium, text_no_wrap};
use std::hash::{BuildHasher, BuildHasherDefault, DefaultHasher};

const PLOT: u64 = 0xEA7_3000;
const GROW: u64 = 0xEA7_3100;
const HEIGHT: f32 = 104.0;
/// Room above the highest column for its label.
const HEADROOM: f32 = 18.0;
const AXIS: f32 = 44.0;
const TIP: f32 = 148.0;

pub fn days(app: &Notch, arena: &mut UiArena, t: &EayTheme, usage: &Usage) -> NodeId {
    let c = &t.colors;
    let count = usage.days.len();
    let most = usage.days.iter().map(|d| d.tokens).max().unwrap_or(0);
    let peak = usage.days.iter().position(|d| d.tokens == most);
    // With room for the label of the highest column under the top line.
    let top = round_up(most + most / 6);
    // The columns grow when another range is chosen, and when the first numbers arrive.
    let key = BuildHasherDefault::<DefaultHasher>::default().hash_one(app.usage.range);
    let prev = arena.transition_keys.insert(GROW, key);
    if prev.is_some_and(|prev| prev != key) {
        arena.tweens.remove(&GROW);
    }
    let grown = arena.animate_tween_from(GROW, if prev.is_none() { 1.0 } else { 0.0 }, 1.0, 0.45, Easing::EaseOut);
    let pointed = arena.pointer_in(PLOT).map(|(x, _, plot)| {
        let slot = plot.width / count as f32;
        let day = ((x / slot) as usize).min(count - 1);
        (day, (slot * (day as f32 + 0.5) - TIP / 2.0).clamp(0.0, plot.width - TIP))
    });

    let mut layers = Vec::with_capacity(count + 4);
    for (share, color) in [(0.0, c.border_strong), (0.5, c.border), (1.0, c.border)] {
        let y = HEADROOM + (HEIGHT - 1.0) * (1.0 - share);
        layers.push(div().absolute().inset(Some(y), Some(0.0), None, Some(0.0)).h(1.0).bg(color).build(arena));
    }
    let mut columns = Vec::with_capacity(count);
    for (i, day) in usage.days.iter().enumerate() {
        let share = day.tokens as f32 / top as f32;
        let mut parts = Vec::new();
        if pointed.is_none() && peak == Some(i) {
            let label = text_medium(arena, short(day.tokens), c.text, t.type_scale.caption);
            parts.push(text_no_wrap(arena, label));
        }
        if day.tokens > 0 {
            // Today stands out, or the day under the pointer.
            let lit = pointed.map_or(count - 1, |(day, _)| day) == i;
            let column = div()
                .w_full()
                .max_w(22.0)
                // Tall enough to tell a quiet day from an empty one.
                .h((share * HEIGHT * grown).max(3.0))
                .shrink_0()
                .rounded_t(4.0)
                .bg(if lit { c.accent } else { c.accent.with_alpha(0.45) });
            parts.push(column.build(arena));
        }
        let name = format!("{}: {} tokens", day.label, short(day.tokens));
        let column = div().col().grow(1.0).basis_0().min_w(0.0).h_full().items_center().justify_end().gap(3.0);
        columns.push(column.accessible(Accessible::new(AccessRole::Image, name)).children(parts).build(arena));
    }
    let gap = if count > 7 { 3.0 } else { 0.0 };
    layers.push(div().row().w_full().h_full().gap(gap).children(columns).build(arena));

    if let Some((i, x)) = pointed {
        let day = &usage.days[i];
        let requests = if day.requests == 1 { "1 request".into() } else { format!("{} requests", short(day.requests)) };
        let detail = cost(day.micros).map_or(requests.clone(), |cost| format!("{requests}, {cost}"));
        let when = day.until.as_ref().map_or(day.label.clone(), |until| format!("{} to {until}", day.label));
        let tip = ui!(arena, t =>
            Column(w_full, gap: 1.0, children: [
                Text(format!("{} tokens", short(day.tokens)), size: t.type_scale.small, weight: SemiBold, color: c.text, no_wrap),
                Text(when, size: t.type_scale.caption, color: c.text_secondary, no_wrap),
                Text(detail, size: t.type_scale.caption, color: c.text_secondary, no_wrap),
            ])
        );
        let tip = div()
            .absolute()
            .inset(Some(0.0), None, None, Some(x))
            .w(TIP)
            .px(10.0)
            .py(7.0)
            .rounded(10.0)
            // Over the columns, so nothing may shine through.
            .bg(app.prefs.theme_preset.palette().top.with_alpha(1.0))
            .border(1.0, c.border_strong)
            .z_index(10)
            .child(tip);
        layers.push(tip.build(arena));
    }
    let plot = div().grow(1.0).min_w(0.0).h(HEIGHT + HEADROOM).track_bounds(PLOT).children(layers).build(arena);

    let ticks: Vec<NodeId> = [top, top / 2, 0]
        .map(|n| {
            let tick = text(arena, short(n).replace(".0", ""), c.text_muted, t.type_scale.caption);
            text_no_wrap(arena, tick)
        })
        .into();
    let axis = div().col().w(AXIS).h(HEIGHT + 14.0).shrink_0().items_end().justify_between().children(ticks).build(arena);

    // Counted back from the end, so that the last one always has its label.
    let every = count.div_ceil(7);
    let labels: Vec<NodeId> = (0..count)
        .rev()
        .step_by(every)
        .map(|i| {
            let label = text(arena, usage.days[i].label.as_str(), if i == count - 1 { c.text } else { c.text_muted }, t.type_scale.caption);
            let label = text_no_wrap(arena, label);
            // Centred under its column, and wider than it. At the end of a long row it has no room for that.
            let x = if i == count - 1 && count > 7 { -52.0 } else { -30.0 };
            let center = (i as f32 + 0.5) / count as f32;
            let label = div().row().absolute().inset(None, None, None, Some(x)).w(60.0).justify_center().child(label).build(arena);
            let before = div().grow(center).basis_0().build(arena);
            let spot = div().w(0.0).h(16.0).child(label).build(arena);
            let after = div().grow(1.0 - center).basis_0().build(arena);
            div().row().absolute().inset_all(0.0).children([before, spot, after]).build(arena)
        })
        .collect();
    let labels = div().grow(1.0).min_w(0.0).h(16.0).children(labels).build(arena);

    ui!(arena, t =>
        Column(w_full, shrink_0, gap: 6.0, children: [
            Row(w_full, shrink_0, items_end, gap: 10.0, children: [axis, plot]),
            Row(w_full, shrink_0, gap: 10.0, children: [
                Container(w: AXIS, shrink_0),
                labels,
            ]),
        ])
    )
}

/// Columns that go up and down while the gateway adds up the days. As high as the real chart, so
/// that nothing jumps when it comes.
pub fn waiting(app: &Notch, arena: &mut UiArena, t: &EayTheme) -> NodeId {
    const COLUMNS: u16 = 30;
    arena.transition_keys.insert(GROW, 0);
    let time = if arena.reduced_motion { 0.0 } else { app.closed.time as f32 % 3_600.0 };
    let columns: Vec<NodeId> = (0..COLUMNS)
        .map(|i| {
            let wave = 0.5 + 0.5 * (time * 4.0 - f32::from(i) * 0.42).sin();
            let column = div().w_full().max_w(22.0).h(HEIGHT * (0.12 + 0.5 * wave)).rounded_t(4.0);
            let column = column.bg(t.colors.accent.with_alpha(0.10 + 0.25 * wave)).build(arena);
            div().col().grow(1.0).basis_0().h_full().items_center().justify_end().child(column).build(arena)
        })
        .collect();
    let floor = div().absolute().inset(None, Some(0.0), Some(0.0), Some(0.0)).h(1.0).bg(t.colors.border_strong).build(arena);
    let columns = div().row().w_full().h_full().gap(3.0).children(columns).build(arena);
    let plot = div().grow(1.0).min_w(0.0).h(HEIGHT + HEADROOM).children([columns, floor]).build(arena);
    let axis = div().w(AXIS).shrink_0().build(arena);
    let row = div().row().w_full().gap(10.0).children([axis, plot]).build(arena);
    // The labels below the real one.
    div().col().w_full().shrink_0().pb(22.0).child(row).build(arena)
}

/// The next of 1, 2, 3, 4, 5, 6, 8 or 10 times a power of ten, so that half of it is a round number too.
fn round_up(n: u64) -> u64 {
    let power = 10_u64.pow(n.max(2).ilog10());
    [1, 2, 3, 4, 5, 6, 8, 10].map(|m| m * power).into_iter().find(|top| *top >= n.max(2)).unwrap_or(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_scale_ends_at_a_round_number() {
        for (n, top) in [(0, 2), (7, 8), (22_178, 30_000), (50_000, 50_000), (5_200_000, 6_000_000), (99_000_000, 100_000_000)] {
            assert_eq!(round_up(n), top);
        }
    }
}
