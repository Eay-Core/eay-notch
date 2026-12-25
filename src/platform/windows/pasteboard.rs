//! Reading, writing and watching the Windows clipboard. Runs off the UI thread.

use super::wide;
use crate::core::shelf::{Clip, Picture, thumbnail};
use arboard::{Clipboard, ImageData};
use eayui_core::decode_rgba8;
use image::{ExtendedColorType, ImageEncoder, codecs::png::PngEncoder};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use windows::Win32::Foundation::{HGLOBAL, HWND};
use windows::Win32::System::DataExchange::{
    CloseClipboard, CountClipboardFormats, GetClipboardData, GetClipboardSequenceNumber,
    IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW,
};
use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
use windows::core::PCWSTR;

const MAX_TEXT: usize = 1 << 20;
const MAX_IMAGE: usize = 20 << 20;
const THUMB: u32 = 192;

/// Password managers add one of these. Being there is enough.
const SECRET_FORMATS: [&str; 2] = ["ExcludeClipboardContentFromMonitorProcessing", "Clipboard Viewer Ignore"];
/// Holds a number. Zero keeps the item out of the history of Windows, and out of this one.
const HISTORY_FORMAT: &str = "CanIncludeInClipboardHistory";

static WATCHING: AtomicBool = AtomicBool::new(false);
/// One clipboard call at a time: the watcher and a copy run on different threads.
static LOCK: Mutex<()> = Mutex::new(());

pub fn set_watching(on: bool) {
    WATCHING.store(on, Ordering::Relaxed);
}

/// Calls `on_copy` for everything copied while watching is on. Never returns.
pub fn watch(on_copy: impl Fn(Clip)) {
    // SAFETY: neither call touches the content of the clipboard.
    let count = || unsafe { (GetClipboardSequenceNumber(), CountClipboardFormats()) };
    let mut seen = count().0;
    loop {
        std::thread::sleep(Duration::from_millis(500));
        let (now, formats) = count();
        // Apps clear the clipboard before they fill it. Look again later if this is that moment.
        if now == seen || formats == 0 {
            continue;
        }
        seen = now;
        if WATCHING.load(Ordering::Relaxed)
            && let Some(clip) = read()
        {
            on_copy(clip);
        }
    }
}

fn format(name: &str) -> u32 {
    let name = wide(name);
    // SAFETY: the name is null-terminated.
    unsafe { RegisterClipboardFormatW(PCWSTR(name.as_ptr())) }
}

fn has(format: u32) -> bool {
    // SAFETY: takes a plain number.
    unsafe { IsClipboardFormatAvailable(format) }.is_ok()
}

fn is_secret() -> bool {
    let history = format(HISTORY_FORMAT);
    // An item whose number cannot be read counts as secret.
    SECRET_FORMATS.iter().any(|name| has(format(name))) || has(history) && read_number(history) != Some(1)
}

fn read_number(format: u32) -> Option<u32> {
    // SAFETY: the clipboard is open while its memory is read, and the size is checked first.
    unsafe {
        OpenClipboard(HWND::default()).ok()?;
        let number = GetClipboardData(format).ok().and_then(|data| {
            let memory = HGLOBAL(data.0);
            let start = GlobalLock(memory).cast::<u32>();
            let number = (!start.is_null() && GlobalSize(memory) >= size_of::<u32>()).then(|| start.read_unaligned());
            let _ = GlobalUnlock(memory);
            number
        });
        let _ = CloseClipboard();
        number
    }
}

fn read() -> Option<Clip> {
    let _guard = LOCK.lock().ok()?;
    if is_secret() {
        return None;
    }
    let mut board = Clipboard::new().ok()?;
    // Files first, then text before images: spreadsheets add a picture.
    if let Ok(files) = board.get().file_list()
        && !files.is_empty()
    {
        return Some(Clip::Files(files));
    }
    if let Ok(text) = board.get_text()
        && !text.trim().is_empty()
    {
        return (text.len() <= MAX_TEXT).then_some(Clip::Text(text));
    }
    let image = board.get_image().ok()?;
    let (width, height) = (image.width as u32, image.height as u32);
    let mut png = Vec::new();
    PngEncoder::new(&mut png).write_image(&image.bytes, width, height, ExtendedColorType::Rgba8).ok()?;
    if png.len() > MAX_IMAGE {
        return None;
    }
    let thumb = thumbnail(width, height, &image.bytes, THUMB);
    Some(Clip::Image(Arc::new(Picture { png, width, height, thumb })))
}

/// Runs `start` and waits for the next image on the clipboard, as a PNG.
pub fn next_image(patience: Duration, start: impl FnOnce() -> Result<(), String>) -> Result<Vec<u8>, String> {
    // SAFETY: does not touch the content of the clipboard.
    let count = || unsafe { GetClipboardSequenceNumber() };
    let before = count();
    start()?;
    let step = Duration::from_millis(200);
    for _ in 0..patience.as_millis() / step.as_millis() {
        std::thread::sleep(step);
        if count() != before
            && let Some(Clip::Image(picture)) = read()
        {
            return Ok(picture.png.clone());
        }
    }
    Err("No part of the screen was selected".into())
}

/// The text on the clipboard.
pub fn text() -> Option<String> {
    let _guard = LOCK.lock().ok()?;
    Clipboard::new().ok()?.get_text().ok()
}

/// Puts `clip` on the clipboard.
pub fn copy(clip: &Clip) -> Result<(), String> {
    let _guard = LOCK.lock().map_err(|e| e.to_string())?;
    let mut board = Clipboard::new().map_err(|e| e.to_string())?;
    match clip {
        Clip::Text(text) => board.set_text(text),
        Clip::Files(files) => board.set().file_list(files),
        Clip::Image(p) => {
            let (width, height, pixels) = decode_rgba8(&p.png).map_err(|e| e.to_string())?;
            board.set_image(ImageData { width: width as usize, height: height as usize, bytes: pixels.into() })
        }
    }
    .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use arboard::SetExtWindows;

    #[test]
    #[ignore = "Windows has only one clipboard, so this replaces what is on it. CI runs it."]
    fn text_files_and_images_survive_a_round_trip_and_secrets_are_skipped() {
        let text = Clip::Text("héllo wörld".into());
        copy(&text).unwrap();
        assert_eq!(read(), Some(text));

        let exe = std::env::current_exe().unwrap();
        copy(&Clip::Files(vec![exe.clone()])).unwrap();
        let Some(Clip::Files(files)) = read() else { panic!("no files") };
        assert_eq!(files[0].file_name(), exe.file_name());

        let pixels = [255, 0, 0, 255, 0, 0, 255, 255];
        let mut png = Vec::new();
        PngEncoder::new(&mut png).write_image(&pixels, 2, 1, ExtendedColorType::Rgba8).unwrap();
        copy(&Clip::Image(Arc::new(Picture { png, width: 2, height: 1, thumb: (1, 1, vec![0; 4]) }))).unwrap();
        assert!(matches!(read(), Some(Clip::Image(p)) if (p.width, p.height) == (2, 1)));

        let mut board = Clipboard::new().unwrap();
        board.set().exclude_from_monitoring().text("hunter2").unwrap();
        assert_eq!(read(), None);
        board.set().exclude_from_history().text("hunter2").unwrap();
        assert_eq!(read(), None);
    }
}
