//! Small building blocks shared by the tabs.

use crate::app::{GatewayMsg, Msg, Notch};
use crate::core::look::{Material, tile_key};
use crate::platform::window;
use eayui_components::{
    Button, ButtonVariant, ControlSize, Icon, IconKind, TextInput, TextInputStyle, ui,
};
use eayui_core::{
    AccessRole, Accessible, DivBuilder, EayTheme, GpuShape, NodeId, Rgba, Spring, SystemGlass, UiArena, div,
    text_medium, text_no_wrap,
};
use std::f32::consts::{FRAC_PI_2, TAU};

pub fn icon(arena: &mut UiArena, t: &EayTheme, kind: IconKind, size: f32, color: Rgba) -> NodeId {
    Icon::new(kind).size(size).color(color).build(arena, t)
}

pub fn dot(arena: &mut UiArena, color: Rgba, size: f32) -> NodeId {
    div().w(size).h(size).shrink_0().rounded(size / 2.0).bg(color).build(arena)
}

/// `share` of a circle, clockwise from the top. `hole` is the size of its inside.
pub fn ring(arena: &mut UiArena, size: f32, hole: f32, color: Rgba, track: Rgba, share: f32) -> NodeId {
    let parts = [(track, 1.0), (color, share)].map(|(color, share)| {
        let shape = GpuShape::Arc { inner_ratio: hole, start_rad: -FRAC_PI_2, sweep_rad: TAU * share, gap_px: 0.0, rounded_caps: true };
        div().absolute().inset_all(0.0).w(size).h(size).bg(color).gpu_shape(shape).build(arena)
    });
    div().w(size).h(size).shrink_0().children(parts).build(arena)
}

pub fn icon_button(
    arena: &mut UiArena,
    t: &EayTheme,
    kind: IconKind,
    label: &str,
    color: Rgba,
    msg: Msg,
) -> NodeId {
    let glyph = icon(arena, t, kind, 15.0, color);
    div()
        .row()
        .items_center()
        .justify_center()
        .w(28.0)
        .h(28.0)
        .shrink_0()
        .rounded(14.0)
        .hover_bg(t.colors.hover)
        .press_scale(0.9)
        .on_click(msg)
        .accessible(Accessible::new(AccessRole::Button, label))
        .child(glyph)
        .build(arena)
}

/// Capsule button. `primary` is for the one action a view is about.
pub fn pill(label: &str, primary: bool, msg: Msg) -> Button<'_> {
    Button::new(label)
        .variant(if primary { ButtonVariant::Primary } else { ButtonVariant::Secondary })
        .size(ControlSize::Sm)
        .rounded_full(true)
        .on_click(msg)
}

/// What to do about an `eay-gateway` that is busy or not installed. Otherwise nothing.
pub fn gateway_action(app: &Notch, primary: bool) -> Option<Button<'static>> {
    let install = Msg::Gateway(GatewayMsg::Install);
    match app.service.busy {
        Some(doing) => Some(pill(doing, primary, install).disabled(true)),
        None if app.service.installed => None,
        None => Some(pill("Install eay-gateway", primary, install)),
    }
}

/// Borderless button for secondary housekeeping.
pub fn quiet(label: &str, msg: Msg) -> Button<'_> {
    pill(label, false, msg).variant(ButtonVariant::Ghost)
}

/// One-line message with an icon, for results and errors.
pub fn note(arena: &mut UiArena, t: &EayTheme, kind: IconKind, message: &str, color: Rgba) -> NodeId {
    let glyph = icon(arena, t, kind, 14.0, color);
    ui!(arena, t =>
        Row(w_full, gap: 6.0, items_center, children: [
            glyph,
            Text(message, size: t.type_scale.caption, color: color),
        ])
    )
}

/// Background for a block of the panel: its own glass, or a translucent fill on the shared sheet.
pub fn tile(app: &Notch, arena: &mut UiArena, t: &EayTheme, radius: f32, node: DivBuilder) -> DivBuilder {
    let node = node.rounded(radius);
    if !app.is_tiled() {
        return node.bg(t.colors.surface);
    }
    let look = app.prefs.look;
    let rim = if app.prefs.border_glow {
        app.prefs.accent.color().with_alpha(0.8)
    } else {
        Rgba::rgba8(255, 255, 255, 255).with_alpha(look.edge.alpha())
    };
    let key = tile_key(arena.next_auto_key(), radius);
    over_glass(app, node, app.prefs.theme_preset.palette().bottom).border(1.0, rim).track_bounds(key)
}

