//! Installs a new version of the notch over the running one.

use crate::platform::gateway::{curl, run};
use std::path::Path;
use std::process::Command;

/// Replaces the program and restarts it, so it only returns if that did not work.
///
/// shortcut: trusts what GitHub sends over HTTPS, as the first download did. Check a signature
/// here once the `.exe` has one.
pub fn install(version: &str) -> Result<(), String> {
    let fail = |e: std::io::Error| format!("Could not update eay-notch: {e}");
    let app = std::env::current_exe().map_err(fail)?;
    // Next to the program, because a rename cannot cross drives.
    let dir = app.with_file_name("eay-notch-update");
    std::fs::create_dir_all(&dir).map_err(fail)?;
    let zip = dir.join("update.zip");
    let url = format!("https://github.com/Eay-Core/eay-notch/releases/download/v{version}/eay-notch-v{version}-windows-x64.zip");
    let placed = curl(&["-fsSL", &url]).and_then(|bytes| std::fs::write(&zip, bytes).map_err(fail)).and_then(|()| {
        // Windows comes with a `tar` that reads zip files.
        let root = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
        let tar = Path::new(&root).join("System32").join("tar.exe");
        run(&tar, &["-xf", &zip.to_string_lossy(), "-C", &dir.to_string_lossy()])?;
        swap(&app, &dir.join("eay-notch.exe")).map_err(fail)
    });
    let _ = std::fs::remove_dir_all(&dir);
    placed?;
    Command::new(&app).spawn().map_err(fail)?;
    std::process::exit(0);
}

/// A running program cannot be overwritten, but it can be renamed. The next update replaces the
/// old copy.
fn swap(app: &Path, new: &Path) -> std::io::Result<()> {
    std::fs::metadata(new)?;
    let old = app.with_extension("old");
    std::fs::rename(app, &old)?;
    std::fs::rename(new, app).inspect_err(|_| {
        let _ = std::fs::rename(&old, app);
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_program_is_replaced_or_stays_as_it_was() {
        let dir = std::env::temp_dir().join(format!("eay-notch-swap-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (app, new) = (dir.join("eay-notch.exe"), dir.join("new.exe"));
        std::fs::write(&app, "one").unwrap();
        assert!(swap(&app, &new).is_err());
        assert_eq!(std::fs::read_to_string(&app).unwrap(), "one");
        for version in ["two", "three"] {
            std::fs::write(&new, version).unwrap();
            swap(&app, &new).unwrap();
            assert_eq!(std::fs::read_to_string(&app).unwrap(), version);
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
