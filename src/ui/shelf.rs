//! Shelf tab: files to send, and what was copied recently.

use crate::app::{Msg, Notch, ShelfMsg};
use crate::core::shelf::{Clip, ClipEntry, file_name};
use crate::platform::share;
use crate::ui::controls::{card, group, icon, icon_button, pill, quiet, tile};
use eayui_components::{IconKind, ui};
use eayui_core::{
    AccessRole, Accessible, EayTheme, ImageFit, ImageId, NodeId, UiArena, div,
};
use std::path::Path;

const THUMB_IMAGES: u64 = 0xEA7_1000;

pub fn view(app: &Notch, arena: &mut UiArena, t: &EayTheme) -> NodeId {
    let files = files(app, arena, t);
    let clips = clips(app, arena, t);
    ui!(arena, t => Column(w_full, gap: 12.0, children: [files, clips]))
}

fn files(app: &Notch, arena: &mut UiArena, t: &EayTheme) -> NodeId {
    let c = &t.colors;
    let hovering = arena.files_hovering;
    let files = &app.shelf.files;
    let mut children = Vec::new();
    if files.is_empty() || hovering {
        let glyph = icon(arena, t, IconKind::Share, 18.0, if hovering { c.accent } else { c.text_secondary });
        let text = if hovering { "Drop to add" } else { share::HINT };
        let choose = quiet("Choose files", Msg::Shelf(ShelfMsg::ChooseFiles)).build(arena, t);
        children.push(ui!(arena, t =>
            Row(w_full, items_center, gap: 10.0, children: [
                glyph,
                Container(grow: 1.0, min_w: 0.0, child: Text(text, size: t.type_scale.small, color: c.text_secondary)),
                choose,
            ])
        ));
    } else {
        let chips: Vec<NodeId> = files.iter().map(|f| chip(arena, t, f)).collect();
        children.push(div().row().wrap().w_full().gap(8.0).children(chips).build(arena));
        let send = pill(share::LABEL, true, Msg::Shelf(ShelfMsg::Share)).build(arena, t);
        let copy = pill("Copy", false, Msg::Shelf(ShelfMsg::CopyFiles)).build(arena, t);
        let add = quiet("Add", Msg::Shelf(ShelfMsg::ChooseFiles)).build(arena, t);
        let clear = quiet("Clear", Msg::Shelf(ShelfMsg::ClearFiles)).build(arena, t);
        children.push(ui!(arena, t => Row(gap: 8.0, items_center, children: [send, copy, add, clear])));
    }
    let edge = if hovering { c.accent } else { c.border_strong };
    let node = div().col().w_full().shrink_0().p(12.0).gap(12.0);
    let node = tile(app, arena, t, 20.0, node);
    let node = if hovering { node.bg(c.accent.with_alpha(0.3)) } else { node };
    node.border_dashed(1.0, edge, 5.0, 4.0)
        .children(children)
        .build(arena)
}

fn chip(arena: &mut UiArena, t: &EayTheme, path: &Path) -> NodeId {
    let c = &t.colors;
    let name = file_name(path);
    let glyph = icon(arena, t, IconKind::File, 14.0, c.text_secondary);
    let remove = Msg::Shelf(ShelfMsg::RemoveFile(path.to_path_buf()));
    let remove = icon_button(arena, t, IconKind::Close, &format!("Remove {name}"), c.text_secondary, remove);
    ui!(arena, t =>
        Row(max_w: 240.0, h: 32.0, items_center, gap: 6.0, pl: 10.0, pr: 2.0, rounded: 16.0, bg: c.elevated, children: [
            glyph,
            Container(min_w: 0.0, shrink: 1.0, child: Text(name, size: t.type_scale.small, color: c.text, max_lines: 1)),
            remove,
        ])
    )
}

