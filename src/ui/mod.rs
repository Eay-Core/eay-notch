//! Pure UI view layer. Every function reads `&Notch` snapshots — no IO or network calls here.

mod actions;
mod agents;
mod ask;
mod chart;
mod controls;
mod lyrics;
mod music;
mod settings;
mod shelf;
#[cfg(test)]
mod shots;
mod timer;
mod tools;
mod usage;

#[cfg(test)]
pub use settings::alone;
pub use settings::view as settings;

use crate::app::{MEASURE_BODY, MEASURE_FOOTER, Msg, Notch, PrefsMsg, SCROLL_BODY, Tab};
use crate::platform::{PANEL_WIDTH, window};
use controls::{card, dot, icon, icon_button, note, over_glass, ring};
use eayui_components::{AnimateLoop, Easing, IconKind, LoopPreset, ui};
use eayui_core::{
    AccessRole, Accessible, EayTheme, NodeId, Rgba, UiArena, div, text_medium, text_no_wrap,
};

const TAB_FADE: u64 = 0x00E4_7A01;
const TAB_SLOT: u64 = 0x00E4_7A10;
/// Marks that a new version is there.
const UPDATE: Rgba = Rgba::rgba8(255, 159, 10, 255);
const BLACK: Rgba = Rgba::rgba8(0, 0, 0, 255);
const WHITE: Rgba = Rgba::rgba8(255, 255, 255, 255);

/// The island: a black notch that dissolves into glass as it opens.
pub fn root(app: &Notch, arena: &mut UiArena, t: &EayTheme) -> NodeId {
    let shape = app.shape;
    let open = app.openness;
    let left = (arena.viewport_width - shape.w) / 2.0;

    let mut layers = vec![surface(app, arena)];
    if open < 0.5 {
        layers.push(compact_strip(app, arena, t, 1.0 - open * 2.0));
    }
    if open > 0.01 {
        layers.push(panel(app, arena, t, app.content_opacity()));
    }

    let mut island = div()
        .absolute()
        .inset(Some(0.0), None, None, Some(left))
        .w(shape.w)
        .h(shape.h)
        .clip()
        .rounded_b(shape.radius)
        .children(layers);
    if app.prefs.border_glow && !app.is_tiled() {
        let rim = app.prefs.accent.color().with_alpha(0.8 * open);
        island = island.border(1.0, rim);
    }
    let island = island.build(arena);
    div().w_full().h_full().child(island).build(arena)
}

/// Background: theme colour over the glass, then black ink that keeps the hardware notch hidden.
fn surface(app: &Notch, arena: &mut UiArena) -> NodeId {
    if app.is_tiled() {
        // Only the bar around the camera is solid. The tiles below it float over the desktop.
        return div()
            .absolute()
            .inset(Some(0.0), Some(0.0), None, Some(0.0))
            .h(window::compact().h)
            .rounded_b(app.shape.radius.min(window::compact().h / 2.0))
            .bg(BLACK)
            .build(arena);
    }
    let open = app.openness;
    let colors = app.prefs.theme_preset.palette();
    let paint = |color: Rgba| if app.is_glass() { app.prefs.look.fill(color, app.prefs.accent.color()) } else { color };
    let fill = |arena: &mut UiArena, node: eayui_core::DivBuilder| {
        node.absolute()
            .inset(Some(0.0), Some(0.0), None, Some(0.0))
            .build(arena)
    };
    let radius = app.shape.radius;
    let theme = div().h(app.shape.h).rounded_b(radius);
    // Under the closed island it could not be seen, and would only cost power.
    let theme = if window::EAYUI_GLASS && app.is_glass() && open > 0.0 {
        over_glass(app, theme, colors.bottom)
    } else {
        theme.bg_linear(180.0, paint(colors.top), paint(colors.bottom))
    };
    let theme = fill(arena, theme);
    // The scrim covers the light Apple's glass catches on its edge, so draw it again on top.
    let edge = if app.prefs.theme_preset.is_light() { 0.7 } else { app.prefs.look.edge.alpha() };
    let rim = div()
        .h(app.shape.h)
        .rounded_b(radius)
        .border(1.0, WHITE.with_alpha(edge * open));
    let rim = fill(arena, rim);
    let ink = div()
        .h(window::compact().h + 26.0)
        .opacity(open)
        .bg_linear_3(180.0, BLACK, BLACK.with_alpha(0.72), BLACK.with_alpha(0.0));
    let ink = fill(arena, ink);
    let closed = div()
        .h(app.shape.h)
        .rounded_b(radius)
        .bg(BLACK.with_alpha(1.0 - open));
    let closed = fill(arena, closed);
    div()
        .absolute()
        .inset_all(0.0)
        .children([theme, rim, ink, closed])
        .build(arena)
}

