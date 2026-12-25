//! Reading, writing and watching the macOS clipboard. Runs off the UI thread.

use crate::core::shelf::{Clip, Picture, thumbnail};
use eayui_core::decode_rgba8;
use objc2::AnyThread;
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::ProtocolObject;
use objc2_app_kit::{
    NSBitmapImageFileType, NSBitmapImageRep, NSPasteboard, NSPasteboardTypeFileURL,
    NSPasteboardTypePNG, NSPasteboardTypeString, NSPasteboardTypeTIFF, NSPasteboardWriting,
};
use objc2_foundation::{NSArray, NSData, NSDictionary, NSString, NSURL};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const MAX_TEXT: usize = 1 << 20;
const MAX_IMAGE: usize = 20 << 20;
const THUMB: u32 = 192;

/// Password managers mark what they copy with these. See <https://nspasteboard.org>.
const SECRET_TYPES: [&str; 2] = ["org.nspasteboard.ConcealedType", "org.nspasteboard.TransientType"];

static WATCHING: AtomicBool = AtomicBool::new(false);
/// One clipboard call at a time: the watcher and a copy run on different threads.
static LOCK: Mutex<()> = Mutex::new(());

pub fn set_watching(on: bool) {
    WATCHING.store(on, Ordering::Relaxed);
}

fn board() -> Retained<NSPasteboard> {
    NSPasteboard::generalPasteboard()
}

/// Calls `on_copy` for everything copied while watching is on. Never returns.
pub fn watch(on_copy: impl Fn(Clip)) {
    let count = || autoreleasepool(|_| board().changeCount());
    let mut seen = count();
    loop {
        // macOS has no clipboard notification. The counter is cheap and reads no content.
        std::thread::sleep(Duration::from_millis(500));
        let now = count();
        // Apps clear the clipboard before they fill it, and filling it does not count as a change.
        // Look again later if this is that moment.
        if now == seen || autoreleasepool(|_| board().types().is_none_or(|t| t.is_empty())) {
            continue;
        }
        seen = now;
        if WATCHING.load(Ordering::Relaxed)
            && let Some(clip) = autoreleasepool(|_| read(&board()))
        {
            on_copy(clip);
        }
    }
}

/// Puts `clip` on the clipboard.
pub fn copy(clip: &Clip) -> Result<(), String> {
    autoreleasepool(|_| write(&board(), clip))
}

/// The text on the clipboard.
pub fn text() -> Option<String> {
    let _guard = LOCK.lock().ok()?;
    // SAFETY: immutable constant exported by AppKit.
    autoreleasepool(|_| board().stringForType(unsafe { NSPasteboardTypeString }).map(|s| s.to_string()))
}

fn read(board: &NSPasteboard) -> Option<Clip> {
    let _guard = LOCK.lock().ok()?;
    let types = board.types()?;
    if types.iter().any(|t| SECRET_TYPES.contains(&t.to_string().as_str())) {
        return None;
    }
    // SAFETY: immutable constants exported by AppKit.
    let (file, string, png, tiff) = unsafe {
        (NSPasteboardTypeFileURL, NSPasteboardTypeString, NSPasteboardTypePNG, NSPasteboardTypeTIFF)
    };

    // Files first: Finder adds their names as text. Text before images: spreadsheets add a picture.
    let files: Vec<PathBuf> = board
        .pasteboardItems()?
        .iter()
        .filter_map(|item| NSURL::URLWithString(&*item.stringForType(file)?)?.filePathURL()?.path())
        .map(|path| PathBuf::from(path.to_string()))
        .collect();
    if !files.is_empty() {
        return Some(Clip::Files(files));
    }
    if let Some(text) = board.stringForType(string).map(|s| s.to_string())
        && !text.trim().is_empty()
    {
        return (text.len() <= MAX_TEXT).then_some(Clip::Text(text));
    }
    let png = board.dataForType(png).or_else(|| to_png(&*board.dataForType(tiff)?))?;
    if png.len() > MAX_IMAGE {
        return None;
    }
    let png = png.to_vec();
    let (width, height, pixels) = decode_rgba8(&png).ok()?;
    let thumb = thumbnail(width, height, &pixels, THUMB);
    Some(Clip::Image(Arc::new(Picture { png, width, height, thumb })))
}

fn to_png(tiff: &NSData) -> Option<Retained<NSData>> {
    let image = NSBitmapImageRep::initWithData(NSBitmapImageRep::alloc(), tiff)?;
    // SAFETY: an empty property dictionary has no values of a wrong type.
    unsafe { image.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new()) }
}

fn write(board: &NSPasteboard, clip: &Clip) -> Result<(), String> {
    let _guard = LOCK.lock().map_err(|e| e.to_string())?;
    board.clearContents();
    // SAFETY: immutable constants exported by AppKit.
    let done = match clip {
        Clip::Text(text) => {
            board.setString_forType(&NSString::from_str(text), unsafe { NSPasteboardTypeString })
        }
        Clip::Image(p) => {
            board.setData_forType(Some(&NSData::with_bytes(&p.png)), unsafe { NSPasteboardTypePNG })
        }
        Clip::Files(files) => {
            let urls: Vec<Retained<ProtocolObject<dyn NSPasteboardWriting>>> = files
                .iter()
                .map(|f| NSURL::fileURLWithPath(&NSString::from_str(&f.to_string_lossy())))
                .map(ProtocolObject::from_retained)
                .collect();
            board.writeObjects(&NSArray::from_retained_slice(&urls))
        }
    };
    if done { Ok(()) } else { Err("The clipboard did not accept this item".into()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    // A private pasteboard, so the test leaves the real clipboard alone.
    #[test]
    fn text_files_and_images_survive_a_round_trip_and_secrets_are_skipped() {
        let board = NSPasteboard::pasteboardWithUniqueName();
        let text = Clip::Text("héllo\nworld".into());
        write(&board, &text).unwrap();
        assert_eq!(read(&board), Some(text));

        let files = Clip::Files(vec!["/etc/hosts".into(), "/tmp/a b#c.txt".into()]);
        write(&board, &files).unwrap();
        assert_eq!(read(&board), Some(files));

        // 1x1 PNG.
        let png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\x06\0\0\0\x1f\x15\xc4\x89\0\0\0\rIDATx\x9cc\xf8\xcf\xc0\xf0\x1f\0\x05\0\x01\xff\x89\x99=\x1d\0\0\0\0IEND\xaeB`\x82";
        let picture = Picture { png: png.to_vec(), width: 1, height: 1, thumb: (1, 1, vec![0; 4]) };
        write(&board, &Clip::Image(Arc::new(picture))).unwrap();
        assert!(matches!(read(&board), Some(Clip::Image(p)) if p.png == png && p.width == 1));

        write(&board, &Clip::Text("hunter2".into())).unwrap();
        board.setString_forType(&NSString::from_str(""), &NSString::from_str(SECRET_TYPES[0]));
        assert_eq!(read(&board), None);
    }
}
