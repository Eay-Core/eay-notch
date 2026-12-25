//! Shelf tab: a place to send files from, files to keep at hand, and what was copied recently.

use crate::app::{FIELD_SEARCH, Msg, Notch, PREVIEWS, SEND_ZONE, ShelfMsg};
use crate::core::shelf::{Clip, ClipEntry, Filter, ShelfFile, file_name, size};
use crate::platform::share;
use crate::ui::controls::{card, icon, pill, quiet, segments, tile};
use eayui_components::{ControlSize, IconKind, TextInput, ui};
use eayui_core::{AccessRole, Accessible, DragOut, EayTheme, GpuShape, ImageFit, ImageId, NodeId, Rgba, TextCut, UiArena, div, text_cut, text_medium};
use std::f32::consts::{PI, TAU};

const COLUMNS: usize = 3;
const CARD: f32 = 88.0;
/// From this many copied items on there is a search.
const MANY: usize = 4;
const BLACK: Rgba = Rgba::rgba8(0, 0, 0, 255);
const WHITE: Rgba = Rgba::rgba8(255, 255, 255, 255);

pub fn view(app: &Notch, arena: &mut UiArena, t: &EayTheme) -> NodeId {
    let send = send(app, arena, t);
    let files = files(app, arena, t);
    let clips = clips(app, arena, t);
    ui!(arena, t =>
        Column(w_full, gap: 12.0, children: [
            Row(w_full, shrink_0, gap: 12.0, children: [send, files]),
            clips,
        ])
    )
}

/// Sends what is dropped on it, or on a click what is on the shelf.
fn send(app: &Notch, arena: &mut UiArena, t: &EayTheme) -> NodeId {
    let c = &t.colors;
    let over = arena.files_over(SEND_ZONE);
    let count = app.shelf.files.len();
    let hint = match count {
        _ if over => "Let go to send".into(),
        0 => "Drop to send".into(),
        1 => "Send this file".into(),
        n => format!("Send these {n} files"),
    };
    let color = if over || count > 0 { c.accent } else { c.text_secondary };
    let waves = waves(arena, 44.0, color);
    let node = div().col().w(150.0).shrink_0().min_h(124.0).items_center().justify_center().gap(8.0).p(12.0);
    let node = tile(app, arena, t, 20.0, node);
    let node = if over { node.bg(c.accent.with_alpha(0.3)) } else { node };
    let name = share::LABEL;
    let text = ui!(arena, t =>
        Column(items_center, gap: 1.0, children: [
            Text(name, size: t.type_scale.small, weight: SemiBold, color: c.text, no_wrap),
            Text(hint, size: t.type_scale.caption, color: c.text_secondary, no_wrap),
        ])
    );
    let click = Msg::Shelf(if count > 0 { ShelfMsg::Share } else { ShelfMsg::ChooseFiles });
    let node = node
        .border(1.0, if over { c.accent } else { c.border })
        .hover_bg(c.hover)
        .press_scale(0.98)
        .on_click(click)
        .accessible(Accessible::new(AccessRole::Button, name))
        .children([waves, text])
        .build(arena);
    arena.file_zone(SEND_ZONE, node);
    node
}

/// Rings that open downwards around a point, like a signal.
fn waves(arena: &mut UiArena, size: f32, color: Rgba) -> NodeId {
    let mut layers: Vec<NodeId> = [1.0_f32, 0.68, 0.38]
        .map(|share| {
            let wide = size * share;
            let inset = (size - wide) / 2.0;
            let shape = GpuShape::Arc { inner_ratio: 1.0 - 0.1 / share, start_rad: PI * 0.78, sweep_rad: TAU * 0.72, gap_px: 0.0, rounded_caps: true };
            div().absolute().inset(Some(inset), None, None, Some(inset)).w(wide).h(wide).bg(color).gpu_shape(shape).build(arena)
        })
        .into();
    let dot = size * 0.13;
    let inset = (size - dot) / 2.0;
    layers.push(div().absolute().inset(Some(inset), None, None, Some(inset)).w(dot).h(dot).rounded(dot / 2.0).bg(color).build(arena));
    div().w(size).h(size).shrink_0().children(layers).build(arena)
}

