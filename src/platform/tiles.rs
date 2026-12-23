//! Separate pieces of Liquid Glass behind the blocks of the panel. Main thread only.

use super::window::{self, Glass};
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_app_kit::{NSGlassEffectView, NSView, NSWindowOrderingMode};
use objc2_foundation::{NSPoint, NSRect, NSSize};
use std::cell::{Cell, RefCell};

/// A rounded rectangle and the area it may show in, both `x, y, w, h` from the window's top left.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tile {
    pub rect: [f32; 4],
    pub clip: [f32; 4],
    pub radius: f32,
}

struct Pane {
    /// Cuts the glass off where the content scrolls out of view.
    clip: Retained<NSView>,
    glass: Retained<NSGlassEffectView>,
    shown: Option<Tile>,
}

thread_local! {
    static PANES: RefCell<Vec<Pane>> = const { RefCell::new(Vec::new()) };
    static GLASS: Cell<Option<Glass>> = const { Cell::new(None) };
}

/// Sets the material of every tile, now and later.
pub fn set_glass(glass: Option<Glass>) {
    GLASS.set(glass);
    if let Some(glass) = glass {
        PANES.with_borrow(|panes| panes.iter().for_each(|p| window::apply(&p.glass, glass)));
    }
}

/// Shows exactly `tiles`. Views are reused, because creating glass is slow.
pub fn set_tiles(tiles: &[Tile], opacity: f32) {
    let (Some(mtm), Some(win)) = (MainThreadMarker::new(), window::window()) else {
        return;
    };
    let Some(content) = win.contentView() else {
        return;
    };
    let Some(frame_view) = (unsafe { content.superview() }) else {
        return;
    };
    let tiles = if GLASS.get().is_some() { tiles } else { &[] };
    let height = frame_view.frame().size.height;
    PANES.with_borrow_mut(|panes| {
        while panes.len() < tiles.len() {
            let clip = NSView::new(mtm);
            clip.setWantsLayer(true);
            clip.setClipsToBounds(true);
            let glass = NSGlassEffectView::new(mtm);
            if let Some(look) = GLASS.get() {
                window::apply(&glass, look);
            }
            clip.addSubview(&glass);
            frame_view.addSubview_positioned_relativeTo(
                &clip,
                NSWindowOrderingMode::Below,
                Some(&content),
            );
            panes.push(Pane { clip, glass, shown: None });
        }
        for (i, pane) in panes.iter_mut().enumerate() {
            let tile = tiles.get(i).copied();
            if tile.is_some() {
                pane.clip.setAlphaValue(f64::from(opacity));
            }
            if pane.shown == tile {
                continue;
            }
            pane.shown = tile;
            pane.clip.setHidden(tile.is_none());
            let Some(tile) = tile else {
                continue;
            };
            let [x, y, w, h] = tile.rect.map(f64::from);
            let [cx, cy, cw, ch] = tile.clip.map(f64::from);
            let top = if frame_view.isFlipped() { cy } else { height - cy - ch };
            pane.clip.setFrame(NSRect::new(NSPoint::new(cx, top), NSSize::new(cw, ch)));
            pane.glass.setCornerRadius(f64::from(tile.radius));
            // The clip view is a plain view, so its origin is at the bottom left.
            pane.glass.setFrame(NSRect::new(NSPoint::new(x - cx, cy + ch - y - h), NSSize::new(w, h)));
        }
    });
}
