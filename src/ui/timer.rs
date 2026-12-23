//! Timer tab: focus countdown with its progress ring around the play button.

use crate::app::{Msg, Notch, TimerMsg};
use crate::platform::format_timer;
use crate::ui::controls::{card, icon, icon_button, pill};
use eayui_components::{CircularProgress, IconKind, ui};
use eayui_core::{AccessRole, Accessible, EayTheme, NodeId, UiArena, div};

const RING: f32 = 92.0;
const PLAY: f32 = 64.0;

pub fn view(app: &Notch, arena: &mut UiArena, t: &EayTheme) -> NodeId {
    let c = &t.colors;
    let done = 1.0 - app.timer_left as f32 / app.timer_total.max(1) as f32;
    let ring = CircularProgress::new(done.clamp(0.0, 1.0))
        .size(RING)
        .show_label(false)
        .build(arena, t);

    let (kind, label) = if app.timer_running {
        (IconKind::Pause, "Pause timer")
    } else {
        (IconKind::Play, "Start timer")
    };
    let glyph = icon(arena, t, kind, 24.0, c.text);
    let gap = (RING - PLAY) / 2.0;
    let play = div()
        .absolute()
        .inset(Some(gap), None, None, Some(gap))
        .w(PLAY)
        .h(PLAY)
        .row()
        .items_center()
        .justify_center()
        .rounded(PLAY / 2.0)
        .bg(c.elevated)
        .hover_bg(c.hover)
        .press_scale(0.94)
        .on_click(Msg::Timer(TimerMsg::Toggle))
        .accessible(Accessible::new(AccessRole::Button, label))
        .child(glyph)
        .build(arena);
    let dial = div().w(RING).h(RING).shrink_0().children([ring, play]).build(arena);

    let mut presets: Vec<NodeId> = [("5 min", 5), ("15 min", 15), ("25 min", 25)]
        .into_iter()
        .map(|(label, min)| pill(label, false, Msg::Timer(TimerMsg::Preset(min))).build(arena, t))
        .collect();
    presets.push(pill("+5", false, Msg::Timer(TimerMsg::AddMinutes(5))).build(arena, t));
    presets.push(icon_button(arena, t, IconKind::RotateCcw, "Reset timer", c.text_secondary, Msg::Timer(TimerMsg::Reset)));

    let body = ui!(arena, t =>
        Row(w_full, items_center, justify_between, children: [
            Column(gap: 10.0, children: [
                Text(format_timer(app.timer_left), size: 52.0, weight: SemiBold, color: c.text),
                Row(gap: 6.0, items_center, children: [for p in presets { p }]),
            ]),
            dial,
        ])
    );
    card(app, arena, t, body)
}
