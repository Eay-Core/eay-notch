//! Windows: overlay window, clipboard, sharing and system calls. The panel is always solid here,
//! because wgpu cannot show the desktop through a window on Windows.

pub mod installer;
pub mod login;
pub mod pasteboard;
pub mod share;
pub mod system;
pub mod tiles;
pub mod window;

/// Null-terminated UTF-16, as Windows wants its strings.
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}
