//! What the shelf does with dropped files and copied items.

use super::{Msg, Notch, Tab};
use crate::core::shelf::Clip;
use crate::platform::{airdrop, pasteboard};
use eayui_core::{FileDialogRequest, FileDialogResult, spawn};
use std::path::PathBuf;

#[derive(Clone, PartialEq, Eq, Hash)]
pub enum ShelfMsg {
    /// Something was copied, in any app.
    Clipped(Clip),
    /// Put a remembered item back on the clipboard.
    Copy(u64),
    Forget(u64),
    ClearClips,
    ToggleHistory,
    ChooseFiles,
    Chosen(Result<Vec<PathBuf>, String>),
    /// Keep the files of a remembered item on the shelf.
    Keep(u64),
    RemoveFile(PathBuf),
    ClearFiles,
    CopyFiles,
    AirDrop,
}

impl Notch {
    pub(super) fn add_files(&mut self, files: impl IntoIterator<Item = PathBuf>) {
        for file in files {
            self.shelf.add_file(file);
        }
        self.error = None;
        self.remeasure = true;
        self.tab = Tab::Shelf;
        self.set_expanded(true);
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
            ShelfMsg::Forget(id) => self.shelf.clips.retain(|e| e.id != id),
            ShelfMsg::ClearClips => self.shelf.clips.clear(),
            ShelfMsg::ToggleHistory => {
                let on = !self.prefs.clipboard_history;
                self.prefs.clipboard_history = on;
                pasteboard::set_watching(on);
                if !on {
                    self.shelf.clips.clear();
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
            ShelfMsg::RemoveFile(path) => self.shelf.files.retain(|f| *f != path),
            ShelfMsg::ClearFiles => self.shelf.files.clear(),
            ShelfMsg::CopyFiles => self.copy(Clip::Files(self.shelf.files.clone())),
            ShelfMsg::AirDrop => match airdrop::send(&self.shelf.files) {
                // Out of the way of the AirDrop window. The files stay, in case it is cancelled.
                Ok(()) => self.set_expanded(false),
                Err(e) => self.error = Some(e),
            },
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
