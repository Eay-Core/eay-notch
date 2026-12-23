//! Settings: grouped rows, one control per line.

use crate::app::{GatewayMsg, Msg, Notch, PrefsMsg, ShelfMsg};
use crate::core::prefs::{AnimSpeed, AnimStyle};
use crate::core::look::{EdgeLight, GlassLayout, GlassTint, Look, LookPreset, Material};
use crate::core::theme::{AccentSwatch, ThemePreset};
use crate::platform::{hotkey, window};
use crate::ui::controls::{card, gateway_action, group, pill, quiet, segments};
use eayui_components::{ControlSize, Switch, ui};
use eayui_core::{AccessRole, Accessible, EayTheme, NodeId, Rgba, UiArena, div};

pub fn view(app: &Notch, arena: &mut UiArena, t: &EayTheme) -> NodeId {
    let p = &app.prefs;

    let mut glass = Vec::new();
    if window::has_glass() {
        glass.push(toggle(arena, t, "Liquid Glass", p.liquid_glass, Msg::Prefs(PrefsMsg::LiquidGlass)));
    }
    if app.is_glass() {
        let l = p.look;
        let presets: Vec<NodeId> = LookPreset::ALL
            .iter()
            .map(|v| pill(v.label(), v.look() == l, Msg::Prefs(PrefsMsg::Look(v.look()))).build(arena, t))
            .collect();
        glass.push(ui!(arena, t => Row(w_full, wrap, gap: 6.0, py: 10.0, children: [for v in presets { v }])));
        let layout = segments(arena, t, 0, GlassLayout::ALL, l.layout, |v| v.label().into(), |v| Msg::Prefs(PrefsMsg::Look(Look { layout: v, ..l })));
        glass.push(row(arena, t, "Layout", layout));
        let material = segments(arena, t, 1, Material::ALL, l.material, |v| v.label().into(), |v| Msg::Prefs(PrefsMsg::Look(Look { material: v, ..l })));
        glass.push(row(arena, t, "Material", material));
        let darkness = segments(arena, t, 6, &Look::DARKNESS, l.darkness, |v| format!("{v}%"), |v| Msg::Prefs(PrefsMsg::Look(Look { darkness: v, ..l })));
        glass.push(row(arena, t, "Darkness", darkness));
        let tint = segments(arena, t, 7, GlassTint::ALL, l.tint, |v| v.label().into(), |v| Msg::Prefs(PrefsMsg::Look(Look { tint: v, ..l })));
        glass.push(row(arena, t, "Tint", tint));
        let edge = segments(arena, t, 8, EdgeLight::ALL, l.edge, |v| v.label().into(), |v| Msg::Prefs(PrefsMsg::Look(Look { edge: v, ..l })));
        glass.push(row(arena, t, "Edge light", edge));
    }

    let mut look = Vec::new();
    let themes = ThemePreset::ALL
        .map(|v| swatch(arena, t, v.label(), v.palette().tint, p.theme_preset == v, Msg::Prefs(PrefsMsg::Theme(v))));
    look.push(swatches(arena, t, "Theme", p.theme_preset.label(), &themes));
    let accents = AccentSwatch::ALL
        .map(|v| swatch(arena, t, v.label(), v.color(), p.accent == v, Msg::Prefs(PrefsMsg::Accent(v))));
    look.push(swatches(arena, t, "Accent", p.accent.label(), &accents));
    look.push(toggle(arena, t, "Accent outline", p.border_glow, Msg::Prefs(PrefsMsg::BorderGlow)));
    let corners = [14_u16, 22, 28];
    let corners = segments(arena, t, 2, &corners, p.corner_radius as u16, |r| r.to_string(), |v| Msg::Prefs(PrefsMsg::CornerRadius(v)));
    look.push(row(arena, t, "Corner radius", corners));

    let style = segments(arena, t, 3, &AnimStyle::ALL, p.anim_style, |s| s.label().into(), |v| Msg::Prefs(PrefsMsg::AnimStyle(v)));
    let speed = segments(arena, t, 4, &AnimSpeed::ALL, p.anim_speed, |s| s.label().into(), |v| Msg::Prefs(PrefsMsg::AnimSpeed(v)));
    let motion = vec![row(arena, t, "Animation", style), row(arena, t, "Speed", speed)];

    let mut behavior = vec![
        toggle(arena, t, "Open on hover", p.hover_to_expand, Msg::Prefs(PrefsMsg::HoverExpand)),
        toggle(arena, t, "Close when the pointer leaves", p.auto_collapse_on_leave, Msg::Prefs(PrefsMsg::AutoCollapse)),
    ];
    if p.auto_collapse_on_leave {
        let delays = [200_u64, 350, 700];
        let delay = segments(arena, t, 5, &delays, p.collapse_delay_ms, |ms| format!("{ms} ms"), |v| Msg::Prefs(PrefsMsg::CollapseDelay(v)));
        behavior.push(row(arena, t, "Close after", delay));
    }
    if !window::has_notch() {
        behavior.push(toggle(arena, t, "Tuck away when idle", p.tuck_away, Msg::Prefs(PrefsMsg::TuckAway)));
    }
    let shortcut = format!("Open with {}", hotkey::LABEL);
    behavior.push(toggle(arena, t, &shortcut, p.shortcut, Msg::Prefs(PrefsMsg::Shortcut)));
    let history = Msg::Shelf(ShelfMsg::ToggleHistory);
    behavior.push(toggle(arena, t, "Remember copied items", p.clipboard_history, history));
    behavior.push(toggle(arena, t, "Show clock", p.show_clock, Msg::Prefs(PrefsMsg::ShowClock)));
    behavior.push(toggle(arena, t, "Show battery", p.show_battery, Msg::Prefs(PrefsMsg::ShowBattery)));

    let s = &app.service;
    let version = s.version.as_deref().unwrap_or("not connected");
    // Switching versions restarts the gateway, which would cut off a running agent.
    let update = pill("Update", false, Msg::Gateway(GatewayMsg::Update)).disabled(!app.runs.is_empty());
    let update = gateway_action(app, false).unwrap_or(update).build(arena, t);
    let startup = vec![
        toggle(arena, t, "Open at login", s.opens_at_login, Msg::Gateway(GatewayMsg::ToggleLogin)),
        toggle(arena, t, "Start eay-gateway automatically", p.start_gateway, Msg::Gateway(GatewayMsg::ToggleAutoStart)),
        row(arena, t, &format!("eay-gateway ({version})"), update),
    ];

    let preview = pill("Preview animation", false, Msg::PreviewAnim).build(arena, t);
    let reset = quiet("Reset to defaults", Msg::Prefs(PrefsMsg::Reset)).build(arena, t);
    let glass = (!glass.is_empty()).then(|| section(app, arena, t, "Glass", glass));
    let look = section(app, arena, t, "Appearance", look);
    let motion = section(app, arena, t, "Motion", motion);
    let behavior = section(app, arena, t, "Behavior", behavior);
    let startup = section(app, arena, t, "Startup", startup);
    let quit = quiet("Quit eay-notch", Msg::Quit).build(arena, t);
    let footer = ui!(arena, t => Row(w_full, gap: 8.0, children: [preview, reset, quit]));
    let footer = card(app, arena, t, footer);
    ui!(arena, t =>
        Column(w_full, gap: 12.0, children: [
            for g in glass.into_iter() { g }
            look,
            motion,
            behavior,
            startup,
            footer,
        ])
    )
}

