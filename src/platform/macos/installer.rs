//! Installs a new version of the notch through Homebrew, which is how it is installed on a Mac.

use crate::platform::gateway::run;
use std::fs::File;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};

const CASK: &str = "nannndev/tap/eay-notch";
const PAGE: &str = "https://github.com/Eay-Core/eay-notch/releases/latest";

/// Replaces the app and restarts it, so it only returns if that did not work.
pub fn install(version: &str) -> Result<(), String> {
    let brew = Path::new("/opt/homebrew/bin/brew");
    // Homebrew does not find an installed cask by its full name here.
    let installed = || run(brew, &["list", "--cask", "--versions", "eay-notch"]);
    if !brew.is_file() || installed().is_err() {
        run(Path::new("/usr/bin/open"), &[PAGE])?;
        return Err("This copy is not from Homebrew. Download the new version from the page that just opened.".into());
    }
    run(brew, &["update"])?;

    // Homebrew may quit the notch half way. It writes to a file and has its own process group, so
    // it carries on, and the helper opens the notch again once both are gone.
    let log = std::env::temp_dir().join("eay-notch-update.log");
    let out = File::create(&log).map_err(|e| e.to_string())?;
    let mut upgrade = Command::new(brew)
        .args(["upgrade", "--cask", CASK])
        .stdin(Stdio::null())
        .stderr(out.try_clone().map_err(|e| e.to_string())?)
        .stdout(out)
        .process_group(0)
        .spawn()
        .map_err(|e| e.to_string())?;
    let mut helper = Command::new("/bin/sh")
        .args(["-c", "while kill -0 $0 || kill -0 $1; do sleep 0.3; done 2>/dev/null; open -b com.eaycorp.eay-notch"])
        .args([std::process::id().to_string(), upgrade.id().to_string()])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
        .map_err(|e| e.to_string())?;

    let done = upgrade.wait().map_err(|e| e.to_string())?.success();
    if done && installed().is_ok_and(|v| v.split_whitespace().any(|word| word == version)) {
        std::process::exit(0);
    }
    let _ = helper.kill();
    let _ = helper.wait();
    if done {
        return Err(format!("Homebrew does not have eay-notch {version} yet. Try again in a few minutes."));
    }
    let log = std::fs::read_to_string(&log).unwrap_or_default();
    let reason = log.lines().rev().find(|l| l.starts_with("Error")).unwrap_or("Run it in a terminal to see why.");
    Err(format!("Homebrew could not update eay-notch. {reason}"))
}
