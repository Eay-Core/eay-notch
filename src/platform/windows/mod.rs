//! Windows: overlay window, clipboard, sharing and system calls.

pub mod installer;
pub mod keychain;
pub mod login;
pub mod ocr;
pub mod pasteboard;
pub mod player;
pub mod share;
pub mod system;
pub mod tiles;
pub mod window;

/// Null-terminated UTF-16, as Windows wants its strings.
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}
