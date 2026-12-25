//! Starts, restarts and updates the `eay-gateway` every eay app on this computer shares.
//! Everything here blocks; call it off the UI thread.

use super::update::is_newer;
use minisign_verify::{PublicKey, Signature};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

const FORMULA: &str = "nannndev/tap/eay-gateway";
const BINARY: &str = if cfg!(windows) { "eay-gateway.exe" } else { "eay-gateway" };
const RELEASE: &str = "https://github.com/Eay-Core/eay-core/releases/latest/download";
/// `crates/eay-gateway/release-key.pub` in eay-core.
const RELEASE_KEY: &str = "RWRAoxzEO1JqgJDey3D2yXuKIwrvPMzlHSQzIDwUKMQtCBs0OhQDbxnj";

/// The installed `eay-gateway`. An app opened from Finder has a bare PATH, so Homebrew's folders
/// are looked at too, and then the folder every eay app installs it to.
pub fn find() -> Option<PathBuf> {
    find_in(program_dirs(), std::env::home_dir())
}

/// Where programs of the user are.
pub(super) fn program_dirs() -> impl Iterator<Item = PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let brew: &[&str] = if cfg!(windows) { &[] } else { &["/opt/homebrew/bin", "/usr/local/bin"] };
    std::env::split_paths(&path).chain(brew.iter().map(PathBuf::from)).collect::<Vec<_>>().into_iter()
}

fn find_in(dirs: impl Iterator<Item = PathBuf>, home: Option<PathBuf>) -> Option<PathBuf> {
    dirs.chain(home.map(|h| shared_dir(&h))).map(|dir| dir.join(BINARY)).find(|bin| bin.is_file())
}

fn shared_dir(home: &Path) -> PathBuf {
    home.join(".eay-gateway").join("bin")
}

/// Downloads the latest release to the folder every eay app looks in, then starts it.
pub fn install() -> Result<(), String> {
    let dir = shared_dir(&std::env::home_dir().ok_or("Your home folder is unknown")?);
    std::fs::create_dir_all(&dir).map_err(|e| format!("Cannot write to {}: {e}", dir.display()))?;
    let arch = std::env::consts::ARCH;
    let asset = if cfg!(windows) { format!("eay-gateway-{arch}-pc-windows-msvc.exe") } else { format!("eay-gateway-{arch}-apple-darwin") };

    let signature = download(&format!("{asset}.minisig"))
        .map_err(|e| format!("Could not get the signature of eay-gateway, so nothing was installed. {e}"))?;
    let binary = download(&asset)?;
    verify(&binary, &String::from_utf8_lossy(&signature), RELEASE_KEY)?;

    // Under another name until it is complete, so no app ever finds half a gateway.
    let part = dir.join(format!(".{}-{BINARY}", std::process::id()));
    let placed = place(&part, &binary, &dir.join(BINARY));
    if placed.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    placed?;
    start()
}

fn place(part: &Path, binary: &[u8], target: &Path) -> Result<(), String> {
    std::fs::write(part, binary).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    std::fs::set_permissions(part, std::os::unix::fs::PermissionsExt::from_mode(0o755)).map_err(|e| e.to_string())?;
    run(part, &["--version"])?;
    std::fs::rename(part, target).map_err(|e| e.to_string())
}

/// The signature covers every byte, so there is nothing left for a checksum to find.
fn verify(binary: &[u8], signature: &str, key: &str) -> Result<(), String> {
    let key = PublicKey::from_base64(key).map_err(|e| e.to_string())?;
    Signature::decode(signature)
        .and_then(|s| key.verify(binary, &s, false))
        .map_err(|_| "The download is not signed by eay-core, so nothing was installed.".into())
}

/// Uses the `curl` that comes with macOS and Windows, because this app has no TLS of its own.
pub(in crate::platform) fn curl(args: &[&str]) -> Result<Vec<u8>, String> {
    curl_with(args, "")
}

/// `input` is for `-K -`: options that other programs must not see.
pub(super) fn curl_with(args: &[&str], input: &str) -> Result<Vec<u8>, String> {
    let curl = if cfg!(windows) {
        let root = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
        Path::new(&root).join("System32").join("curl.exe")
    } else {
        "/usr/bin/curl".into()
    };
    feed(&curl, &[&["--proto", "=https", "--connect-timeout", "15"], args].concat(), input)
}