fn section(app: &Notch, arena: &mut UiArena, t: &EayTheme, title: &str, rows: Vec<NodeId>) -> NodeId {
    let mut lines = Vec::with_capacity(rows.len() * 2);
    for (i, row) in rows.into_iter().enumerate() {
        if i > 0 {
            lines.push(div().w_full().h(1.0).shrink_0().bg(t.colors.border).build(arena));
        }
        lines.push(row);
    }
    let rows = div().col().w_full().px(if app.is_tiled() { 0.0 } else { 14.0 }).children(lines).build(arena);
    let rows = group(app, arena, t, 0.0, vec![rows]);
    let body = ui!(arena, t =>
        Column(w_full, shrink_0, gap: 6.0, children: [
            Text(title, size: t.type_scale.caption, color: t.colors.text_muted),
            rows,
        ])
    );
    card(app, arena, t, body)
}

fn row(arena: &mut UiArena, t: &EayTheme, label: &str, control: NodeId) -> NodeId {
    ui!(arena, t =>
        Row(w_full, min_h: 42.0, items_center, justify_between, gap: 12.0, children: [
            Text(label, size: t.type_scale.small, color: t.colors.text),
            control,
        ])
    )
}

fn toggle(arena: &mut UiArena, t: &EayTheme, label: &str, on: bool, msg: Msg) -> NodeId {
    // `Switch` puts its own label on the right, so it gets the name for screen readers only.
    let switch = Switch::new("", on).size(ControlSize::Sm).on_click(msg).build(arena, t);
    arena.set_accessible(switch, Accessible::new(AccessRole::Switch, label).checked(on));
    row(arena, t, label, switch)
}

fn swatches(arena: &mut UiArena, t: &EayTheme, label: &str, current: &str, all: &[NodeId]) -> NodeId {
    let control = ui!(arena, t =>
        Row(gap: 4.0, items_center, children: [
            Text(current, size: t.type_scale.caption, color: t.colors.text_muted),
            for s in all { *s }
        ])
    );
    row(arena, t, label, control)
}

fn swatch(arena: &mut UiArena, t: &EayTheme, label: &str, color: Rgba, on: bool, msg: Msg) -> NodeId {
    let fill = div()
        .w(16.0)
        .h(16.0)
        .rounded(8.0)
        .bg(color)
        .border(1.0, t.colors.border_strong)
        .build(arena);
    let ring = if on { t.colors.text } else { t.colors.text.with_alpha(0.0) };
    div()
        .row()
        .items_center()
        .justify_center()
        .w(26.0)
        .h(26.0)
        .rounded(13.0)
        .border(2.0, ring)
        .press_scale(0.88)
        .on_click(msg)
        .accessible(Accessible::new(AccessRole::RadioButton, label).checked(on))
        .child(fill)
        .build(arena)
}
