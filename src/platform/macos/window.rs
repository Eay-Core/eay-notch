//! A fixed, click-through window over the macOS notch with Apple's Liquid Glass behind it.
//!
//! The window never resizes. The island moves inside it, so animating it costs no swapchain
//! rebuilds, and the native glass view follows the same shape. Main thread only, except
//! [`is_mouse_inside`].

use crate::platform::{CANVAS, Glass, PILL, SETTINGS_TITLE, Shape, push_shape};
use objc2::rc::Retained;
use objc2::runtime::AnyClass;
use objc2::MainThreadMarker;
use objc2_app_kit::{
    NSAppearance, NSAppearanceCustomization, NSAppearanceNameAqua, NSAppearanceNameDarkAqua,
    NSApplication, NSApplicationActivationOptions, NSApplicationActivationPolicy, NSEvent, NSGlassEffectView,
    NSGlassEffectViewStyle, NSMainMenuWindowLevel, NSRunningApplication, NSScreen, NSView, NSWindow,
    NSWindowCollectionBehavior, NSWindowOrderingMode, NSWindowStyleMask, NSWindowTitleVisibility, NSWorkspace,
};
use objc2_foundation::{NSPoint, NSRect, NSSize};
use std::cell::{Cell, OnceCell};
use std::sync::atomic::{AtomicU32, Ordering};

/// Room for the status on each side of the camera housing.
const WING: f32 = 72.0;

thread_local! {
    static BEFORE: Cell<Option<Retained<NSRunningApplication>>> = const { Cell::new(None) };
    static WINDOW: OnceCell<Retained<NSWindow>> = const { OnceCell::new() };
    static GLASS: OnceCell<Retained<NSGlassEffectView>> = const { OnceCell::new() };
}

/// Island rectangle in screen coordinates (`x, y, w, h` as `f32` bits) for the pointer thread.
static HIT: [AtomicU32; 4] = [const { AtomicU32::new(0) }; 4];

/// The first screen is the one with the menu bar.
fn screen() -> Option<Retained<NSScreen>> {
    NSScreen::screens(MainThreadMarker::new()?).firstObject()
}

/// Camera housing `(width, height)`, if this screen has one.
fn housing() -> Option<(f32, f32)> {
    let screen = screen()?;
    let top = screen.safeAreaInsets().top;
    if top == 0.0 {
        return None;
    }
    let sides =
        screen.auxiliaryTopLeftArea().size.width + screen.auxiliaryTopRightArea().size.width;
    let width = (screen.frame().size.width - sides).max(160.0);
    Some((width as f32, top.max(34.0) as f32))
}

/// Whether the closed island surrounds a camera housing.
pub fn has_notch() -> bool {
    housing().is_some()
}

/// Width of what the open panel's header must keep clear of.
#[cfg(test)]
pub fn notch_width() -> f32 {
    housing().map_or(PILL.w, |(w, _)| w)
}

pub fn compact() -> Shape {
    housing().map_or(PILL, |(w, h)| Shape { w: w + 2.0 * WING, h, radius: 12.0 })
}

/// The glass is a view behind eayui's, see [`set_glass`].
pub const EAYUI_GLASS: bool = false;
pub const GLASS_NAME: &str = "Liquid Glass";

/// Whether this macOS has Liquid Glass (26 or newer).
pub fn has_glass() -> bool {
    AnyClass::get(c"NSGlassEffectView").is_some()
}

/// Height of the title bar, which lies over the content of the settings window.
pub const TITLE_BAR: f32 = 32.0;
/// Corner radius of the settings window, so that the edge of its glass follows it.
pub const CORNER: f32 = 16.0;

/// The notch. The settings window comes later, so the first window is remembered.
pub(super) fn window() -> Option<Retained<NSWindow>> {
    let first = NSApplication::sharedApplication(MainThreadMarker::new()?).windows().firstObject()?;
    Some(WINDOW.with(|w| w.get_or_init(|| first).clone()))
}

/// Brings the settings window forward, with its content and glass up to the top edge.
pub fn raise_settings(dark: bool) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let app = NSApplication::sharedApplication(mtm);
    if let Some(win) = app.windows().iter().find(|w| w.title().to_string() == SETTINGS_TITLE) {
        win.setAppearance(appearance(dark).as_deref());
        if !win.titlebarAppearsTransparent() {
            win.setTitlebarAppearsTransparent(true);
            win.setTitleVisibility(NSWindowTitleVisibility::Hidden);
            win.setStyleMask(win.styleMask() | NSWindowStyleMask::FullSizeContentView);
            // A new style takes the keyboard away from the content.
            win.makeFirstResponder(win.contentView().as_deref().map(|v| &**v));
        }
        #[allow(deprecated)]
        app.activateIgnoringOtherApps(true);
        win.makeKeyAndOrderFront(None);
        if let Some(view) = win.contentView() {
            super::layers::free_when_closed(&view);
        }
    }
}

fn appearance(dark: bool) -> Option<Retained<NSAppearance>> {
    // SAFETY: immutable constants exported by AppKit.
    NSAppearance::appearanceNamed(unsafe { if dark { NSAppearanceNameDarkAqua } else { NSAppearanceNameAqua } })
}

/// Removes the Dock icon. Must run before the window is created: macOS never adds a window to
/// full-screen Spaces if its app still had a Dock icon at that moment.
pub fn hide_from_dock() {
    if let Some(mtm) = MainThreadMarker::new() {
        NSApplication::sharedApplication(mtm)
            .setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    }
}

/// Brings the notch forward, so that typing goes to it.
pub fn focus() {
    BEFORE.set(NSWorkspace::sharedWorkspace().frontmostApplication());
    if let (Some(mtm), Some(win)) = (MainThreadMarker::new(), window()) {
        #[allow(deprecated)]
        NSApplication::sharedApplication(mtm).activateIgnoringOtherApps(true);
        win.makeKeyAndOrderFront(None);
    }
}

/// Lets the user type on in the app that was in front before [`focus`].
pub fn give_back_focus() {
    if let Some(app) = BEFORE.take() {
        app.activateWithOptions(NSApplicationActivationOptions::empty());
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

/// Full-screen apps on a Mac have their own Space, so there is nothing to look after.
pub fn keep_in_place() {}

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
    view.setAppearance(appearance(g.dark).as_deref());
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
    let glass = push_shape(shape);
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