fn compact_strip(app: &Notch, arena: &mut UiArena, t: &EayTheme, opacity: f32) -> NodeId {
    let (label, color) = app.status();
    let busy = app.is_waiting() || !app.runs.is_empty() || app.timer.is_running();
    if let Some(song) = app.strip_song() {
        return music::strip(app, arena, t, song, opacity);
    }
    let light = if app.timer.is_running() && !app.is_waiting() && app.runs.is_empty() {
        let left = app.timer.left as f32 / app.timer.total.max(1) as f32;
        ring(arena, 14.0, 0.62, timer::color(app), WHITE.with_alpha(0.2), left)
    } else {
        let light = dot(arena, color, 7.0);
        AnimateLoop::new(light).preset(LoopPreset::Pulse).paused(!busy).build(arena)
    };
    let text = text_medium(arena, label.as_str(), WHITE.with_alpha(0.86), t.type_scale.caption);
    let text = text_no_wrap(arena, text);
    div()
        .absolute()
        .inset(Some(0.0), None, None, Some(0.0))
        .w(app.shape.w)
        .h(window::compact().h)
        .row()
        .items_center()
        .justify_between()
        .px(16.0)
        .opacity(opacity)
        .on_click(Msg::Toggle)
        .accessible(Accessible::new(AccessRole::Button, format!("Open eay-notch, {label}")))
        .children([light, text])
        .build(arena)
}

/// Open panel, laid out at its final size so nothing reflows while the island moves.
fn panel(app: &Notch, arena: &mut UiArena, t: &EayTheme, opacity: f32) -> NodeId {
    let header = header(app, arena, t);
    let (body, footer) = match app.tab {
        Tab::Agents => (agents::view(app, arena, t), None),
        Tab::Ask => (ask::view(app, arena, t), Some(ask::composer(app, arena, t))),
        Tab::Shelf => (shelf::view(app, arena, t), None),
        Tab::Timer => (timer::view(app, arena, t), None),
        Tab::Tools => (tools::view(app, arena, t), None),
        Tab::Actions => (actions::view(app, arena, t), None),
        Tab::Music => (music::view(app, arena, t), None),
        Tab::Usage => (usage::view(app, arena, t), None),
    };
    let key = app.tab.key();

    let prev = arena.transition_keys.insert(TAB_FADE, key);
    if prev.is_some_and(|k| k != key) {
        arena.tweens.remove(&TAB_FADE);
    }
    let first = if prev.is_none() { 1.0 } else { 0.0 };
    let fade = arena.animate_tween_from(TAB_FADE, first, 1.0, 0.22, Easing::EaseOut);

    let mut notes = Vec::new();
    if let Some(error) = &app.error {
        let line = note(arena, t, IconKind::CircleX, error, t.colors.danger);
        notes.push(card(app, arena, t, line));
    } else if let Some(feedback) = &app.feedback {
        let line = note(arena, t, IconKind::Check, feedback, t.colors.text_secondary);
        notes.push(card(app, arena, t, line));
    }
    // Tiles line up with the bar above them. A shared sheet needs a margin instead.
    let (side, bottom) = if app.is_tiled() { (0.0, 0.0) } else { (18.0, 16.0) };
    let content = div()
        .col()
        .w_full()
        .shrink_0()
        .px(side)
        .pt(10.0)
        .pb(bottom)
        .gap(12.0)
        .measure_height(MEASURE_BODY + key)
        .child(body)
        .children(notes)
        .build(arena);
    let scroll = div()
        .col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .clip()
        .scroll_y(SCROLL_BODY + key)
        .opacity(fade)
        .translate(0.0, (1.0 - fade) * 6.0)
        .child(content)
        .build(arena);

    let mut children = vec![header, scroll];
    if let Some(footer) = footer {
        children.push(
            div()
                .col()
                .w_full()
                .shrink_0()
                .px((side - 4.0).max(0.0))
                .pt(if app.is_tiled() { 12.0 } else { 0.0 })
                .pb((bottom - 2.0).max(0.0))
                .measure_height(MEASURE_FOOTER + key)
                .child(footer)
                .build(arena),
        );
    }
    div()
        .absolute()
        .inset(Some(0.0), None, None, Some((app.shape.w - PANEL_WIDTH) / 2.0))
        .w(PANEL_WIDTH)
        .h(app.panel_height)
        .col()
        .opacity(opacity)
        .translate(0.0, (1.0 - opacity) * -8.0)
        .children(children)
        .build(arena)
}