/// Paints `color` over the glass behind `node`. A plain blur does not darken a white desktop like
/// Apple's glass does, so there is always a layer that keeps text easy to read.
pub fn over_glass(app: &Notch, node: DivBuilder, color: Rgba) -> DivBuilder {
    let look = app.prefs.look;
    let paint = look.fill(color, app.prefs.accent.color());
    if !window::EAYUI_GLASS {
        return node.bg(paint);
    }
    // Clear glass has 35% of `color`, and the tint covers a part of the rest. For Regular that
    // makes 50% without any darkness and 70% with the default look.
    let more = if look.material == Material::Clear { paint.a } else { 0.23 + 0.77 * paint.a };
    let tint = if paint.a > 0.0 { paint } else { color };
    node.bg(color).system_glass(SystemGlass::CLEAR.tint(tint.with_alpha(more)))
}

/// Gives loose content a tile to sit on. On the shared sheet it needs none.
pub fn card(app: &Notch, arena: &mut UiArena, t: &EayTheme, content: NodeId) -> NodeId {
    if !app.is_tiled() {
        return content;
    }
    let node = div().col().w_full().shrink_0().p(16.0);
    tile(app, arena, t, app.prefs.corner_radius as f32, node).child(content).build(arena)
}

/// Rounded translucent area for content that belongs together. A tile around it does that already.
pub fn group(app: &Notch, arena: &mut UiArena, t: &EayTheme, padding: f32, children: Vec<NodeId>) -> NodeId {
    let tiled = app.is_tiled();
    div()
        .col()
        .w_full()
        .shrink_0()
        .p(if tiled { 0.0 } else { padding })
        .rounded(16.0)
        .bg(t.colors.surface.with_alpha(if tiled { 0.0 } else { t.colors.surface.a }))
        .children(children)
        .build(arena)
}

/// Choice over `all` with a thumb that slides to `current`. `id` keeps its motion state.
#[allow(clippy::too_many_arguments)]
pub fn segments<T: Copy + PartialEq>(
    arena: &mut UiArena,
    t: &EayTheme,
    id: u64,
    all: &[T],
    current: T,
    label: impl Fn(T) -> String,
    msg: impl Fn(T) -> Msg,
) -> NodeId {
    // Many options need a row of their own, see `settings::music`.
    let w = if all.len() > 5 { 62.0 } else { 66.0 };
    const H: f32 = 26.0;
    let c = &t.colors;
    let active = all.iter().position(|v| *v == current);
    let mut children = Vec::with_capacity(all.len() + 1);
    if let Some(i) = active {
        let x = arena.animate_spring_with(0xEA7_5E60 + id, i as f32 * w, Spring::SNAPPY);
        let thumb = div()
            .absolute()
            .inset(Some(2.0), None, None, Some(2.0 + x))
            .w(w)
            .h(H)
            .rounded(H / 2.0)
            .bg(c.border_strong);
        children.push(thumb.build(arena));
    }
    for (i, value) in all.iter().enumerate() {
        let on = active == Some(i);
        let name = label(*value);
        let color = if on { c.text } else { c.text_secondary };
        let text = text_medium(arena, name.as_str(), color, t.type_scale.caption);
        let text = text_no_wrap(arena, text);
        let option = div()
            .row()
            .items_center()
            .justify_center()
            .w(w)
            .h(H)
            .rounded(H / 2.0)
            .on_click(msg(*value))
            .accessible(Accessible::new(AccessRole::RadioButton, name).checked(on))
            .child(text);
        children.push(option.build(arena));
    }
    div()
        .row()
        .shrink_0()
        .p(2.0)
        .rounded(H / 2.0 + 2.0)
        .bg(c.surface)
        .children(children)
        .build(arena)
}

/// Capsule text field with `actions` inside its right end.
pub fn field(
    app: &Notch,
    arena: &mut UiArena,
    t: &EayTheme,
    id: u64,
    value: &str,
    placeholder: &str,
    actions: Vec<NodeId>,
) -> NodeId {
    let c = &t.colors;
    let clear = c.text.with_alpha(0.0);
    let input = TextInput::new(value)
        .placeholder(placeholder)
        .field_id(id)
        .style(TextInputStyle {
            bg: Some(clear),
            hover_bg: Some(clear),
            border: Some(clear),
            border_width: Some(0.0),
            ..TextInputStyle::default()
        })
        .build(arena, t);
    let node = div().row().w_full().items_center().gap(2.0).pl(6.0).pr(5.0).h(40.0).border(1.0, c.border);
    tile(app, arena, t, 20.0, node)
        .child(input)
        .children(actions)
        .build(arena)
}
