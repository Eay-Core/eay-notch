//! Text recognition with Apple's Vision.

use std::path::Path;
use std::process::Command;

/// Prints the text in the image at `argv[0]`.
const SCRIPT: &str = r#"
ObjC.import("Vision");
function run(argv) {
    const request = $.VNRecognizeTextRequest.alloc.init;
    request.automaticallyDetectsLanguage = true;
    const image = $.VNImageRequestHandler.alloc.initWithURLOptions($.NSURL.fileURLWithPath(argv[0]), $());
    image.performRequestsError($([request]), null);
    return ObjC.unwrap(request.results).map(r => ObjC.unwrap(r.topCandidates(1).objectAtIndex(0).string)).join("\n");
}"#;

/// Lets the user select a part of the screen. Empty if there is no text or the user cancels.
pub fn screen_text() -> Result<String, String> {
    let file = std::env::temp_dir().join(format!("eay-notch-text-{}.png", std::process::id()));
    let status = Command::new("screencapture").args(["-i", "-x"]).arg(&file).status().map_err(|e| e.to_string())?;
    if !status.success() || !file.exists() {
        return Err("No part of the screen was selected".into());
    }
    let text = read_text(&file);
    let _ = std::fs::remove_file(&file);
    text
}

pub fn read_text(image: &Path) -> Result<String, String> {
    let out = Command::new("osascript").args(["-l", "JavaScript", "-e", SCRIPT]).arg(image).output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err("macOS could not read the text".into());
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().into())
}

#[cfg(test)]
mod tests {
    #[test]
    fn reads_the_words_in_a_picture() {
        let image = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/test/words.png");
        assert_eq!(super::read_text(&image).unwrap(), "Hello notch\nSecond line 42");
    }
}