/// Tabs on the left of the hardware notch, status and settings on the right.
fn header(app: &Notch, arena: &mut UiArena, t: &EayTheme) -> NodeId {
    let tabs = [
        (Tab::Agents, IconKind::Bot, "Agents", app.is_waiting() || !app.runs.is_empty()),
        (Tab::Ask, IconKind::MessageCircle, "Ask", app.ask.running.is_some()),
        (Tab::Shelf, IconKind::Inbox, "Shelf", !app.shelf.files.is_empty()),
        (Tab::Timer, IconKind::Timer, "Timer", app.timer.is_running()),
        (Tab::Tools, IconKind::Wrench, "Tools", app.tools.awake),
    ]
    .map(|(tab, kind, label, live)| tab_button(app, arena, t, tab, kind, label, live));
    let tabs = div()
        .row()
        .items_center()
        .gap(2.0)
        .accessible(Accessible::new(AccessRole::TabList, "Sections"))
        .children(tabs)
        .build(arena);

    let mut right = Vec::new();
    if app.prefs.show_battery
        && let Some(b) = &app.battery
    {
        let kind = if b.charging { IconKind::BatteryCharging } else { IconKind::BatteryFull };
        let battery = icon(arena, t, kind, 15.0, WHITE.with_alpha(0.7));
        let percent = format!("{}%", b.percent);
        right.push(ui!(arena, t =>
            Row(gap: 4.0, px: 6.0, items_center, children: [
                battery,
                Text(percent, size: t.type_scale.caption, color: WHITE.with_alpha(0.8), no_wrap),
            ])
        ));
    }
    // Not with the other tabs: a sixth one would reach under the hardware notch. For the same
    // reason these two show no label.
    for (tab, kind, label) in [(Tab::Music, IconKind::Music, "Music"), (Tab::Usage, IconKind::ChartColumn, "Usage")] {
        let on = app.tab == tab;
        let button = header_button(arena, t, kind, label, on, Msg::SelectTab(tab));
        arena.set_accessible(button, Accessible::new(AccessRole::Tab, label).selected(on));
        right.push(button);
    }
    let pin_label = if app.pinned { "Let the panel close" } else { "Keep the panel open" };
    right.push(header_button(arena, t, IconKind::Pin, pin_label, app.pinned, Msg::TogglePin));
    let mut button = vec![header_button(arena, t, IconKind::Settings, "Settings", false, Msg::Prefs(PrefsMsg::Open))];
    if app.notch_update().or(app.gateway_update()).is_some() {
        let mark = dot(arena, UPDATE, 7.0);
        button.push(div().absolute().inset(Some(2.0), Some(2.0), None, None).child(mark).build(arena));
    }
    right.push(div().children(button).build(arena));
    let right = div().row().items_center().gap(2.0).children(right).build(arena);

    div()
        .row()
        .w_full()
        .h(window::compact().h)
        .shrink_0()
        .items_center()
        .justify_between()
        .px(12.0)
        .on_click(Msg::Toggle)
        .accessible(Accessible::new(AccessRole::Button, "Close eay-notch"))
        .children([tabs, right])
        .build(arena)
}

fn header_button(
    arena: &mut UiArena,
    t: &EayTheme,
    kind: IconKind,
    label: &str,
    on: bool,
    msg: Msg,
) -> NodeId {
    let color = if on { WHITE } else { WHITE.with_alpha(0.66) };
    let button = icon_button(arena, t, kind, label, color, msg);
    let bg = WHITE.with_alpha(if on { 0.18 } else { 0.0 });
    div().rounded(14.0).bg(bg).child(button).build(arena)
}

