//! Timer tab: a dial to turn, filled with what is left of the time, and how much you focused this
//! week.

use crate::app::{Msg, Notch, TimerMsg};
use crate::core::focus::{length, weekday};
use crate::core::timer::{Phase, ROUNDS};
use crate::platform::format_timer;
use crate::ui::controls::{card, icon, icon_button, pill, segments};
use eayui_components::{IconKind, ui};
use eayui_core::{AccessRole, Accessible, CursorStyle, EayTheme, GpuShape, NodeId, Rgba, Spring, UiArena, div, text_medium};
use std::f32::consts::TAU;

const DIAL: f32 = 196.0;
/// Inside the marks of the dial.
const GLASS: f32 = 148.0;
const LEVEL: u64 = 0xEA7_4000;
const HAND: u64 = 0xEA7_4001;
/// Pieces of a wave. Each is a whole number of pixels wide, or thin gaps show between them.
const PIECES: usize = 37;

/// Focus wears the accent, breaks are green.
pub fn color(app: &Notch) -> Rgba {
    if app.timer.phase == Phase::Focus { app.prefs.accent.color() } else { Rgba::rgba8(48, 209, 88, 255) }
}

pub fn view(app: &Notch, arena: &mut UiArena, t: &EayTheme) -> NodeId {
    let c = &t.colors;
    let timer = &app.timer;
    let running = timer.is_running();
    let phase = timer.phase;
    let color = color(app);
    let dial = dial(app, arena, t, color);

    let phases = segments(arena, t, 10, &Phase::ALL, phase, |p| p.label().into(), |p| Msg::Timer(TimerMsg::Phase(p)));
    let round = round(app, arena, t, color);
    let lengths = segments(arena, t, 11, &phase.minutes(), timer.total / 60, |min| format!("{min} min"), |min| Msg::Timer(TimerMsg::Preset(min)));
    let more = pill("+5 min", false, Msg::Timer(TimerMsg::AddMinutes(5))).build(arena, t);

    let glyph = icon(arena, t, if running { IconKind::Pause } else { IconKind::Play }, 16.0, c.canvas.with_alpha(1.0));
    let action = match (running, timer.left < timer.total) {
        (true, _) => "Pause",
        (false, true) => "Resume",
        (false, false) => "Start",
    };
    let start = ui!(arena, t =>
        Row(gap: 8.0, items_center, children: [
            glyph,
            Text(action, size: t.type_scale.small, weight: SemiBold, color: c.canvas.with_alpha(1.0), no_wrap),
        ])
    );
    let start = div()
        .row()
        .items_center()
        .justify_center()
        .grow(1.0)
        .h(38.0)
        .rounded(19.0)
        .bg(color)
        .press_scale(0.97)
        .on_click(Msg::Timer(TimerMsg::Toggle))
        .accessible(Accessible::new(AccessRole::Button, format!("{action} timer")))
        .child(start)
        .build(arena);
    let reset = icon_button(arena, t, IconKind::RotateCcw, "Reset timer", c.text_secondary, Msg::Timer(TimerMsg::Reset));
    let week = week(app, arena, t);

    let body = ui!(arena, t =>
        Row(w_full, items_center, gap: 28.0, children: [
            dial,
            Column(grow: 1.0, min_w: 0.0, gap: 12.0, children: [
                Row(w_full, items_center, justify_between, children: [phases, round]),
                Row(w_full, items_center, justify_between, children: [lengths, more]),
                Row(w_full, items_center, gap: 8.0, children: [start, reset]),
                week,
            ]),
        ])
    );
    card(app, arena, t, body)
}

