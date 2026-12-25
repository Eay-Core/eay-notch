//! A fixed, always-on-top window at the top of the main screen, cut to the shape of the island.
//!
//! The window never resizes. A window region lets clicks around the island reach the apps below. It
//! also hides that area where the window cannot be transparent, without Direct3D 12.

use super::wide;
use crate::platform::{CANVAS, Glass, PILL, SETTINGS_TITLE, Shape, push_shape};
use std::cell::Cell;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicIsize, Ordering};
use windows::Win32::Foundation::{BOOL, HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};
use windows::Win32::Graphics::Gdi::{
    CreateRoundRectRgn, GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromPoint,
    SetWindowRgn,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Shell::{
    QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN, SHQueryUserNotificationState,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumThreadWindows, FindWindowW, GWL_EXSTYLE, GetClassNameW, GetCursorPos, GetForegroundWindow, GetWindowLongPtrW,
    GetWindowRect, HWND_BOTTOM, HWND_TOPMOST, ICON_BIG, ICON_SMALL, LoadIconW, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SendMessageW,
    SetForegroundWindow, SetWindowLongPtrW, SetWindowPos, WM_SETICON, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
};
use windows::core::PCWSTR;

/// winit's window class. Its hidden helper windows have other names.
const CLASS: &str = "Window Class";

static WINDOW: AtomicIsize = AtomicIsize::new(0);
/// The window that was in front when the notch took the keyboard.
static BEFORE: AtomicIsize = AtomicIsize::new(0);
/// Behind everything, because another app fills the screen.
static YIELDED: AtomicBool = AtomicBool::new(false);
/// Island rectangle on the screen (`left, top, right, bottom` in pixels) for the pointer thread.
static HIT: [AtomicI32; 4] = [const { AtomicI32::new(0) }; 4];

thread_local! {
    static REGION: Cell<Option<[i32; 5]>> = const { Cell::new(None) };
}

pub fn has_notch() -> bool {
    false
}

#[cfg(test)]
pub fn notch_width() -> f32 {
    PILL.w
}

pub fn compact() -> Shape {
    PILL
}

/// eayui blurs what is behind a node.
pub const EAYUI_GLASS: bool = true;
pub const GLASS_NAME: &str = "Glass";
/// The title bar is not part of the content.
pub const TITLE_BAR: f32 = 0.0;
/// The top edge touches the title bar, and Windows rounds the bottom itself.
pub const CORNER: f32 = 0.0;

/// Windows 10 cannot blur behind a part of a window.
pub fn has_glass() -> bool {
    static NEW: OnceLock<bool> = OnceLock::new();
    *NEW.get_or_init(|| build().is_some_and(|b| b >= 22000))
}

fn build() -> Option<u32> {
    let (key, name) = (wide(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion"), wide("CurrentBuildNumber"));
    let mut data = [0_u16; 16];
    let mut len = size_of_val(&data) as u32;
    // SAFETY: `len` is the size of `data` in bytes, and both strings are null-terminated.
    unsafe {
        let (key, name) = (PCWSTR(key.as_ptr()), PCWSTR(name.as_ptr()));
        RegGetValueW(HKEY_LOCAL_MACHINE, key, name, RRF_RT_REG_SZ, None, Some(data.as_mut_ptr().cast()), Some(&mut len))
    }
    .ok()
    .ok()?;
    String::from_utf16_lossy(&data).trim_end_matches('\0').parse().ok()
}

pub fn set_glass(_glass: Option<Glass>) {}

/// `attach` does this on Windows, once the window exists.
pub fn hide_from_dock() {}

/// The window region already lets clicks through.
pub fn set_click_through(_on: bool) {}

pub(super) fn window() -> Option<HWND> {
    let raw = WINDOW.load(Ordering::Relaxed);
    (raw != 0).then_some(HWND(raw as *mut _))
}

unsafe extern "system" fn keep_ours(hwnd: HWND, _: LPARAM) -> BOOL {
    let mut name = [0; 32];
    // SAFETY: `hwnd` is the live window being enumerated, and the buffer carries its length.
    let len = unsafe { GetClassNameW(hwnd, &mut name) } as usize;
    let ours = String::from_utf16_lossy(&name[..len]) == CLASS;
    if ours {
        WINDOW.store(hwnd.0 as isize, Ordering::Relaxed);
    }
    (!ours).into()
}

/// One-time setup once the window exists: no taskbar button, above other windows.
pub fn attach() {
    // SAFETY: plain calls on this thread's own windows.
    unsafe {
        let _ = EnumThreadWindows(GetCurrentThreadId(), Some(keep_ours), LPARAM(0));
        let Some(win) = window() else {
            return;
        };
        let style = GetWindowLongPtrW(win, GWL_EXSTYLE);
        let style = style & !(WS_EX_APPWINDOW.0 as isize) | WS_EX_TOOLWINDOW.0 as isize;
        SetWindowLongPtrW(win, GWL_EXSTYLE, style);
    }
    keep_in_place();
}

/// Size, place and layer of the window. Called about once a second, off the main thread too:
/// screens change, and a full-screen app must not have the notch over it.
pub fn keep_in_place() {
    let Some(win) = window() else {
        return;
    };
    // SAFETY: plain calls that only write to the locals passed to them.
    unsafe {
        let mut monitor = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let main = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
        let mut now = RECT::default();
        if !GetMonitorInfoW(main, &mut monitor).as_bool() || GetWindowRect(win, &mut now).is_err() {
            return;
        }
        let s = monitor.rcMonitor;
        let scale = scale(win);
        let (w, h) = ((CANVAS.0 * scale).round() as i32, (CANVAS.1 * scale).round() as i32);
        let x = s.left + (s.right - s.left - w) / 2;
        let wanted = RECT { left: x, top: s.top, right: x + w, bottom: s.top + h };

        let full = SHQueryUserNotificationState()
            .is_ok_and(|q| [QUNS_BUSY, QUNS_RUNNING_D3D_FULL_SCREEN, QUNS_PRESENTATION_MODE].contains(&q));
        let moved = YIELDED.swap(full, Ordering::Relaxed) != full;
        // Other always-on-top windows can cover the notch, so claim the top again every time.
        if moved || !full || now != wanted {
            let layer = if full { HWND_BOTTOM } else { HWND_TOPMOST };
            let _ = SetWindowPos(win, layer, x, s.top, w, h, SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS);
        }
    }
}

fn scale(win: HWND) -> f32 {
    // SAFETY: only reads a property of the window.
    unsafe { GetDpiForWindow(win) }.max(96) as f32 / 96.0
}

/// Brings the settings window forward with a title bar that fits the theme.
pub fn raise_settings(dark: bool) {
    let (class, title) = (wide(CLASS), wide(SETTINGS_TITLE));
    let dark = BOOL::from(dark);
    // SAFETY: both strings are null-terminated, and the attribute is read during the call.
    unsafe {
        if let Ok(win) = FindWindowW(PCWSTR(class.as_ptr()), PCWSTR(title.as_ptr())) {
            let _ = DwmSetWindowAttribute(win, DWMWA_USE_IMMERSIVE_DARK_MODE, (&raw const dark).cast(), size_of::<BOOL>() as u32);
            // The icon of the .exe, which `winresource` gives the number 1. winit sets none.
            if let Ok(icon) = GetModuleHandleW(None).and_then(|exe| LoadIconW(exe, PCWSTR(std::ptr::without_provenance(1)))) {
                for size in [ICON_SMALL, ICON_BIG] {
                    SendMessageW(win, WM_SETICON, WPARAM(size as usize), LPARAM(icon.0 as isize));
                }
            }
            let _ = SetForegroundWindow(win);
        }
    }
}

/// Brings the notch forward, so that typing goes to it.
pub fn focus() {
    if let Some(win) = window() {
        // SAFETY: `win` is this app's live window.
        unsafe {
            BEFORE.store(GetForegroundWindow().0 as isize, Ordering::Relaxed);
            let _ = SetForegroundWindow(win);
        }
    }
}

/// Lets the user type on in the app that was in front before [`focus`].
pub fn give_back_focus() {
    let before = HWND(BEFORE.swap(0, Ordering::Relaxed) as *mut _);
    // SAFETY: Windows ignores the handle if that window is gone.
    let _ = unsafe { SetForegroundWindow(before) };
}

/// Cuts the window to `shape` and moves the pointer area. Called every frame while it animates.
pub fn set_shape(shape: Shape) {
    let drawn = push_shape(shape);
    let Some(win) = window() else {
        return;
    };
    let mut frame = RECT::default();
    // SAFETY: only writes to `frame`.
    if unsafe { GetWindowRect(win, &mut frame) }.is_err() {
        return;
    }
    let width = frame.right - frame.left;
    let px = |v: f32| (v * scale(win)).round() as i32;

    let (w, h, r) = (px(drawn.w), px(drawn.h), px(drawn.radius));
    let x = (width - w) / 2;
    // The top corners are rounded too, so they go above the window. The far edges are exclusive.
    let region = [x, -r, x + w + 1, h + 1, 2 * r];
    if REGION.replace(Some(region)) != Some(region) {
        let [left, top, right, bottom, d] = region;
        // SAFETY: Windows owns the new region from here on.
        unsafe { SetWindowRgn(win, CreateRoundRectRgn(left, top, right, bottom, d, d), true) };
    }

    let (w, h) = (px(shape.w), px(shape.h));
    let left = frame.left + (width - w) / 2;
    for (slot, value) in HIT.iter().zip([left, frame.top, left + w, frame.top + h]) {
        slot.store(value, Ordering::Relaxed);
    }
}

/// Whether the pointer is within `margin` of the island. Safe to call from any thread.
pub fn is_mouse_inside(margin: f32) -> bool {
    let [left, top, right, bottom] = HIT.each_ref().map(|v| v.load(Ordering::Relaxed));
    let mut p = POINT::default();
    // SAFETY: only writes to `p`.
    if right == left || YIELDED.load(Ordering::Relaxed) || unsafe { GetCursorPos(&mut p) }.is_err() {
        return false;
    }
    let m = margin as i32;
    (left - m..=right + m).contains(&p.x) && (top - m..=bottom + m).contains(&p.y)
}
