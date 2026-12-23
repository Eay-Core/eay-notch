//! Sending files with the Windows share window, which includes Nearby Sharing. Main thread only.

use super::window;
use crate::core::shelf::file_name;
use std::cell::RefCell;
use std::path::PathBuf;
use windows::ApplicationModel::DataTransfer::{DataRequestedEventArgs, DataTransferManager};
use windows::Foundation::{EventRegistrationToken, TypedEventHandler};
use windows::Foundation::Collections::IIterable;
use windows::Storage::{IStorageItem, StorageFile, StorageFolder};
use windows::Win32::UI::Shell::IDataTransferManagerInterop;
use windows::core::{HSTRING, Interface, factory};

pub const LABEL: &str = "Share";
pub const HINT: &str = "Drop files here to share them";

thread_local! {
    /// Windows asks for the files after the window opens, so the manager has to stay around.
    static SHARING: RefCell<Option<(DataTransferManager, EventRegistrationToken)>> = const { RefCell::new(None) };
}

/// Opens the share window for `files`, where the user picks an app or a nearby device.
pub fn send(files: &[PathBuf]) -> Result<(), String> {
    if let Some(gone) = files.iter().find(|f| !f.exists()) {
        return Err(format!("{} is no longer there", file_name(gone)));
    }
    open(files.to_vec()).map_err(|e| format!("Windows could not open the share window: {}", e.message()))
}

fn open(files: Vec<PathBuf>) -> windows::core::Result<()> {
    let Some(win) = window::window() else {
        return Ok(());
    };
    let interop = factory::<DataTransferManager, IDataTransferManagerInterop>()?;
    // SAFETY: `win` is this app's live window.
    let manager: DataTransferManager = unsafe { interop.GetForWindow(win) }?;
    let title = match files.as_slice() {
        [one] => file_name(one),
        all => format!("{} files", all.len()),
    };
    let handler = TypedEventHandler::new(move |_, args: &Option<DataRequestedEventArgs>| {
        let Some(args) = args else {
            return Ok(());
        };
        let request = args.Request()?;
        let data = request.Data()?;
        data.Properties()?.SetTitle(&HSTRING::from(&title))?;
        // Looking the files up takes a moment, and this runs on the thread that draws.
        let deferral = request.GetDeferral()?;
        let files = files.clone();
        std::thread::spawn(move || {
            let _ = load(&files).and_then(|items| data.SetStorageItemsReadOnly(&items));
            let _ = deferral.Complete();
        });
        Ok(())
    });
    let token = manager.DataRequested(&handler)?;
    if let Some((old, token)) = SHARING.replace(Some((manager, token))) {
        let _ = old.RemoveDataRequested(token);
    }
    // SAFETY: as above.
    unsafe { interop.ShowShareUIForWindow(win) }
}

fn load(files: &[PathBuf]) -> windows::core::Result<IIterable<IStorageItem>> {
    let mut items = Vec::new();
    for file in files {
        let path = HSTRING::from(file.as_path());
        let item: IStorageItem = if file.is_dir() {
            StorageFolder::GetFolderFromPathAsync(&path)?.get()?.cast()?
        } else {
            StorageFile::GetFileFromPathAsync(&path)?.get()?.cast()?
        };
        items.push(Some(item));
    }
    items.try_into()
}
