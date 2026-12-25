//! The shelf: files waiting to be sent, and recently copied items. Kept in memory only.

use eayui_core::decode_rgba8;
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

impl Clip {
    /// The host of a web address, if that is all there is.
    pub fn link(&self) -> Option<&str> {
        let Self::Text(text) = self else { return None };
        let text = text.trim();
        let rest = text.strip_prefix("https://").or_else(|| text.strip_prefix("http://"))?;
        let host = rest.split(['/', '?', '#']).next()?;
        (!host.is_empty() && !text.contains(char::is_whitespace)).then(|| host.trim_start_matches("www."))
    }

    /// Red, green and blue of a colour such as `#30d158` or `#fff`.
    pub fn colour(&self) -> Option<[u8; 3]> {
        let Self::Text(text) = self else { return None };
        let hex = text.trim().strip_prefix('#').filter(|h| h.bytes().all(|b| b.is_ascii_hexdigit()))?;
        let part = |from: usize, len: usize| u8::from_str_radix(&hex[from..from + len], 16).ok();
        match hex.len() {
            3 => Some([part(0, 1)? * 17, part(1, 1)? * 17, part(2, 1)? * 17]),
            6 => Some([part(0, 2)?, part(2, 2)?, part(4, 2)?]),
            _ => None,
        }
    }

