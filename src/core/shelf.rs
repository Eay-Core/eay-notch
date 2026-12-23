//! The shelf: files waiting to be sent, and recently copied items. Kept in memory only.

use std::path::{Path, PathBuf};
use std::sync::Arc;

const MAX_CLIPS: usize = 20;

/// Something that was on the clipboard.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Clip {
    Text(String),
    Files(Vec<PathBuf>),
    Image(Arc<Picture>),
}

#[derive(Debug, PartialEq, Eq, Hash)]
pub struct Picture {
    pub png: Vec<u8>,
    pub width: u32,
    pub height: u32,
    /// Small RGBA8 preview: width, height, pixels.
    pub thumb: (u32, u32, Vec<u8>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipEntry {
    pub id: u64,
    pub clip: Clip,
}

#[derive(Debug, Default)]
pub struct Shelf {
    pub files: Vec<PathBuf>,
    /// Newest first.
    pub clips: Vec<ClipEntry>,
    next_id: u64,
}

impl Shelf {
    /// Puts `clip` on top. Copying something again moves it up instead of listing it twice.
    pub fn remember(&mut self, clip: Clip) {
        let entry = match self.clips.iter().position(|e| e.clip == clip) {
            Some(i) => self.clips.remove(i),
            None => {
                self.next_id += 1;
                ClipEntry { id: self.next_id, clip }
            }
        };
        self.clips.insert(0, entry);
        self.clips.truncate(MAX_CLIPS);
    }

    pub fn clip(&self, id: u64) -> Option<&Clip> {
        self.clips.iter().find(|e| e.id == id).map(|e| &e.clip)
    }

    pub fn add_file(&mut self, path: PathBuf) {
        if !self.files.contains(&path) {
            self.files.push(path);
        }
    }
}

/// Last part of a path, for display.
pub fn file_name(path: &Path) -> String {
    path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned()
}

/// Shrinks an RGBA8 image so its longer side is at most `max`, averaging the pixels it merges.
pub fn thumbnail(width: u32, height: u32, pixels: &[u8], max: u32) -> (u32, u32, Vec<u8>) {
    let step = width.max(height).div_ceil(max).max(1);
    let (w, h) = (width.div_ceil(step), height.div_ceil(step));
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let (mut sum, mut n) = ([0_u32; 4], 0);
            for sy in y * step..((y + 1) * step).min(height) {
                for sx in x * step..((x + 1) * step).min(width) {
                    let i = (sy as usize * width as usize + sx as usize) * 4;
                    for (total, value) in sum.iter_mut().zip(&pixels[i..i + 4]) {
                        *total += u32::from(*value);
                    }
                    n += 1;
                }
            }
            out.extend(sum.map(|total| (total / n) as u8));
        }
    }
    (w, h, out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copying_again_moves_up_and_old_items_drop_off() {
        let mut shelf = Shelf::default();
        shelf.remember(Clip::Text("first".into()));
        let id = shelf.clips[0].id;
        shelf.remember(Clip::Text("second".into()));
        shelf.remember(Clip::Text("first".into()));
        assert_eq!(shelf.clips.len(), 2);
        assert_eq!(shelf.clips[0].id, id);
        for i in 0..MAX_CLIPS {
            shelf.remember(Clip::Text(i.to_string()));
        }
        assert_eq!(shelf.clips.len(), MAX_CLIPS);
        assert_eq!(shelf.clip(id), None);
    }

    #[test]
    fn thumbnail_averages_and_keeps_uneven_edges() {
        // 3x1: black, white, red.
        let px = [0, 0, 0, 255, 255, 255, 255, 255, 255, 0, 0, 255];
        assert_eq!(thumbnail(3, 1, &px, 2), (2, 1, vec![127, 127, 127, 255, 255, 0, 0, 255]));
        assert_eq!(thumbnail(3, 1, &px, 64), (3, 1, px.to_vec()));
    }
}