/// Sixty marks for an hour around a glass that empties. Turn it to set the time.
fn dial(app: &Notch, arena: &mut UiArena, t: &EayTheme, color: Rgba) -> NodeId {
    let c = &t.colors;
    let timer = &app.timer;
    let running = timer.is_running();
    let minutes = arena.animate_spring_with(HAND, timer.left as f32 / 60.0, Spring::SNAPPY);
    let mut layers: Vec<NodeId> = (0..60_u16)
        .map(|i| {
            let on = f32::from(i) < minutes;
            // The last lit mark is the hand.
            let hand = on && f32::from(i + 1) >= minutes.min(60.0);
            let long = if hand { 15.0 } else if i % 5 == 0 { 11.0 } else { 7.0 };
            let paint = if on { color.with_alpha(if running || hand { 1.0 } else { 0.7 }) } else { c.text.with_alpha(0.16) };
            mark(arena, f32::from(i) / 60.0, long, if hand { 3.5 } else { 2.0 }, paint)
        })
        .collect();

    let level = arena.animate_spring_with(LEVEL, timer.left as f32 / timer.total.max(1) as f32, Spring::SMOOTH).clamp(0.0, 1.0);
    layers.push(glass(app, arena, t, color, level));

    let ends = timer.ends_at(&app.clock).map_or_else(String::new, |at| if running { format!("until {at}") } else { "paused".into() });
    let hint = if !running && timer.left == timer.total { "turn to set".into() } else { ends };
    let time = ui!(arena, t =>
        Column(items_center, gap: 0.0, children: [
            Text(format_timer(timer.left), size: 38.0, weight: SemiBold, color: c.text, no_wrap),
            Text(hint, size: t.type_scale.caption, color: c.text.with_alpha(0.85), no_wrap),
        ])
    );
    layers.push(div().absolute().inset_all(0.0).col().items_center().justify_center().child(time).build(arena));
    let node = div().w(DIAL).h(DIAL).shrink_0();
    let node = if running { node } else { node.cursor(CursorStyle::Pointer).on_drag(Msg::Timer(TimerMsg::Dial)) };
    let label = format!("Length of the timer, {} minutes", timer.total / 60);
    node.accessible(Accessible::new(AccessRole::Slider, label)).children(layers).build(arena)
}

/// A line that points outwards, at a share of the way around.
fn mark(arena: &mut UiArena, turn: f32, long: f32, thickness: f32, color: Rgba) -> NodeId {
    const BOX: f32 = 20.0;
    let (sin, cos) = (turn * TAU).sin_cos();
    let radius = DIAL / 2.0 - 10.0;
    let (x, y) = (DIAL / 2.0 + sin * radius, DIAL / 2.0 - cos * radius);
    let reach = long / 2.0 / BOX;
    let shape = GpuShape::Line {
        p0: [0.5 - sin * reach, 0.5 + cos * reach],
        p1: [0.5 + sin * reach, 0.5 - cos * reach],
        thickness,
        dash: 0.0,
    };
    div().absolute().inset(Some(y - BOX / 2.0), None, None, Some(x - BOX / 2.0)).w(BOX).h(BOX).bg(color).gpu_shape(shape).build(arena)
}

/// Round glass, full at the start. The waves roll while the timer runs.
fn glass(app: &Notch, arena: &mut UiArena, t: &EayTheme, color: Rgba, level: f32) -> NodeId {
    let time = if app.timer.is_running() { app.closed.time as f32 % 3_600.0 } else { 0.0 };
    let waves = [(0.30, 0.9, 0.0, 1.0), (0.42, -1.3, 2.1, 1.6)].map(|(alpha, speed, offset, waves)| {
        let top = |i: usize| {
            let x = i as f32 / PIECES as f32;
            let wave = (x * TAU * waves + time * speed + offset).sin() * 0.022;
            // Full and empty have no waves, so that they look like it.
            (1.0 - level + wave * (level * 8.0).min((1.0 - level) * 8.0 + 0.4).min(1.0)).clamp(0.0, 1.0)
        };
        let wide = GLASS / PIECES as f32;
        let pieces: Vec<NodeId> = (0..PIECES)
            .map(|i| {
                let shape = GpuShape::AreaTrap { y0: top(i), y1: top(i + 1), bottom_color: color.with_alpha(alpha * 0.55) };
                let left = i as f32 * wide;
                div().absolute().inset(Some(0.0), None, None, Some(left)).w(wide).h(GLASS).bg(color.with_alpha(alpha)).gpu_shape(shape).build(arena)
            })
            .collect();
        div().absolute().inset_all(0.0).children(pieces).build(arena)
    });
    let edge = (DIAL - GLASS) / 2.0;
    div()
        .absolute()
        .inset(Some(edge), None, None, Some(edge))
        .w(GLASS)
        .h(GLASS)
        .rounded(GLASS / 2.0)
        .clip()
        .bg(t.colors.surface)
        .border(1.0, t.colors.border_strong)
        .children(waves)
        .build(arena)
}

