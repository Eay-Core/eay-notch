//! The closed notch: who is at work, news, music, the timer, or a face with something to read
//! beside it.

use super::{WHITE, music, timer};
use crate::app::{Glance, Msg, Notch, face, snores};
use crate::core::brand::Brand;
use crate::platform::window;
use crate::ui::controls::{dot, icon, ring};
use crate::ui::usage::{logo, short};
use eayui_components::{Easing, IconKind};
use eayui_core::{
    AccessRole, Accessible, EayTheme, GpuShape, NodeId, Rgba, TextCut, UiArena, div, text_cut, text_medium, text_no_wrap,
};
use std::f32::consts::TAU;

const GLANCE_FADE: u64 = 0xEA7_7003;
const GREEN: Rgba = Rgba::rgba8(48, 209, 88, 255);
const RED: Rgba = Rgba::rgba8(255, 99, 92, 255);
/// More logos do not fit beside a camera housing.
const MAX_LOGOS: usize = 3;

pub fn strip(app: &Notch, arena: &mut UiArena, t: &EayTheme, opacity: f32) -> NodeId {
    if let Some(song) = app.strip_song() {
        return music::strip(app, arena, t, song, opacity);
    }
    let (label, color) = app.status();
    let mut name = format!("Open eay-notch, {label}");
    let mut sides = Vec::new();
    if app.is_waiting() {
        sides.push(light(app, arena, color));
        sides.push(line(arena, t, &label, WHITE.with_alpha(0.86)));
    } else if app.is_working() {
        sides.push(logos(app, arena, t));
        sides.push(shimmer(app, arena, t, &label));
    } else if let Some(news) = &app.closed.news {
        name = format!("Open eay-notch, {}: {}", news.title, news.detail);
        let mut who: Vec<NodeId> = news.brand.iter().map(|b| logo(arena, t, b, 18.0)).collect();
        let title = line(arena, t, &news.title, WHITE);
        who.push(text_cut(arena, title, TextCut::End));
        sides.push(div().row().grow(1.0).min_w(0.0).items_center().gap(7.0).children(who).build(arena));
        let (kind, color) = if news.good { (IconKind::CircleCheck, GREEN) } else { (IconKind::CircleX, RED) };
        let mark = icon(arena, t, kind, 13.0, color);
        let detail = line(arena, t, &news.detail, color);
        sides.push(div().row().shrink_0().items_center().gap(4.0).children([mark, detail]).build(arena));
    } else if app.timer.is_running() {
        let left = app.timer.left as f32 / app.timer.total.max(1) as f32;
        sides.push(ring(arena, 14.0, 0.62, timer::color(app), WHITE.with_alpha(0.2), left));
        sides.push(line(arena, t, &label, WHITE.with_alpha(0.86)));
    } else {
        sides.push(light(app, arena, color));
        // Without the face the word has to say it.
        if app.connected || app.prefs.face {
            sides.extend(app.glance().map(|glance| self::glance(app, arena, t, glance)));
        } else {
            sides.push(line(arena, t, &label, WHITE.with_alpha(0.86)));
        }
    }
    div()
        .absolute()
        .inset(Some(0.0), None, None, Some(0.0))
        .w(app.shape.w)
        .h(window::compact().h)
        .row()
        .items_center()
        .justify_between()
        .gap(8.0)
        .px(14.0)
        .opacity(opacity)
        .on_click(Msg::Toggle)
        .accessible(Accessible::new(AccessRole::Button, name))
        .children(sides)
        .build(arena)
}

fn line(arena: &mut UiArena, t: &EayTheme, text: &str, color: Rgba) -> NodeId {
    let text = text_medium(arena, text, color, t.type_scale.caption);
    text_no_wrap(arena, text)
}

/// The face, or a dot for people who do not want one.
fn light(app: &Notch, arena: &mut UiArena, color: Rgba) -> NodeId {
    if !app.prefs.face {
        return dot(arena, color, 7.0);
    }
    let asleep = !app.connected;
    let (open, look) = if arena.reduced_motion { (1.0, 0.0) } else { face(app.closed.time) };
    let eyes = if app.is_waiting() { color } else { WHITE.with_alpha(if asleep { 0.5 } else { 0.92 }) };
    // Someone who waits looks at you with big eyes.
    let tall = if asleep { 2.0 } else { (open * if app.is_waiting() { 12.0 } else { 10.0 }).max(2.0) };
    let wide = if asleep { 6.0 } else { 4.5 };
    let mut parts: Vec<NodeId> =
        (0..2).map(|_| div().w(wide).h(tall).shrink_0().rounded(wide.min(tall) / 2.0).bg(eyes).build(arena)).collect();
    if asleep {
        let z = text_medium(arena, "z".repeat(snores(app.closed.time)), WHITE.with_alpha(0.5), 10.0);
        let z = text_no_wrap(arena, z);
        parts.push(div().h(16.0).child(z).build(arena));
    }
    // Room to look around without touching the edge.
    div().row().h(16.0).shrink_0().items_center().gap(5.0).px(4.0).translate(look * 3.0, 0.0).children(parts).build(arena)
}

