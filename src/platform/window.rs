//! A fixed, click-through window over the macOS notch with Apple's Liquid Glass behind it.
//!
//! The window never resizes. The island moves inside it, so animating it costs no swapchain
//! rebuilds, and the native glass view follows the same shape. Main thread only, except
//! [`is_mouse_inside`].

use objc2::rc::Retained;
use objc2::runtime::AnyClass;
use objc2::MainThreadMarker;
use objc2_app_kit::{
    NSAppearance, NSAppearanceCustomization, NSAppearanceNameAqua, NSAppearanceNameDarkAqua,
    NSApplication, NSApplicationActivationPolicy, NSEvent, NSGlassEffectView,
    NSGlassEffectViewStyle, NSMainMenuWindowLevel, NSScreen, NSView, NSWindow,
    NSWindowCollectionBehavior, NSWindowOrderingMode,
};
use objc2_foundation::{NSPoint, NSRect, NSSize};
use std::cell::{Cell, OnceCell};
use std::sync::atomic::{AtomicU32, Ordering};

const WING: f32 = 72.0;
pub const PANEL_WIDTH: f32 = 640.0;
pub const PANEL_MAX_HEIGHT: f32 = 420.0;
/// Panel plus room for the spring to overshoot and for the shadow.
const CANVAS: (f32, f32) = (PANEL_WIDTH + 100.0, PANEL_MAX_HEIGHT + 60.0);

/// Island size and bottom corner radius, centred on the top edge of the window.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shape {
    pub w: f32,
    pub h: f32,
    pub radius: f32,
}

/// Look of the glass behind the island.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Glass {
    pub clear: bool,
    pub dark: bool,
}

/// Frames the glass waits before it grows. Metal shows a frame later than AppKit moves a view,
/// so without this the glass sticks out around the content while the island opens.
const GLASS_LAG: usize = 3;

thread_local! {
    static RECENT: Cell<[Shape; GLASS_LAG]> = const {
        Cell::new([Shape { w: 0.0, h: 0.0, radius: 0.0 }; GLASS_LAG])
    };
    static GLASS: OnceCell<Retained<NSGlassEffectView>> = const { OnceCell::new() };
}

/// Island rectangle in screen coordinates (`x, y, w, h` as `f32` bits) for the pointer thread.
static HIT: [AtomicU32; 4] = [const { AtomicU32::new(0) }; 4];

/// The first screen is the one with the menu bar.
fn screen() -> Option<Retained<NSScreen>> {
    NSScreen::screens(MainThreadMarker::new()?).firstObject()
}

/// Notch `(width, height)`, or a similar pill on screens without one.
pub fn notch() -> (f32, f32) {
    let Some(screen) = screen() else {
        return (190.0, 34.0);
    };
    let top = screen.safeAreaInsets().top;
    if top == 0.0 {
        return (190.0, 34.0);
    }
    let sides =
        screen.auxiliaryTopLeftArea().size.width + screen.auxiliaryTopRightArea().size.width;
    let width = (screen.frame().size.width - sides).max(160.0);
    (width as f32, top.max(34.0) as f32)
}

pub fn compact() -> Shape {
    let (w, h) = notch();
    Shape {
        w: w + 2.0 * WING,
        h,
        radius: 12.0,
    }
}

pub fn canvas() -> (f32, f32) {
    CANVAS
}

/// Whether this macOS has Liquid Glass (26 or newer).
pub fn has_glass() -> bool {
    AnyClass::get(c"NSGlassEffectView").is_some()
}

pub(super) fn window() -> Option<Retained<NSWindow>> {
    NSApplication::sharedApplication(MainThreadMarker::new()?)
        .windows()
        .firstObject()
}

/// Removes the Dock icon. Must run before the window is created: macOS never adds a window to
/// full-screen Spaces if its app still had a Dock icon at that moment.
pub fn hide_from_dock() {
    if let Some(mtm) = MainThreadMarker::new() {
        NSApplication::sharedApplication(mtm)
            .setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    }
}

/// One-time setup once the window exists: above the menu bar, on every Space.
pub fn attach() {
    let (Some(mtm), Some(win), Some(screen)) = (MainThreadMarker::new(), window(), screen()) else {
        return;
    };
    win.setLevel(NSMainMenuWindowLevel + 3);
    win.setCollectionBehavior(
        NSWindowCollectionBehavior::CanJoinAllSpaces
            | NSWindowCollectionBehavior::Stationary
            | NSWindowCollectionBehavior::FullScreenAuxiliary
            | NSWindowCollectionBehavior::IgnoresCycle,
    );
    // AppKit cannot track the shadow of a Metal layer, so it would outline the whole canvas.
    win.setHasShadow(false);
    win.setIgnoresMouseEvents(true);

    let s = screen.frame();
    let size = NSSize::new(f64::from(CANVAS.0), f64::from(CANVAS.1));
    let origin = NSPoint::new(
        s.origin.x + (s.size.width - size.width) / 2.0,
        s.origin.y + s.size.height - size.height,
    );
    win.setFrame_display(NSRect::new(origin, size), true);

    // The glass sits behind eayui's view, in the window frame view they share.
    let Some(content) = win.contentView() else {
        return;
    };
    if let (true, Some(frame_view)) = (has_glass(), unsafe { content.superview() }) {
        GLASS.with(|cell| {
            let glass = cell.get_or_init(|| NSGlassEffectView::new(mtm));
            frame_view.addSubview_positioned_relativeTo(
                glass,
                NSWindowOrderingMode::Below,
                Some(&content),
            );
        });
    }
}