fn files(app: &Notch, arena: &mut UiArena, t: &EayTheme) -> NodeId {
    let c = &t.colors;
    let hovering = arena.files_hovering && !arena.files_over(SEND_ZONE);
    let files = &app.shelf.files;
    let mut children = Vec::new();
    if files.is_empty() {
        let title = if hovering { "Let go to keep it here" } else { "Keep files at hand" };
        let choose = pill("Choose files", false, Msg::Shelf(ShelfMsg::ChooseFiles)).build(arena, t);
        children.push(ui!(arena, t =>
            Column(w_full, grow: 1.0, items_center, justify_center, gap: 8.0, children: [
                Column(items_center, gap: 1.0, children: [
                    Text(title, size: t.type_scale.small, weight: SemiBold, color: c.text),
                    Text("Drop them here, and drag them out where you need them", size: t.type_scale.caption, color: c.text_secondary),
                ]),
                choose,
            ])
        ));
    } else {
        let cards: Vec<NodeId> = files.iter().map(|f| file(arena, t, f)).collect();
        children.push(div().row().wrap().w_full().gap(8.0).children(cards).build(arena));
        let copy = pill("Copy", false, Msg::Shelf(ShelfMsg::CopyFiles)).build(arena, t);
        let add = quiet("Add", Msg::Shelf(ShelfMsg::ChooseFiles)).build(arena, t);
        let clear = quiet("Clear", Msg::Shelf(ShelfMsg::ClearFiles)).build(arena, t);
        children.push(ui!(arena, t => Row(gap: 8.0, items_center, children: [copy, add, clear])));
    }
    let node = div().col().grow(1.0).min_w(0.0).min_h(124.0).p(12.0).gap(10.0);
    let node = tile(app, arena, t, 20.0, node);
    let node = if hovering { node.bg(c.accent.with_alpha(0.3)) } else { node };
    node.border_dashed(1.0, if hovering { c.accent } else { c.border_strong }, 5.0, 4.0).children(children).build(arena)
}

/// A file with its picture and size. It can be dragged into another app.
fn file(arena: &mut UiArena, t: &EayTheme, f: &ShelfFile) -> NodeId {
    let c = &t.colors;
    let name = file_name(&f.path);
    let info = f.info.as_deref();
    let mark = match info.and_then(|i| i.thumb.as_ref()) {
        Some(thumb) => {
            let id = ImageId(PREVIEWS + f.id);
            arena.images.ensure_with(id, || thumb.clone());
            div().w(32.0).h(32.0).shrink_0().rounded(7.0).bg_image(id, ImageFit::Cover).build(arena)
        }
        None => {
            let kind = if info.is_some_and(|i| i.folder) { IconKind::Folder } else { IconKind::File };
            let glyph = icon(arena, t, kind, 17.0, c.text_secondary);
            div().row().items_center().justify_center().w(32.0).h(32.0).shrink_0().rounded(7.0).bg(c.surface).child(glyph).build(arena)
        }
    };
    let detail = match info {
        None => String::new(),
        Some(i) if i.folder => "Folder".into(),
        Some(i) => i.size.map_or_else(|| "Not there any more".into(), size),
    };
    let remove = small_button(arena, t, IconKind::Close, &format!("Remove {name}"), c.text_secondary, Msg::Shelf(ShelfMsg::RemoveFile(f.id)));
    let node = ui!(arena, t =>
        Row(w: 200.0, items_center, gap: 8.0, p: 6.0, rounded: 12.0, bg: c.elevated, children: [
            mark,
            Column(grow: 1.0, min_w: 0.0, children: [
                Text(name, size: t.type_scale.small, color: c.text, max_lines: 1),
                Text(detail, size: t.type_scale.caption, color: c.text_secondary, no_wrap),
            ]),
            remove,
        ])
    );
    arena.drag_out(node, Msg::Shelf(ShelfMsg::DragOut), DragOut::files([f.path.clone()]));
    node
}

fn clips(app: &Notch, arena: &mut UiArena, t: &EayTheme) -> NodeId {
    let c = &t.colors;
    let on = app.prefs.clipboard_history;
    let shelf = &app.shelf;
    let mut head = vec![ui!(arena, t => Text("Clipboard", size: t.type_scale.small, weight: SemiBold, color: c.text, no_wrap))];
    if !on {
        head.push(pill("Turn on", false, Msg::Shelf(ShelfMsg::ToggleHistory)).build(arena, t));
    } else if !shelf.clips.is_empty() {
        if shelf.clips.len() >= MANY {
            head.push(segments(arena, t, 13, &Filter::ALL, shelf.filter, |f| f.label().into(), |f| Msg::Shelf(ShelfMsg::Filter(f))));
            let search = TextInput::new(shelf.query.as_str()).placeholder("Search").field_id(FIELD_SEARCH);
            head.push(search.size(ControlSize::Sm).width(104.0).build(arena, t));
        }
        head.push(quiet("Clear", Msg::Shelf(ShelfMsg::ClearClips)).build(arena, t));
    }
    let found = shelf.found();
    let body = if found.is_empty() {
        let text = match (on, shelf.clips.is_empty()) {
            (false, _) => "Clipboard history is off.",
            (true, true) => "Copy something and it shows up here.",
            (true, false) => "Nothing like that was copied.",
        };
        ui!(arena, t => Text(text, size: t.type_scale.small, color: c.text_secondary))
    } else {
        let rows: Vec<NodeId> = found
            .chunks(COLUMNS)
            .map(|row| {
                let mut cards: Vec<NodeId> = row.iter().map(|e| clip(arena, t, e)).collect();
                cards.resize_with(COLUMNS, || div().grow(1.0).basis_0().build(arena));
                div().row().w_full().shrink_0().gap(8.0).children(cards).build(arena)
            })
            .collect();
        div().col().w_full().gap(8.0).children(rows).build(arena)
    };
    let head = div().row().w_full().min_h(30.0).items_center().justify_between().gap(8.0).children(head).build(arena);
    let section = div().col().w_full().shrink_0().gap(8.0).children([head, body]).build(arena);
    card(app, arena, t, section)
}