fn download(asset: &str) -> Result<Vec<u8>, String> {
    curl(&["-fsSL", &format!("{RELEASE}/{asset}")])
}

/// Starts the gateway. It outlives the notch and stops by itself after 30 minutes without
/// requests. Returns once it has stayed up for four seconds, which is longer than the notch waits
/// between connection attempts.
pub fn start() -> Result<(), String> {
    let bin = find().ok_or("eay-gateway is not installed")?;
    let mut command = quiet_command(&bin);
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    let mut child = command
        .args(["--idle-exit", "30"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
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

/// Installs the newest version and switches to it. A gateway that did not come from Homebrew does
/// that itself, and restarts once no agent is working. `running` is the version that answers on
/// `port` now, and `wanted` the newest one, if known. Returns what to tell the user.
pub fn update(running: Option<String>, wanted: Option<String>, port: &str) -> Result<String, String> {
    let bin = find().ok_or("eay-gateway is not installed")?;
    let brew = bin.with_file_name("brew");
    if !brew.is_file() {
        return Ok(run(&bin, &["update"])?.trim().into());
    }
    run(&brew, &["update"])?;
    run(&brew, &["upgrade", FORMULA])?;
    let version = run(&bin, &["--version"])?;
    let version = version.trim().trim_start_matches("eay-gateway ");
    if let Some(wanted) = wanted.filter(|w| is_newer(w, version)) {
        // A release is on GitHub some minutes before Homebrew has it.
        return Err(format!("Homebrew does not have eay-gateway {wanted} yet. Try again in a few minutes."));
    }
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

/// Without the console window that Windows would open for it.
fn quiet_command(program: &Path) -> Command {
    #[cfg_attr(unix, allow(unused_mut))]
    let mut command = Command::new(program);
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        std::os::windows::process::CommandExt::creation_flags(&mut command, CREATE_NO_WINDOW);
    }
    command
}

pub(super) fn run(program: &Path, args: &[&str]) -> Result<String, String> {
    feed(program, args, "").map(|out| String::from_utf8_lossy(&out).into_owned())
}

/// Runs a program with `input` as its stdin, and returns what it writes.
pub(super) fn feed(program: &Path, args: &[&str], input: &str) -> Result<Vec<u8>, String> {
    let mut command = quiet_command(program);
    let mut child = command
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    if let Some(mut stdin) = child.stdin.take() {
        // A program that ended early says why itself.
        let _ = stdin.write_all(input.as_bytes());
    }
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    if out.status.success() {
        return Ok(out.stdout);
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
            std::fs::write(dir.join(BINARY), "").unwrap();
        }
        let find = |dirs: &[&PathBuf]| find_in(dirs.iter().map(|d| (*d).clone()), Some(home.clone()));
        assert_eq!(find(&[&brew]), Some(brew.join(BINARY)));
        assert_eq!(find(&[]), Some(shared.join(BINARY)));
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

    #[test]
    fn only_a_download_signed_with_the_release_key_is_accepted() {
        // The example from the minisign documentation.
        let key = "RWQf6LRCGA9i53mlYecO4IzT51TGPpvWucNSCh1CBM0QTaLn73Y7GFO3";
        let signature = "untrusted comment: signature from minisign secret key
RUQf6LRCGA9i559r3g7V1qNyJDApGip8MfqcadIgT9CuhV3EMhHoN1mGTkUidF/z7SrlQgXdy8ofjb7bNJJylDOocrCo8KLzZwo=
trusted comment: timestamp:1556193335\tfile:test
y/rUw2y8/hOUYjZU71eHp/Wo1KZ40fGy2VJEDl34XMJM+TX48Ss/17u3IvIfbVR1FkZZSNCisQbuQY+bHwhEBg==";
        assert_eq!(verify(b"test", signature, key), Ok(()));
        assert!(verify(b"tesT", signature, key).is_err());
        assert!(verify(b"test", signature, RELEASE_KEY).is_err());
        assert!(verify(b"test", "", key).is_err());
    }
}
