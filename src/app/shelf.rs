//! What the shelf does with dropped files and copied items.

use super::{Msg, Notch, Tab};
use crate::core::shelf::{Clip, FileInfo, Filter, look_at};
use crate::platform::{pasteboard, share, system};
use eayui_core::{FileDialogRequest, FileDialogResult, ImageId, UiArena, spawn};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

/// The area that sends what is dropped on it right away.
pub const SEND_ZONE: u64 = 1;
/// Preview of a file or a copied picture: this plus its id.
pub const PREVIEWS: u64 = 0xEA7_1000;
/// Several files come one by one, and go out together.
const GATHER: Duration = Duration::from_millis(200);

#[derive(Clone, PartialEq, Eq, Hash)]
pub enum ShelfMsg {
    /// Something was copied, in any app.
    Clipped(Clip),
    /// Put a remembered item back on the clipboard.
    Copy(u64),
    Forget(u64),
    Pin(u64),
    OpenLink(String),
    Filter(Filter),
    ClearClips,
    ToggleHistory,
    ChooseFiles,
    Chosen(Result<Vec<PathBuf>, String>),
    /// Keep the files of a remembered item on the shelf.
    Keep(u64),
    RemoveFile(u64),
    /// Size and preview of a file.
    Seen(u64, Arc<FileInfo>),
    ClearFiles,
    CopyFiles,
    Share,
    /// What was dropped on [`SEND_ZONE`].
    SendDropped,
    /// Where something goes that is dragged out of the panel. Nothing happens here.
    DragOut,
}

impl Notch {
    pub(super) fn add_files(&mut self, files: impl IntoIterator<Item = PathBuf>) {
        for file in files {
            if let Some(id) = self.shelf.add_file(file.clone()) {
                self.run(move |_| Msg::Shelf(ShelfMsg::Seen(id, Arc::new(look_at(&file)))));
            }
        }
        self.error = None;
        self.remeasure = true;
        self.tab = Tab::Shelf;
        self.set_expanded(true);
    }

    /// A file dropped on the panel.
    pub(super) fn dropped(&mut self, zone: Option<u64>, file: PathBuf) {
        if zone != Some(SEND_ZONE) {
            return self.add_files([file]);
        }
        if self.sending.is_empty() {
            self.later(GATHER, Msg::Shelf(ShelfMsg::SendDropped));
        }
        self.sending.push(file);
    }

    /// Frees previews of what is gone. Called every frame.
    pub(super) fn step_shelf(&mut self, arena: &mut UiArena) {
        for id in self.shelf.gone.drain(..) {
            arena.images.remove(ImageId(PREVIEWS + id));
        }
    }

    fn send(&mut self, files: &[PathBuf]) {
        match share::send(files) {
            // Out of the way of the system's window. The files stay, in case it is cancelled.
            Ok(()) => self.set_expanded(false),
            Err(e) => self.error = Some(e),
        }
    }

    pub(super) fn update_shelf(&mut self, msg: ShelfMsg) {
        match msg {
            ShelfMsg::Clipped(clip) => {
                if self.prefs.clipboard_history {
                    self.shelf.remember(clip);
                }
            }
            ShelfMsg::Copy(id) => {
                if let Some(clip) = self.shelf.clip(id) {
                    self.copy(clip.clone());
                }
            }
            ShelfMsg::Forget(id) => self.shelf.keep_clips(|e| e.id != id),
            ShelfMsg::Pin(id) => {
                if let Some(entry) = self.shelf.clips.iter_mut().find(|e| e.id == id) {
                    entry.pinned = !entry.pinned;
                }
            }
            ShelfMsg::OpenLink(url) => self.run(move |_| {
                system::open_url(url.trim()).map_or_else(Msg::Failed, |()| Msg::Feedback("Opened in the browser".into()))
            }),
            ShelfMsg::Filter(filter) => self.shelf.filter = filter,
            ShelfMsg::ClearClips => self.shelf.keep_clips(|e| e.pinned),
            ShelfMsg::ToggleHistory => {
                let on = !self.prefs.clipboard_history;
                self.prefs.clipboard_history = on;
                pasteboard::set_watching(on);
                if !on {
                    self.shelf.keep_clips(|_| false);
                }
                self.save_prefs();
            }
            ShelfMsg::ChooseFiles => {
                if let Some(handle) = &self.handle {
                    handle.open_file_dialog(FileDialogRequest::open_files(), |result| {
                        Msg::Shelf(ShelfMsg::Chosen(match result {
                            FileDialogResult::Selected(files) => {
                                Ok(files.iter().filter_map(|f| f.path()).map(PathBuf::from).collect())
                            }
                            FileDialogResult::Cancelled => Ok(Vec::new()),
                            FileDialogResult::Error(e) => Err(e),
                        }))
                    });
                }
            }
            ShelfMsg::Chosen(Ok(files)) => {
                if !files.is_empty() {
                    self.add_files(files);
                }
            }
            ShelfMsg::Chosen(Err(e)) => self.error = Some(e),
            ShelfMsg::Keep(id) => {
                if let Some(Clip::Files(files)) = self.shelf.clip(id) {
                    self.add_files(files.clone());
                }
            }
            ShelfMsg::RemoveFile(id) => self.shelf.keep_files(|f| f.id != id),
            ShelfMsg::Seen(id, info) => {
                if let Some(file) = self.shelf.files.iter_mut().find(|f| f.id == id) {
                    file.info = Some(info);
                }
            }
            ShelfMsg::ClearFiles => self.shelf.keep_files(|_| false),
            ShelfMsg::CopyFiles => self.copy(Clip::Files(self.shelf.paths())),
            ShelfMsg::Share => self.send(&self.shelf.paths()),
            ShelfMsg::SendDropped => {
                let files = std::mem::take(&mut self.sending);
                self.send(&files);
            }
            ShelfMsg::DragOut => {}
        }
    }

    fn copy(&self, clip: Clip) {
        if let Some(handle) = self.handle.clone() {
            spawn(move || {
                handle.dispatch(match pasteboard::copy(&clip) {
                    Ok(()) => Msg::Feedback("Copied".into()),
                    Err(e) => Msg::Failed(e),
                });
            });
        }
    }
}
