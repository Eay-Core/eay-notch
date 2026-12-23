//! Starts, restarts and updates the `eay-gateway` every eay app on this Mac shares.
//! Everything here blocks; call it off the UI thread.

use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

pub const INSTALL_COMMAND: &str = "brew install nannndev/tap/eay-gateway";
const FORMULA: &str = "nannndev/tap/eay-gateway";

/// The installed `eay-gateway`. An app opened from Finder has a bare PATH, so Homebrew's folders
/// are looked at too, and then the folder where other eay apps install it.
pub fn find() -> Option<PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    find_in(std::env::split_paths(&path).chain(["/opt/homebrew/bin".into(), "/usr/local/bin".into()]), std::env::home_dir())
}

fn find_in(dirs: impl Iterator<Item = PathBuf>, home: Option<PathBuf>) -> Option<PathBuf> {
    dirs.chain(home.map(|h| h.join(".eay-gateway/bin"))).map(|dir| dir.join("eay-gateway")).find(|bin| bin.is_file())
}

/// Starts the gateway. It outlives the notch and stops by itself after 30 minutes without
/// requests. Returns once it has stayed up for four seconds, which is longer than the notch waits
/// between connection attempts.
pub fn start() -> Result<(), String> {
    let bin = find().ok_or("eay-gateway is not installed")?;
    let mut child = Command::new(bin)
        .args(["--idle-exit", "30"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
        .map_err(|e| e.to_string())?;
    for _ in 0..40 {
        std::thread::sleep(Duration::from_millis(100));
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            return Err(match status.code() {
                Some(3) => "Another eay-gateway is already running. Update or quit it, then try again.".into(),
                _ => format!("eay-gateway stopped right away ({status}). Run it in a terminal to see why."),
            });
        }
    }
    std::thread::spawn(move || child.wait());
    Ok(())
}

/// Installs the newest version and switches to it. `running` is the version that answers on
/// `port` now. Returns what to tell the user.
pub fn update(running: Option<String>, port: &str) -> Result<String, String> {
    let bin = find().ok_or("eay-gateway is not installed")?;
    let brew = bin.with_file_name("brew");
    if !brew.is_file() {
        return Err(format!("{} did not come from Homebrew. Update it the way you installed it.", bin.display()));
    }
    run(&brew, &["update"])?;
    run(&brew, &["upgrade", FORMULA])?;
    let version = run(&bin, &["--version"])?;
    let version = version.trim().trim_start_matches("eay-gateway ");
    if running.as_deref() == Some(version) {
        return Ok(format!("eay-gateway {version} is up to date"));
    }

    let pid = run(Path::new("/usr/sbin/lsof"), &["-t", &format!("-iTCP:{port}"), "-sTCP:LISTEN"]).unwrap_or_default();
    let pid = pid.trim();
    if !pid.is_empty() {
        let owner = run(Path::new("/bin/ps"), &["-o", "comm=", "-p", pid])?;
        if !same_install(&bin, owner.trim()) {
            return Ok(format!("eay-gateway {version} is installed. Another app runs its own copy; quit that app to switch."));
        }
    }
    let service = run(&brew, &["services", "info", "eay-gateway", "--json"])?;
    if is_loaded(&service) {
        run(&brew, &["services", "restart", "eay-gateway"])?;
    } else {
        if !pid.is_empty() {
            stop(pid)?;
        }
        start()?;
    }
    Ok(format!("Now running eay-gateway {version}"))
}

/// Whether the program at `owner` is from the same Homebrew as `bin`, and not from an app bundle.
fn same_install(bin: &Path, owner: &str) -> bool {
    bin.parent().and_then(Path::parent).is_some_and(|prefix| Path::new(owner).starts_with(prefix))
}

fn is_loaded(info: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(info).is_ok_and(|v| v[0]["loaded"] == true)
}

/// A gateway waits for open event streams before it exits, so it is only asked nicely for five seconds.
fn stop(pid: &str) -> Result<(), String> {
    let kill = Path::new("/bin/kill");
    run(kill, &["-TERM", pid])?;
    for _ in 0..50 {
        std::thread::sleep(Duration::from_millis(100));
        if run(kill, &["-0", pid]).is_err() {
            return Ok(());
        }
    }
    run(kill, &["-KILL", pid])?;
    std::thread::sleep(Duration::from_millis(300));
    Ok(())
}

fn run(program: &Path, args: &[&str]) -> Result<String, String> {
    let out = Command::new(program).args(args).stdin(Stdio::null()).output().map_err(|e| e.to_string())?;
    if out.status.success() {
        return Ok(String::from_utf8_lossy(&out.stdout).into_owned());
    }
    let err = String::from_utf8_lossy(&out.stderr);
    let reason = err.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("it gave no reason");
    Err(format!("{} failed: {reason}", program.file_name().unwrap_or_default().to_string_lossy()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_shared_install_after_homebrew() {
        let home = std::env::temp_dir().join(format!("eay-notch-find-{}", std::process::id()));
        let (brew, shared) = (home.join("brew"), home.join(".eay-gateway/bin"));
        for dir in [&brew, &shared] {
            std::fs::create_dir_all(dir).unwrap();
            std::fs::write(dir.join("eay-gateway"), "").unwrap();
        }
        let find = |dirs: &[&PathBuf]| find_in(dirs.iter().map(|d| (*d).clone()), Some(home.clone()));
        assert_eq!(find(&[&brew]), Some(brew.join("eay-gateway")));
        assert_eq!(find(&[]), Some(shared.join("eay-gateway")));
        std::fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn only_a_gateway_from_the_same_homebrew_is_replaced() {
        let bin = Path::new("/opt/homebrew/bin/eay-gateway");
        for ours in ["/opt/homebrew/bin/eay-gateway", "/opt/homebrew/opt/eay-gateway/bin/eay-gateway"] {
            assert!(same_install(bin, ours), "{ours}");
        }
        for other in ["/Applications/EAY Workspace.app/Contents/MacOS/eay-core", "target/debug/eay-gateway", ""] {
            assert!(!same_install(bin, other), "{other}");
        }
    }

    #[test]
    fn reads_whether_the_homebrew_service_is_loaded() {
        assert!(is_loaded(r#"[{"name":"eay-gateway","running":true,"loaded":true}]"#));
        assert!(!is_loaded(r#"[{"name":"eay-gateway","running":false,"loaded":false}]"#));
        assert!(!is_loaded(""));
    }
}