/// One dot for each focus session before the long break.
fn round(app: &Notch, arena: &mut UiArena, t: &EayTheme, color: Rgba) -> NodeId {
    let done = app.timer.round();
    let dots: Vec<NodeId> = (0..ROUNDS)
        .map(|i| {
            let now = i == done && app.timer.phase == Phase::Focus;
            let fill = if i < done { app.prefs.accent.color() } else { t.colors.surface };
            let rim = if now { color } else { t.colors.border_strong };
            div().w(10.0).h(10.0).rounded(5.0).bg(fill).border(if now { 2.0 } else { 1.0 }, rim).build(arena)
        })
        .collect();
    let label = format!("{done} of {ROUNDS} focus sessions before the long break");
    div().row().gap(6.0).accessible(Accessible::new(AccessRole::Image, label)).children(dots).build(arena)
}

/// Focus of today in words, and of the last seven days as bars.
fn week(app: &Notch, arena: &mut UiArena, t: &EayTheme) -> NodeId {
    const TALL: f32 = 26.0;
    let c = &t.colors;
    let (minutes, sessions) = app.focus.day(app.today);
    let streak = app.focus.streak(app.today);
    let today = if minutes == 0 { "Nothing yet today".into() } else { format!("{} today", length(minutes)) };
    let detail = match (sessions, streak) {
        (_, 2..) => format!("{streak} days in a row"),
        (0, _) => "Finish a session to start a row".into(),
        (1, _) => "1 session".into(),
        (n, _) => format!("{n} sessions"),
    };
    let days: Vec<(i64, u32)> = (app.today - 6..=app.today).map(|day| (day, app.focus.day(day).0)).collect();
    let most = days.iter().map(|(_, m)| *m).max().unwrap_or(0).max(60) as f32;
    let bars: Vec<NodeId> = days
        .iter()
        .map(|&(day, minutes)| {
            let now = day == app.today;
            let fill = if minutes == 0 { c.border_strong } else { app.prefs.accent.color().with_alpha(if now { 1.0 } else { 0.5 }) };
            let bar = div().w(14.0).h((minutes as f32 / most * TALL).max(3.0)).rounded(3.0).bg(fill).build(arena);
            let name = text_medium(arena, weekday(day), if now { c.text } else { c.text_secondary }, 10.0);
            div().col().h(TALL + 16.0).items_center().justify_end().gap(3.0).children([bar, name]).build(arena)
        })
        .collect();
    let label = format!("Focus of the last seven days: {}", days.iter().map(|(_, m)| length(*m)).collect::<Vec<_>>().join(", "));
    let bars = div().row().shrink_0().gap(5.0).accessible(Accessible::new(AccessRole::Image, label)).children(bars).build(arena);
    ui!(arena, t =>
        Row(w_full, items_center, justify_between, gap: 12.0, children: [
            Column(grow: 1.0, min_w: 0.0, gap: 1.0, children: [
                Text(today, size: t.type_scale.small, weight: SemiBold, color: c.text, max_lines: 1),
                Text(detail, size: t.type_scale.caption, color: c.text_secondary, max_lines: 1),
            ]),
            bars,
        ])
    )
}