fn glance(app: &Notch, arena: &mut UiArena, t: &EayTheme, glance: Glance) -> NodeId {
    let key = glance as u64;
    let before = arena.transition_keys.insert(GLANCE_FADE, key);
    if before.is_some_and(|k| k != key) {
        arena.tweens.remove(&GLANCE_FADE);
    }
    let shown = arena.animate_tween_from(GLANCE_FADE, if before.is_none() { 1.0 } else { 0.0 }, 1.0, 0.3, Easing::EaseOut);
    let ink = WHITE.with_alpha(0.86);
    let (kind, text) = match glance {
        Glance::Clock => (None, app.clock.clone()),
        Glance::Tokens => (Some(IconKind::ChartColumn), short(app.closed.tokens)),
        Glance::Battery => {
            let charging = app.battery.as_ref().is_some_and(|b| b.charging);
            let percent = app.battery.as_ref().map_or(0, |b| b.percent);
            (Some(if charging { IconKind::BatteryCharging } else { IconKind::BatteryFull }), format!("{percent}%"))
        }
    };
    let mut parts: Vec<NodeId> = kind.into_iter().map(|kind| icon(arena, t, kind, 12.0, ink.with_alpha(0.6))).collect();
    parts.push(line(arena, t, &text, ink));
    div().row().shrink_0().items_center().gap(4.0).opacity(shown).translate(0.0, (1.0 - shown) * 5.0).children(parts).build(arena)
}

/// The logos of everyone at work, each in its turning ring.
fn logos(app: &Notch, arena: &mut UiArena, t: &EayTheme) -> NodeId {
    let marks: Vec<NodeId> =
        app.works.0.iter().take(MAX_LOGOS).map(|w| at_work(app, arena, t, w.brand.as_ref(), 24.0)).collect();
    div().row().shrink_0().items_center().gap(1.0).children(marks).build(arena)
}

/// A logo with an arc that runs around it.
pub fn at_work(app: &Notch, arena: &mut UiArena, t: &EayTheme, brand: Option<&Brand>, size: f32) -> NodeId {
    let color = brand.and_then(|b| b.logo.as_ref()).and_then(|l| l.color()).unwrap_or(WHITE);
    let turn = (app.closed.time * 0.9).fract() as f32 * TAU;
    // The tail breathes, so that it does not look like a clock.
    let tail = 0.22 + 0.1 * (app.closed.time * 2.4).sin() as f32;
    let arc = |arena: &mut UiArena, color: Rgba, start_rad: f32, share: f32| {
        let shape = GpuShape::Arc { inner_ratio: 0.84, start_rad, sweep_rad: TAU * share, gap_px: 0.0, rounded_caps: true };
        div().absolute().inset_all(0.0).w(size).h(size).bg(color).gpu_shape(shape).build(arena)
    };
    let track = arc(arena, color.with_alpha(0.22), 0.0, 1.0);
    let runner = arc(arena, color, turn, tail);
    let inner = size * 0.58;
    let mark = match brand {
        Some(brand) => logo(arena, t, brand, inner),
        None => icon(arena, t, IconKind::Bot, inner, WHITE),
    };
    let mark = div().absolute().inset_all(0.0).row().items_center().justify_center().child(mark).build(arena);
    div().w(size).h(size).shrink_0().children([track, runner, mark]).build(arena)
}

/// A word with light running over its letters.
fn shimmer(app: &Notch, arena: &mut UiArena, t: &EayTheme, word: &str) -> NodeId {
    if arena.reduced_motion {
        return line(arena, t, word, WHITE.with_alpha(0.86));
    }
    let count = word.chars().count() as f32;
    // It starts and ends outside the word, for a pause between two passes.
    let at = (app.closed.time * 0.7).fract() as f32 * (count + 8.0) - 4.0;
    let letters: Vec<NodeId> = word
        .chars()
        .zip(0_u16..)
        .map(|(letter, i)| {
            let near = (1.0 - (f32::from(i) - at).abs() / 3.0).max(0.0);
            // A space alone has no width.
            let letter = if letter == ' ' { '\u{a0}' } else { letter };
            line(arena, t, &letter.to_string(), WHITE.with_alpha(0.5 + 0.5 * near))
        })
        .collect();
    div().row().shrink_0().children(letters).build(arena)
}

#[cfg(test)]
mod tests {
    use crate::app::{AgentsMsg, Msg, Notch};
    use crate::core::gateway::{Event, Gateway};
    use crate::platform::{CANVAS, window};
    use eayui_core::{AccessRole, EayApp, TestHarness};

    #[test]
    fn the_closed_notch_says_who_works_and_fits_beside_the_camera() {
        let mut app = Notch::new(Gateway::new(String::new()));
        app.connected = true;
        for id in ["a", "b", "c", "d"] {
            let event = Event { id: id.into(), agent: Some(id.into()), phase: "thinking".into(), ..Event::default() };
            app.update(Msg::Agents(AgentsMsg::Event(event)));
        }
        let ui = TestHarness::with_size(app, CANVAS.0, CANVAS.1);
        let strip = ui.find_by_role_and_label(AccessRole::Button, "Open eay-notch, 4 agents").unwrap();
        let wing = (window::compact().w - window::notch_width()) / 2.0;
        for side in ui.arena().nodes[strip].children.clone() {
            let width = ui.node_bounds(side).unwrap().width;
            assert!(!window::has_notch() || 14.0 + width <= wing, "{width} of {wing}");
        }
    }
}
