//! Tools tab: macOS quick actions and a scratchpad.

use crate::app::{FIELD_NOTE, Msg, Notch};
use crate::platform::system::QuickAction;
use crate::ui::controls::{field, icon, icon_button, tile};
use eayui_components::{IconKind, ui};
use eayui_core::{AccessRole, Accessible, EayTheme, NodeId, UiArena, div, text_medium};

pub fn view(app: &Notch, arena: &mut UiArena, t: &EayTheme) -> NodeId {
    let c = &t.colors;
    let ink = app.prefs.theme_preset.palette().bottom;
    let tiles = [
        ("Screenshot", IconKind::Camera, Msg::RunAction(QuickAction::Screenshot)),
        ("Terminal", IconKind::Terminal, Msg::RunAction(QuickAction::OpenTerminal)),
        ("Mute", IconKind::VolumeX, Msg::RunAction(QuickAction::ToggleMute)),
        ("Keep awake", IconKind::Coffee, Msg::ToggleAwake),
        ("Lock", IconKind::Lock, Msg::RunAction(QuickAction::LockScreen)),
    ]
    .map(|(label, kind, msg)| {
        let on = app.awake && msg == Msg::ToggleAwake;
        let glyph = icon(arena, t, kind, 20.0, if on { ink } else { c.text });
        let color = if on { ink } else { c.text_secondary };
        let text = text_medium(arena, label, color, t.type_scale.caption);
        let node = div()
            .col()
            .items_center()
            .justify_center()
            .gap(8.0)
            .grow(1.0)
            .basis_0()
            .h(72.0);
        let node = tile(app, arena, t, 22.0, node);
        // Filled in when on, like the round buttons of Control Center.
        let node = if on { node.bg(c.text) } else { node.hover_bg(c.hover) };
        node
            .press_scale(0.96)
            .on_click(msg)
            .accessible(Accessible::new(AccessRole::Button, label).selected(on))
            .children([glyph, text])
            .build(arena)
    });

    let paste = icon_button(arena, t, IconKind::Clipboard, "Paste into note", c.text_secondary, Msg::PasteToNote);
    let mut actions = vec![paste];
    if !app.note.is_empty() {
        let copy = Msg::CopyText(app.note.clone(), "Note copied".into());
        actions.push(icon_button(arena, t, IconKind::Check, "Copy note", c.text_secondary, copy));
        actions.push(icon_button(arena, t, IconKind::Trash2, "Clear note", c.text_secondary, Msg::ClearNote));
    }

    let note = field(app, arena, t, FIELD_NOTE, &app.note, "Quick note", actions);

    ui!(arena, t =>
        Column(w_full, gap: 12.0, children: [
            Row(w_full, gap: 10.0, children: [for tile in tiles { tile }]),
            note,
        ])
    )
}
