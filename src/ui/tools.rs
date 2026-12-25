//! Tools tab: quick actions, clipboard helpers, how busy the computer is, and a scratchpad.

use crate::app::{FIELD_NOTE, Msg, Notch, ToolMsg};
use crate::platform::QuickAction;
use crate::ui::actions;
use crate::ui::controls::{card, field, icon, icon_button, tile};
use eayui_components::{IconKind, ui};
use eayui_core::{AccessRole, Accessible, EayTheme, NodeId, Rgba, Spring, UiArena, div, text_medium, text_no_wrap};

const TILES: [[(&str, IconKind, ToolMsg); 5]; 2] = [
    [
        ("Screenshot", IconKind::Camera, ToolMsg::Run(QuickAction::Screenshot)),
        ("Terminal", IconKind::Terminal, ToolMsg::Run(QuickAction::OpenTerminal)),
        ("Mute", IconKind::VolumeX, ToolMsg::Run(QuickAction::ToggleMute)),
        ("Keep awake", IconKind::Coffee, ToolMsg::ToggleAwake),
        ("Lock", IconKind::Lock, ToolMsg::Run(QuickAction::LockScreen)),
    ],
    [
        ("Dark mode", IconKind::Moon, ToolMsg::Run(QuickAction::DarkMode)),
        ("Screen text", IconKind::Scan, ToolMsg::ScreenText),
        ("Format JSON", IconKind::Braces, ToolMsg::FormatJson),
        ("Plain text", IconKind::FileText, ToolMsg::PlainText),
        ("IP address", IconKind::Globe, ToolMsg::Address),
    ],
];

pub fn view(app: &Notch, arena: &mut UiArena, t: &EayTheme) -> NodeId {
    let c = &t.colors;
    let [first, second] = TILES.map(|row| {
        let tiles = row.map(|(label, kind, msg)| action(app, arena, t, label, kind, msg));
        div().row().w_full().gap(10.0).children(tiles).build(arena)
    });
    let load = load(app, arena, t);
    let github = actions::entry(app, arena, t);
    let paste = icon_button(arena, t, IconKind::Clipboard, "Paste into note", c.text_secondary, Msg::Tool(ToolMsg::PasteToNote));
    let mut actions = vec![paste];
    if !app.tools.note.is_empty() {
        let copy = Msg::Tool(ToolMsg::Copy(app.tools.note.clone(), "Note copied".into()));
        actions.push(icon_button(arena, t, IconKind::Check, "Copy note", c.text_secondary, copy));
        actions.push(icon_button(arena, t, IconKind::Trash2, "Clear note", c.text_secondary, Msg::Tool(ToolMsg::ClearNote)));
    }

    let note = field(app, arena, t, FIELD_NOTE, &app.tools.note, "Quick note", actions);

    ui!(arena, t =>
        Column(w_full, gap: 12.0, children: [
            first,
            second,
            load,
            github,
            note,
        ])
    )
}

fn action(app: &Notch, arena: &mut UiArena, t: &EayTheme, label: &str, kind: IconKind, msg: ToolMsg) -> NodeId {
    let c = &t.colors;
    let ink = app.prefs.theme_preset.palette().bottom;
    let on = app.tools.awake && msg == ToolMsg::ToggleAwake;
    let glyph = icon(arena, t, kind, 20.0, if on { ink } else { c.text });
    let text = text_medium(arena, label, if on { ink } else { c.text_secondary }, t.type_scale.caption);
    let node = div().col().items_center().justify_center().gap(8.0).grow(1.0).basis_0().h(68.0);
    let node = tile(app, arena, t, 20.0, node);
    // Filled in when on, like the round buttons of Control Center.
    let node = if on { node.bg(c.text) } else { node.hover_bg(c.hover) };
    node.press_scale(0.96)
        .on_click(Msg::Tool(msg))
        .accessible(Accessible::new(AccessRole::Button, label).selected(on))
        .children([glyph, text])
        .build(arena)
}

/// Processor and memory with a bar each, and the free space.
fn load(app: &Notch, arena: &mut UiArena, t: &EayTheme) -> NodeId {
    const BAR: u64 = 0xEA7_5000;
    let c = &t.colors;
    let load = app.tools.load;
    let bars = [("CPU", load.map(|l| l.cpu)), ("Memory", load.map(|l| l.memory))];
    let mut parts: Vec<NodeId> = bars
        .into_iter()
        .zip(0..)
        .map(|((label, percent), i)| {
            let value = percent.map_or("–".into(), |p| format!("{p}%"));
            let share = arena.animate_spring_with(BAR + i, f32::from(percent.unwrap_or(0)) / 100.0, Spring::SMOOTH).clamp(0.0, 1.0);
            let color = if share > 0.9 { Rgba::rgba8(255, 159, 10, 255) } else { app.prefs.accent.color() };
            let bar = bar(arena, color, c.border_strong, share);
            let name = text(arena, t, label, c.text_secondary);
            let number = text(arena, t, &value, c.text);
            div().row().grow(1.0).basis_0().items_center().gap(8.0).children([name, bar, number]).build(arena)
        })
        .collect();
    let free = load.map_or("–".into(), |l| format!("{} GB free", l.free_gb));
    parts.push(text(arena, t, &free, c.text));
    let row = div().row().w_full().items_center().gap(20.0).children(parts).build(arena);
    card(app, arena, t, row)
}

fn text(arena: &mut UiArena, t: &EayTheme, text: &str, color: Rgba) -> NodeId {
    let text = text_medium(arena, text, color, t.type_scale.caption);
    text_no_wrap(arena, text)
}

/// Thin capsule that is filled up to `share`.
fn bar(arena: &mut UiArena, color: Rgba, track: Rgba, share: f32) -> NodeId {
    let filled = div().h(4.0).rounded(2.0).grow(share).basis_0().bg(color).build(arena);
    let rest = div().h(4.0).grow(1.0 - share).basis_0().build(arena);
    div().row().grow(1.0).min_w(0.0).h(4.0).rounded(2.0).clip().bg(track).children([filled, rest]).build(arena)
}