    fn contains(&self, query: &str) -> bool {
        let found = |text: &str| text.to_lowercase().contains(query);
        match self {
            Self::Text(text) => found(text),
            Self::Files(files) => files.iter().any(|f| found(&file_name(f))),
            Self::Image(_) => false,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Filter {
    #[default]
    All,
    Text,
    Links,
    Images,
    Files,
}

impl Filter {
    pub const ALL: [Self; 5] = [Self::All, Self::Text, Self::Links, Self::Images, Self::Files];

    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Text => "Text",
            Self::Links => "Links",
            Self::Images => "Images",
            Self::Files => "Files",
        }
    }

    fn takes(self, clip: &Clip) -> bool {
        match self {
            Self::All => true,
            Self::Text => matches!(clip, Clip::Text(_)) && clip.link().is_none(),
            Self::Links => clip.link().is_some(),
            Self::Images => matches!(clip, Clip::Image(_)),
            Self::Files => matches!(clip, Clip::Files(_)),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipEntry {
    pub id: u64,
    pub clip: Clip,
    /// Stays until the user removes it.
    pub pinned: bool,
}

/// What a card shows about a file.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct FileInfo {
    pub folder: bool,
    /// Bytes. `None` for a folder, or for a file that is gone.
    pub size: Option<u64>,
    /// Small RGBA8 preview of a picture: width, height, pixels.
    pub thumb: Option<(u32, u32, Vec<u8>)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShelfFile {
    pub id: u64,
    pub path: PathBuf,
    /// `None` until it was looked at.
    pub info: Option<Arc<FileInfo>>,
}

#[derive(Debug, Default)]
pub struct Shelf {
    pub files: Vec<ShelfFile>,
    /// Newest first.
    pub clips: Vec<ClipEntry>,
    pub filter: Filter,
    pub query: String,
    /// Ids whose previews nobody needs any more.
    pub gone: Vec<u64>,
    next_id: u64,
}

impl Shelf {
    /// Puts `clip` on top. Copying something again moves it up instead of listing it twice.
    pub fn remember(&mut self, clip: Clip) {
        let entry = match self.clips.iter().position(|e| e.clip == clip) {
            Some(i) => self.clips.remove(i),
            None => {
                self.next_id += 1;
                ClipEntry { id: self.next_id, clip, pinned: false }
            }
        };
        self.clips.insert(0, entry);
        while self.clips.len() > MAX_CLIPS
            && let Some(i) = self.clips.iter().rposition(|e| !e.pinned).filter(|i| *i > 0)
        {
            self.gone.push(self.clips.remove(i).id);
        }
    }

    pub fn clip(&self, id: u64) -> Option<&Clip> {
        self.clips.iter().find(|e| e.id == id).map(|e| &e.clip)
    }

    /// What the filter and the search leave, pinned ones first.
    pub fn found(&self) -> Vec<&ClipEntry> {
        let query = self.query.trim().to_lowercase();
        let matches = |e: &&ClipEntry| self.filter.takes(&e.clip) && (query.is_empty() || e.clip.contains(&query));
        let (mut pinned, rest): (Vec<_>, Vec<_>) = self.clips.iter().filter(matches).partition(|e| e.pinned);
        pinned.extend(rest);
        pinned
    }

    pub fn keep_clips(&mut self, keep: impl Fn(&ClipEntry) -> bool) {
        self.gone.extend(self.clips.iter().filter(|e| !keep(e)).map(|e| e.id));
        self.clips.retain(keep);
    }

    /// Returns the id of a file that is new.
    pub fn add_file(&mut self, path: PathBuf) -> Option<u64> {
        if self.files.iter().any(|f| f.path == path) {
            return None;
        }
        self.next_id += 1;
        self.files.push(ShelfFile { id: self.next_id, path, info: None });
        Some(self.next_id)
    }

    pub fn keep_files(&mut self, keep: impl Fn(&ShelfFile) -> bool) {
        self.gone.extend(self.files.iter().filter(|f| !keep(f)).map(|f| f.id));
        self.files.retain(keep);
    }

    pub fn paths(&self) -> Vec<PathBuf> {
        self.files.iter().map(|f| f.path.clone()).collect()
    }
}

/// Size and preview of a file. Reads pictures, so not on the UI thread.
pub fn look_at(path: &Path) -> FileInfo {
    const MAX_PICTURE: u64 = 30 << 20;
    let size = std::fs::metadata(path).ok().filter(|m| m.is_file()).map(|m| m.len());
    let picture = path.extension().is_some_and(|e| ["png", "jpg", "jpeg"].iter().any(|p| e.eq_ignore_ascii_case(p)));
    let bytes = size.filter(|size| picture && *size <= MAX_PICTURE).and_then(|_| std::fs::read(path).ok());
    let thumb = bytes.and_then(|b| decode_rgba8(&b).ok()).map(|(w, h, pixels)| thumbnail(w, h, &pixels, 192));
    FileInfo { folder: path.is_dir(), size, thumb }
}

/// `1.4 MB`
pub fn size(bytes: u64) -> String {
    match bytes {
        0..1_000 => format!("{bytes} B"),
        1_000..1_000_000 => format!("{} KB", bytes / 1_000),
        1_000_000..1_000_000_000 => format!("{:.1} MB", bytes as f64 / 1e6),
        _ => format!("{:.1} GB", bytes as f64 / 1e9),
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
    fn a_pinned_item_stays_on_top_and_searching_finds_the_rest() {
        let mut shelf = Shelf::default();
        shelf.remember(Clip::Text("keep me".into()));
        shelf.clips[0].pinned = true;
        for i in 0..MAX_CLIPS + 3 {
            shelf.remember(Clip::Text(format!("https://example.com/{i}")));
        }
        assert_eq!((shelf.clips.len(), shelf.gone.len()), (MAX_CLIPS, 4));
        assert_eq!(shelf.found()[0].clip, Clip::Text("keep me".into()));
        shelf.query = "COM/2".into();
        assert_eq!(shelf.found().len(), 3, "20, 21 and 22, and not 2, which is gone");
        shelf.filter = Filter::Text;
        assert!(shelf.found().is_empty());
        shelf.keep_clips(|e| e.pinned);
        assert_eq!((shelf.clips.len(), shelf.gone.len()), (1, 23));
    }

    #[test]
    fn knows_links_and_colours() {
        let clip = |text: &str| Clip::Text(text.into());
        assert_eq!(clip(" https://www.eay.dev/a?b ").link(), Some("eay.dev"));
        assert_eq!((clip("https://").link(), clip("see https://eay.dev").link(), clip("https://a.b c").link()), (None, None, None));
        assert_eq!((clip("#30D158").colour(), clip("#fff\n").colour()), (Some([48, 209, 88]), Some([255; 3])));
        assert_eq!((clip("#12").colour(), clip("#ééé").colour(), clip("123456").colour()), (None, None, None));
        assert_eq!([999, 41_500, 1_440_000].map(size), ["999 B", "41 KB", "1.4 MB"]);
    }

    #[test]
    fn thumbnail_averages_and_keeps_uneven_edges() {
        // 3x1: black, white, red.
        let px = [0, 0, 0, 255, 255, 255, 255, 255, 255, 0, 0, 255];
        assert_eq!(thumbnail(3, 1, &px, 2), (2, 1, vec![127, 127, 127, 255, 255, 0, 0, 255]));
        assert_eq!(thumbnail(3, 1, &px, 64), (3, 1, px.to_vec()));
    }
}