/// Lets clicks outside the island reach the apps below.
pub fn set_click_through(on: bool) {
    if let Some(win) = window() {
        win.setIgnoresMouseEvents(on);
    }
}

/// Applies the glass material, or hides the glass for a solid island.
pub fn set_glass(glass: Option<Glass>) {
    GLASS.with(|cell| {
        let Some(view) = cell.get() else {
            return;
        };
        view.setHidden(glass.is_none());
        if let Some(glass) = glass {
            apply(view, glass);
        }
    });
}

/// Gives one glass view its material and appearance.
pub(super) fn apply(view: &NSGlassEffectView, g: Glass) {
    view.setStyle(if g.clear {
        NSGlassEffectViewStyle::Clear
    } else {
        NSGlassEffectViewStyle::Regular
    });
    // SAFETY: immutable constants exported by AppKit.
    let name = unsafe {
        if g.dark {
            NSAppearanceNameDarkAqua
        } else {
            NSAppearanceNameAqua
        }
    };
    view.setAppearance(NSAppearance::appearanceNamed(name).as_deref());
}

/// Smallest of the last few shapes: late when the island grows, on time when it shrinks.
fn glass_shape(shape: Shape) -> Shape {
    let mut recent = RECENT.get();
    recent.rotate_left(1);
    recent[GLASS_LAG - 1] = shape;
    RECENT.set(recent);
    lagged_shape()
}

/// The island as far as Metal has surely drawn it.
pub fn lagged_shape() -> Shape {
    let recent = RECENT.get();
    let min = |pick: fn(&Shape) -> f32| recent.iter().map(pick).fold(f32::INFINITY, f32::min);
    Shape { w: min(|s| s.w), h: min(|s| s.h), radius: recent[GLASS_LAG - 1].radius }
}

/// Moves the glass and the pointer area to `shape`. Called every frame while it animates.
pub fn set_shape(shape: Shape) {
    let Some(win) = window() else {
        return;
    };
    // wgpu marks its layer opaque whenever it configures the surface, which would hide the glass.
    if let Some(layers) = win
        .contentView()
        .and_then(|v| v.layer())
        .and_then(|l| unsafe { l.sublayers() })
    {
        for layer in layers.iter().filter(|l| l.isOpaque()) {
            layer.setOpaque(false);
        }
    }

    let frame = win.frame();
    let (w, h) = (f64::from(shape.w), f64::from(shape.h));
    let x = (frame.size.width - w) / 2.0;
    let glass = glass_shape(shape);
    GLASS.with(|cell| {
        if let Some(view) = cell.get() {
            let (w, h) = (f64::from(glass.w), f64::from(glass.h));
            let x = (frame.size.width - w) / 2.0;
            // The top corners are rounded too, so they go above the window where it clips them.
            let radius = f64::from(shape.radius);
            let flipped = unsafe { view.superview() }.is_some_and(|v: Retained<NSView>| v.isFlipped());
            let y = if flipped { -radius } else { frame.size.height - h };
            view.setCornerRadius(radius);
            view.setFrame(NSRect::new(NSPoint::new(x, y), NSSize::new(w, h + radius)));
        }
    });

    let hit = [
        frame.origin.x + x,
        frame.origin.y + frame.size.height - h,
        w,
        h,
    ];
    for (slot, value) in HIT.iter().zip(hit) {
        slot.store((value as f32).to_bits(), Ordering::Relaxed);
    }
}

/// Whether the pointer is within `margin` of the island. Safe to call from any thread.
pub fn is_mouse_inside(margin: f32) -> bool {
    let [x, y, w, _] = HIT.each_ref().map(|v| f32::from_bits(v.load(Ordering::Relaxed)));
    let p = NSEvent::mouseLocation();
    let (px, py) = (p.x as f32, p.y as f32);
    // No upper limit: above the island is only the screen edge.
    w > 0.0 && px >= x - margin && px <= x + w + margin && py >= y - margin
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glass_stays_inside_the_island_and_catches_up() {
        let at = |v: f32| Shape { w: v, h: v, radius: 12.0 };
        for v in [10.0, 40.0, 90.0, 100.0, 60.0, 20.0] {
            assert!(glass_shape(at(v)).w <= v);
        }
        for _ in 1..GLASS_LAG {
            glass_shape(at(50.0));
        }
        assert_eq!(glass_shape(at(50.0)), at(50.0));
    }
}
