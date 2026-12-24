//! Timer tab: the countdown in its ring, and where you are in the round of focus and breaks.

use crate::app::{Msg, Notch, TimerMsg};
use crate::core::timer::{Phase, ROUNDS};
use crate::platform::format_timer;
use crate::ui::controls::{card, icon, icon_button, pill, ring, segments};
use eayui_components::{IconKind, ui};
use eayui_core::{AccessRole, Accessible, EayTheme, NodeId, Rgba, Spring, UiArena, div};

const DIAL: f32 = 172.0;
const PROGRESS: u64 = 0xEA7_4000;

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

    let left = timer.left as f32 / timer.total.max(1) as f32;
    let left = arena.animate_spring_with(PROGRESS, left, Spring::SMOOTH).clamp(0.0, 1.0);
    let dial = ring(arena, DIAL, 0.9, if running { color } else { color.with_alpha(0.55) }, c.surface, left);
    let ends = timer.ends_at(&app.clock).map_or_else(String::new, |at| if running { format!("until {at}") } else { "paused".into() });
    let hint = if !running && timer.left == timer.total { "ready".into() } else { ends };
    let time = ui!(arena, t =>
        Column(items_center, gap: 2.0, children: [
            Text(format_timer(timer.left), size: 42.0, weight: SemiBold, color: c.text, no_wrap),
            Text(hint, size: t.type_scale.caption, color: c.text_secondary, no_wrap),
        ])
    );
    let time = div().absolute().inset_all(0.0).col().items_center().justify_center().child(time).build(arena);
    let dial = div().w(DIAL).h(DIAL).shrink_0().children([dial, time]).build(arena);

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

    let body = ui!(arena, t =>
        Row(w_full, items_center, gap: 32.0, children: [
            dial,
            Column(grow: 1.0, min_w: 0.0, gap: 16.0, children: [
                Row(w_full, items_center, justify_between, children: [phases, round]),
                Row(w_full, items_center, justify_between, children: [lengths, more]),
                Row(w_full, items_center, gap: 8.0, children: [start, reset]),
            ]),
        ])
    );
    card(app, arena, t, body)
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