/// Icon that grows into a labelled pill when selected; its neighbours slide to make room.
fn tab_button(
    app: &Notch,
    arena: &mut UiArena,
    t: &EayTheme,
    tab: Tab,
    kind: IconKind,
    label: &str,
    live: bool,
) -> NodeId {
    let active = app.tab == tab || (tab == Tab::Tools && app.tab == Tab::Actions);
    let color = if active { WHITE } else { WHITE.with_alpha(0.66) };
    let mut children = vec![icon(arena, t, kind, 15.0, color)];
    if active {
        let text = text_medium(arena, label, WHITE, t.type_scale.caption);
        children.push(text_no_wrap(arena, text));
    } else if live {
        children.push(dot(arena, app.status().1, 5.0));
    }
    let mut pill = div()
        .row()
        .items_center()
        .justify_center()
        .gap(5.0)
        .h(26.0)
        .min_w(30.0)
        .px(if active { 10.0 } else { 6.0 })
        .rounded(13.0)
        .hover_bg(WHITE.with_alpha(0.14))
        .press_scale(0.94)
        .layout_key(TAB_SLOT + tab.key())
        .on_click(Msg::SelectTab(tab))
        .accessible(Accessible::new(AccessRole::Tab, label).selected(active));
    if active {
        pill = pill.bg(WHITE.with_alpha(0.18));
    }
    pill.children(children).build(arena)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{ActionsMsg, Page, ShelfMsg};
    use crate::platform::github::{Found, Login};
    use crate::core::gateway::Gateway;
    use crate::core::look::{GlassLayout, tile_radius};
    use crate::core::shelf::Clip;
    use crate::platform::{CANVAS, share};
    use eayui_core::{DroppedFile, EayApp, TestHarness};

    fn open_on(tab: Tab) -> TestHarness<Notch> {
        let mut app = Notch::new(Gateway::new(String::new()));
        app.expanded = true;
        app.tab = tab;
        let (w, h) = CANVAS;
        let mut ui = TestHarness::with_size(app, w, h);
        for _ in 0..60 {
            ui.advance(1.0 / 30.0);
        }
        ui
    }

    #[test]
    fn tabs_never_reach_under_the_hardware_notch() {
        for tab in [Tab::Agents, Tab::Ask, Tab::Shelf, Tab::Timer, Tab::Tools, Tab::Usage, Tab::Music, Tab::Actions] {
            let ui = open_on(tab);
            let last = ui.find_by_role_and_label(AccessRole::Tab, "Tools").unwrap();
            let b = ui.node_bounds(last).unwrap();
            let notch_left = (CANVAS.0 - window::notch_width()) / 2.0;
            assert!(b.x + b.width <= notch_left, "{tab:?}: {} > {notch_left}", b.x + b.width);
            let usage = ui.find_by_role_and_label(AccessRole::Tab, "Usage").unwrap();
            let x = ui.node_bounds(usage).unwrap().x;
            // With a battery in front of it.
            assert!(x - 70.0 >= CANVAS.0 - notch_left, "{tab:?}: {x}");
        }
    }

    #[test]
    fn tiles_layout_gives_every_tab_glass_to_sit_on() {
        for tab in [Tab::Agents, Tab::Ask, Tab::Shelf, Tab::Timer, Tab::Tools, Tab::Usage, Tab::Music, Tab::Actions] {
            let mut ui = open_on(tab);
            let tiles = |ui: &TestHarness<Notch>| {
                ui.arena().pointer.tracked_rects.keys().filter(|k| tile_radius(**k).is_some()).count()
            };
            assert_eq!(tiles(&ui) > 0, window::has_glass(), "{tab:?}");
            ui.app_mut().prefs.look.layout = GlassLayout::Panel;
            ui.render();
            assert_eq!(tiles(&ui), 0, "{tab:?}");
        }
    }

    #[test]
    fn workflow_runs_open_from_tools_and_ask_for_a_login() {
        let mut ui = open_on(Tab::Tools);
        assert!(ui.click("GitHub Actions"));
        assert_eq!(ui.app().tab, Tab::Actions);
        let out = Found { login: Login::Out, runs: Vec::new(), hidden: Vec::new() };
        // An answer from before the login changed.
        ui.app_mut().update(Msg::Actions(ActionsMsg::Found(9, Ok(out.clone()))));
        assert!(ui.app().actions.found.is_none());
        ui.app_mut().update(Msg::Actions(ActionsMsg::Found(0, Ok(out))));
        ui.render();
        assert!(ui.click("Sign in"));
        assert!(ui.app().page == Page::GitHub);
    }

    #[test]
    fn dropped_files_and_copied_items_show_on_the_shelf() {
        let mut ui = open_on(Tab::Agents);
        ui.app_mut().on_file_drop(DroppedFile::from_path_raw("/tmp/plan.pdf".into()), (0.0, 0.0));
        ui.app_mut().update(Msg::Shelf(ShelfMsg::Clipped(Clip::Text("\n  hello\nworld".into()))));
        ui.render();
        for label in [share::LABEL, "Remove plan.pdf", "Copy hello"] {
            assert!(ui.find_by_role_and_label(AccessRole::Button, label).is_some(), "{label}");
        }
        assert!(ui.click("Remove plan.pdf"));
        assert!(ui.app().shelf.files.is_empty());
        ui.app_mut().update(Msg::Shelf(ShelfMsg::ClearClips));
        assert!(ui.app().shelf.clips.is_empty());
    }
}
