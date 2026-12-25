//! Text recognition with the OCR of Windows, in the languages of the user.

use super::pasteboard;
use std::time::Duration;
use windows::Graphics::Imaging::BitmapDecoder;
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::{DataWriter, InMemoryRandomAccessStream};
use windows::core::Result;

/// Lets the user select a part of the screen.
pub fn screen_text() -> std::result::Result<String, String> {
    let png = pasteboard::next_image(Duration::from_secs(60), || {
        std::process::Command::new("explorer").arg("ms-screenclip:").spawn().map(drop).map_err(|e| e.to_string())
    })?;
    read_text(&png).map_err(|e| format!("Windows could not read the text. {}", e.message()))
}

pub fn read_text(png: &[u8]) -> Result<String> {
    let stream = InMemoryRandomAccessStream::new()?;
    let writer = DataWriter::CreateDataWriter(&stream)?;
    writer.WriteBytes(png)?;
    writer.StoreAsync()?.get()?;
    stream.Seek(0)?;
    let image = BitmapDecoder::CreateAsync(&stream)?.get()?.GetSoftwareBitmapAsync()?.get()?;
    let result = OcrEngine::TryCreateFromUserProfileLanguages()?.RecognizeAsync(&image)?.get()?;
    let lines: Vec<String> = result.Lines()?.into_iter().filter_map(|l| Some(l.Text().ok()?.to_string_lossy())).collect();
    Ok(lines.join("\n"))
}

#[cfg(test)]
mod tests {
    #[test]
    fn reads_the_words_in_a_picture() {
        assert_eq!(super::read_text(include_bytes!("../../../assets/test/words.png")).unwrap(), "Hello notch\nSecond line 42");
    }
}
