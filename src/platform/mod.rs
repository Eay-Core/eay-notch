//! Operating system integration. `macos` and `windows` offer the same functions; what they share
//! is here.

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::*;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::*;

pub mod gateway;
pub mod github;
pub mod hotkey;
pub mod music;
pub mod update;

use std::cell::Cell;

/// What to call the computer.
pub const DEVICE: &str = if cfg!(windows) { "PC" } else { "Mac" };

pub const PANEL_WIDTH: f32 = 640.0;
pub const PANEL_MAX_HEIGHT: f32 = 420.0;
/// Panel plus room for the spring to overshoot and for the shadow.
pub const CANVAS: (f32, f32) = (PANEL_WIDTH + 100.0, PANEL_MAX_HEIGHT + 60.0);
/// Of the settings window. Its width must differ from the notch window, see `is_settings_frame`.
pub const SETTINGS_SIZE: (f32, f32) = (700.0, 560.0);
pub const SETTINGS_TITLE: &str = "eay-notch Settings";
/// Closed island on a screen without a camera housing.
pub const PILL: Shape = Shape { w: 190.0, h: 34.0, radius: 12.0 };
/// What stays visible of an idle island that tucks itself away.
pub const HANDLE: Shape = Shape { w: 96.0, h: 5.0, radius: 2.5 };

/// Island size and bottom corner radius, centred on the top edge of the window.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shape {
    pub w: f32,
    pub h: f32,
    pub radius: f32,
}

/// Look of the glass behind the island.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(windows, allow(dead_code))] // eayui draws the glass there.
pub struct Glass {
    pub clear: bool,
    pub dark: bool,
}

/// A rounded rectangle and the area it may show in, both `x, y, w, h` from the window's top left.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tile {
    pub rect: [f32; 4],
    pub clip: [f32; 4],
    pub radius: f32,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct BatteryInfo {
    pub percent: u8,
    pub charging: bool,
}

/// Quick actions exposed in the Tools tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum QuickAction {
    Screenshot,
    OpenTerminal,
    ToggleMute,
    LockScreen,
    DarkMode,
}

/// How busy the computer is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Load {
    /// Percent.
    pub cpu: u8,
    /// Percent.
    pub memory: u8,
    pub free_gb: u32,
}

/// Frames the window outline waits before it grows. The GPU shows a frame later than the system
/// moves a view or a region, so without this the outline sticks out while the island opens.
const LAG: usize = 3;

thread_local! {
    static RECENT: Cell<[Shape; LAG]> = const {
        Cell::new([Shape { w: 0.0, h: 0.0, radius: 0.0 }; LAG])
    };
}

/// Smallest of the last few shapes: late when the island grows, on time when it shrinks.
fn push_shape(shape: Shape) -> Shape {
    let mut recent = RECENT.get();
    recent.rotate_left(1);
    recent[LAG - 1] = shape;
    RECENT.set(recent);
    lagged_shape()
}

/// The island as far as the GPU has surely drawn it.
pub fn lagged_shape() -> Shape {
    let recent = RECENT.get();
    let min = |pick: fn(&Shape) -> f32| recent.iter().map(pick).fold(f32::INFINITY, f32::min);
    Shape { w: min(|s| s.w), h: min(|s| s.h), radius: recent[LAG - 1].radius }
}

/// Formats seconds as `MM:SS`.
pub fn format_timer(secs: u32) -> String {
    format!("{:02}:{:02}", secs / 60, secs % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_outline_stays_inside_the_island_and_catches_up() {
        let at = |v: f32| Shape { w: v, h: v, radius: 12.0 };
        for v in [10.0, 40.0, 90.0, 100.0, 60.0, 20.0] {
            assert!(push_shape(at(v)).w <= v);
        }
        for _ in 1..LAG {
            push_shape(at(50.0));
        }
        assert_eq!(push_shape(at(50.0)), at(50.0));
    }

    #[test]
    fn formats_timer_mmss() {
        assert_eq!(format_timer(1500), "25:00");
        assert_eq!(format_timer(65), "01:05");
        assert_eq!(format_timer(0), "00:00");
    }
}