fn clips(app: &Notch, arena: &mut UiArena, t: &EayTheme) -> NodeId {
    let c = &t.colors;
    let on = app.prefs.clipboard_history;
    let action = if !on {
        Some(pill("Turn on", false, Msg::Shelf(ShelfMsg::ToggleHistory)).build(arena, t))
    } else if !app.shelf.clips.is_empty() {
        Some(quiet("Clear", Msg::Shelf(ShelfMsg::ClearClips)).build(arena, t))
    } else {
        None
    };
    let body = if app.shelf.clips.is_empty() {
        let text = if on { "Copy something and it shows up here." } else { "Clipboard history is off." };
        ui!(arena, t => Text(text, size: t.type_scale.small, color: c.text_secondary))
    } else {
        let rows = app.shelf.clips.iter().map(|e| clip_row(arena, t, e)).collect();
        group(app, arena, t, 4.0, rows)
    };
    let section = ui!(arena, t =>
        Column(w_full, shrink_0, gap: 6.0, children: [
            Row(w_full, min_h: 28.0, items_center, justify_between, children: [
                Text("Clipboard", size: t.type_scale.caption, color: c.text_muted),
                for a in action.into_iter() { a }
            ]),
            body,
        ])
    );
    card(app, arena, t, section)
}

/// A copied item. Clicking the row puts it back on the clipboard.
fn clip_row(arena: &mut UiArena, t: &EayTheme, entry: &ClipEntry) -> NodeId {
    let c = &t.colors;
    let (title, detail) = describe(&entry.clip);
    let mark = match &entry.clip {
        Clip::Text(_) => icon(arena, t, IconKind::FileText, 15.0, c.text_secondary),
        Clip::Files(_) => icon(arena, t, IconKind::File, 15.0, c.text_secondary),
        Clip::Image(p) => {
            let id = ImageId(THUMB_IMAGES + entry.id);
            arena.images.ensure_with(id, || p.thumb.clone());
            div().w(28.0).h(28.0).rounded(6.0).bg_image(id, ImageFit::Cover).build(arena)
        }
    };
    let mark = div().row().items_center().justify_center().w(28.0).h(28.0).shrink_0().child(mark).build(arena);
    let mut actions = Vec::new();
    if matches!(entry.clip, Clip::Files(_)) {
        let keep = Msg::Shelf(ShelfMsg::Keep(entry.id));
        actions.push(icon_button(arena, t, IconKind::Share, "Add to files", c.text_secondary, keep));
    }
    let forget = Msg::Shelf(ShelfMsg::Forget(entry.id));
    actions.push(icon_button(arena, t, IconKind::Close, "Remove from history", c.text_secondary, forget));
    let label = format!("Copy {title}");
    let text = ui!(arena, t =>
        Column(grow: 1.0, min_w: 0.0, gap: 1.0, children: [
            Text(title, size: t.type_scale.small, color: c.text, max_lines: 1),
            Text(detail, size: t.type_scale.caption, color: c.text_muted, max_lines: 1),
        ])
    );
    div()
        .row()
        .w_full()
        .shrink_0()
        .items_center()
        .gap(8.0)
        .px(6.0)
        .py(5.0)
        .rounded(12.0)
        .hover_bg(c.hover)
        .on_click(Msg::Shelf(ShelfMsg::Copy(entry.id)))
        .accessible(Accessible::new(AccessRole::Button, label))
        .children([mark, text])
        .children(actions)
        .build(arena)
}

/// Title and second line for a copied item.
fn describe(clip: &Clip) -> (String, String) {
    match clip {
        Clip::Text(text) => {
            let line = text.lines().find(|l| !l.trim().is_empty()).unwrap_or_default().trim();
            let lines = text.lines().count();
            let size = if lines > 1 { format!("{lines} lines") } else { format!("{} characters", text.chars().count()) };
            // The row shows one line, so do not shape a whole minified file for it.
            (line.chars().take(120).collect(), size)
        }
        Clip::Files(files) => {
            let name = files.first().map(|f| file_name(f)).unwrap_or_default();
            match files.len() {
                1 => (name, "File".into()),
                n => (format!("{name} and {} more", n - 1), format!("{n} files")),
            }
        }
        Clip::Image(p) => ("Image".into(), format!("{} × {}", p.width, p.height)),
    }
}
