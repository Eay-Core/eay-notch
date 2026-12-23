//! Sending files with AirDrop. Main thread only.

use crate::core::shelf::file_name;
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_app_kit::{NSApplication, NSSharingService, NSSharingServiceNameSendViaAirDrop};
use objc2_foundation::{NSArray, NSString, NSURL};
use std::path::PathBuf;

pub const LABEL: &str = "AirDrop";
pub const HINT: &str = "Drop files here to AirDrop them";

/// Opens the system's AirDrop window for `files`, where the user picks who receives them.
pub fn send(files: &[PathBuf]) -> Result<(), String> {
    let mtm = MainThreadMarker::new().ok_or("AirDrop must start on the main thread")?;
    if let Some(gone) = files.iter().find(|f| !f.exists()) {
        return Err(format!("{} is no longer there", file_name(gone)));
    }
    let urls: Vec<Retained<NSURL>> = files
        .iter()
        .map(|f| NSURL::fileURLWithPath(&NSString::from_str(&f.to_string_lossy())))
        .collect();
    let items = NSArray::from_retained_slice(&urls);
    // SAFETY: the sharing API takes an untyped array, and file URLs are valid items for it.
    let items = unsafe { items.cast_unchecked() };
    let service = NSSharingService::sharingServiceNamed(unsafe { NSSharingServiceNameSendViaAirDrop })
        .filter(|s| unsafe { s.canPerformWithItems(Some(items)) })
        .ok_or("AirDrop is not available for these files")?;
    // This app has no Dock icon, so its windows stay behind unless it is brought forward.
    #[allow(deprecated)]
    NSApplication::sharedApplication(mtm).activateIgnoringOtherApps(true);
    unsafe { service.performWithItems(items) };
    Ok(())
}