/// A copied item. A click puts it back on the clipboard, and it can be dragged into another app.
fn clip(arena: &mut UiArena, t: &EayTheme, entry: &ClipEntry) -> NodeId {
    let c = &t.colors;
    let mut card = div()
        .col()
        .grow(1.0)
        .basis_0()
        .min_w(0.0)
        .h(CARD)
        .p(10.0)
        .justify_between()
        .rounded(14.0)
        .clip()
        .bg(c.surface)
        .border(1.0, if entry.pinned { c.accent } else { c.border });
    // Pictures and colours fill the card, so what is on them needs a colour of its own.
    let mut ink = (c.text, c.text_secondary);
    let (title, detail, lines) = match &entry.clip {
        Clip::Image(p) => {
            let id = ImageId(PREVIEWS + entry.id);
            arena.images.ensure_with(id, || p.thumb.clone());
            let shade = div().absolute().inset_all(0.0).bg_linear(180.0, BLACK.with_alpha(0.25), BLACK.with_alpha(0.65)).build(arena);
            card = card.bg_image(id, ImageFit::Cover).child(shade);
            ink = (WHITE, WHITE);
            ("Image".into(), format!("{} × {}", p.width, p.height), 1)
        }
        Clip::Files(files) => {
            let name = files.first().map(|f| file_name(f)).unwrap_or_default();
            match files.len() {
                1 => (name, "File".into(), 2),
                n => (format!("{name} and {} more", n - 1), format!("{n} files"), 2),
            }
        }
        Clip::Text(text) => {
            // The card shows three lines, so do not shape a whole minified file for it.
            let short: String = text.trim().chars().take(160).collect();
            if let Some([r, g, b]) = entry.clip.colour() {
                card = card.bg(Rgba::rgba8(r, g, b, 255));
                let light = f32::from(r) * 0.3 + f32::from(g) * 0.59 + f32::from(b) * 0.11 > 140.0;
                let paint = if light { BLACK } else { WHITE };
                ink = (paint, paint);
                (short, "Colour".into(), 1)
            } else if let Some(host) = entry.clip.link() {
                (host.into(), "Link".into(), 1)
            } else {
                let count = text.lines().count();
                (short, if count > 1 { format!("{count} lines") } else { format!("{} characters", text.chars().count()) }, 2)
            }
        }
    };
    let label = format!("Copy {}", title.lines().next().unwrap_or_default());
    let button = |arena: &mut UiArena, kind, label: &str, color, msg| small_button(arena, t, kind, label, color, Msg::Shelf(msg));
    let mut actions = Vec::new();
    if entry.clip.link().is_some()
        && let Clip::Text(url) = &entry.clip
    {
        actions.push(button(arena, IconKind::Globe, "Open link", ink.1, ShelfMsg::OpenLink(url.clone())));
    }
    if matches!(entry.clip, Clip::Files(_)) {
        actions.push(button(arena, IconKind::Inbox, "Add to files", ink.1, ShelfMsg::Keep(entry.id)));
    }
    let (pin, color) = if entry.pinned { ("Unpin", c.accent) } else { ("Pin", ink.1) };
    actions.push(button(arena, IconKind::Pin, pin, color, ShelfMsg::Pin(entry.id)));
    actions.push(button(arena, IconKind::Close, "Remove from history", ink.1, ShelfMsg::Forget(entry.id)));
    let actions = div().row().shrink_0().children(actions).build(arena);
    let detail = text_medium(arena, detail, ink.1, 11.0);
    let detail = text_cut(arena, detail, TextCut::End);
    let detail = div().grow(1.0).min_w(0.0).child(detail).build(arena);
    let foot = div().row().w_full().h(20.0).items_center().gap(4.0).children([detail, actions]).build(arena);
    let title = ui!(arena, t => Text(title, size: t.type_scale.small, color: ink.0, max_lines: lines));
    let node = card
        .press_scale(0.98)
        .hover_lift(1.0)
        .on_click(Msg::Shelf(ShelfMsg::Copy(entry.id)))
        .accessible(Accessible::new(AccessRole::Button, label))
        .children([title, foot])
        .build(arena);
    let content = match &entry.clip {
        Clip::Text(text) => DragOut::default().text(text.as_str()),
        Clip::Files(files) => DragOut::files(files.iter().cloned()),
        Clip::Image(_) => DragOut::default(),
    };
    arena.drag_out(node, Msg::Shelf(ShelfMsg::DragOut), content);
    node
}

fn small_button(arena: &mut UiArena, t: &EayTheme, kind: IconKind, label: &str, color: Rgba, msg: Msg) -> NodeId {
    let glyph = icon(arena, t, kind, 13.0, color);
    div()
        .row()
        .items_center()
        .justify_center()
        .w(22.0)
        .h(22.0)
        .shrink_0()
        .rounded(11.0)
        .hover_bg(t.colors.hover)
        .press_scale(0.9)
        .on_click(msg)
        .accessible(Accessible::new(AccessRole::Button, label))
        .child(glyph)
        .build(arena)
}
