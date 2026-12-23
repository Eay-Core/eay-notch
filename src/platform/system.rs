//! Lightweight macOS system helpers for the notch Tools & Timer tabs.
//! All shell calls are run off the UI thread.

use std::io::Write;
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;

/// Compact battery snapshot parsed from `pmset -g batt`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct BatteryInfo {
    pub percent: u8,
    pub charging: bool,
}

/// Quick actions exposed in the Tools tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum QuickAction {
    Screenshot,
    OpenTerminal,
    ToggleMute,
    LockScreen,
}

/// Reads current battery percentage & charging status on macOS.
pub fn read_battery() -> Option<BatteryInfo> {
    let out = Command::new("pmset").args(["-g", "batt"]).output().ok()?;
    if !out.status.success() {
        return None;
    }
    parse_pmset(&String::from_utf8_lossy(&out.stdout))
}

fn parse_pmset(stdout: &str) -> Option<BatteryInfo> {
    for line in stdout.lines() {
        if !line.contains('%') {
            continue;
        }
        let pct_token = line.split_whitespace().find(|t| t.contains('%'))?;
        let digits: String = pct_token.chars().take_while(|c| c.is_ascii_digit()).collect();
        let percent: u8 = digits.parse().ok()?;
        let lower = line.to_lowercase();
        let charging = !lower.contains("discharging")
            && (lower.contains("ac power")
                || lower.contains(" charging;")
                || lower.contains(" charged;"));
        return Some(BatteryInfo { percent, charging });
    }
    None
}

/// Copies UTF-8 text to the macOS clipboard using `pbcopy`.
pub fn pbcopy(text: &str) -> Result<(), String> {
    let mut child = Command::new("pbcopy")
        .stdin(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err("pbcopy failed".into())
    }
}

/// Reads UTF-8 text from the macOS clipboard using `pbpaste`.
pub fn pbpaste() -> Result<String, String> {
    let out = Command::new("pbpaste").output().map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).to_string())
    } else {
        Err("pbpaste failed".into())
    }
}

/// Shows a native macOS notification banner.
pub fn notify(title: &str, body: &str) {
    let safe_title = title.replace('"', "'");
    let safe_body = body.replace('"', "'");
    let script = format!("display notification \"{safe_body}\" with title \"{safe_title}\"");
    let _ = Command::new("osascript").args(["-e", &script]).spawn();
}

/// Executes a quick system action in the background.
pub fn run_quick_action(action: QuickAction) -> Result<String, String> {
    match action {
        QuickAction::Screenshot => {
            Command::new("screencapture")
                .args(["-i", "-c"])
                .spawn()
                .map_err(|e| e.to_string())?;
            Ok("Screenshot copied on capture".into())
        }
        QuickAction::OpenTerminal => {
            Command::new("open")
                .args(["-a", "Terminal"])
                .spawn()
                .map_err(|e| e.to_string())?;
            Ok("Opened Terminal".into())
        }
        QuickAction::ToggleMute => {
            Command::new("osascript")
                .args([
                    "-e",
                    "set volume output muted (not (output muted of (get volume settings)))",
                ])
                .spawn()
                .map_err(|e| e.to_string())?;
            Ok("Toggled audio mute".into())
        }
        QuickAction::LockScreen => {
            Command::new("osascript")
                .args([
                    "-e",
                    "tell application \"System Events\" to keystroke \"q\" using {control down, command down}",
                ])
                .spawn()
                .map_err(|e| e.to_string())?;
            Ok("Screen locked".into())
        }
    }
}

/// Keeps the Mac and its display awake until turned off or until this app ends.
pub fn set_awake(on: bool) -> Result<(), String> {
    static CAFFEINATE: Mutex<Option<Child>> = Mutex::new(None);
    let mut running = CAFFEINATE.lock().map_err(|e| e.to_string())?;
    if let Some(mut child) = running.take() {
        let _ = child.kill();
        let _ = child.wait();
    }
    if on {
        let pid = std::process::id().to_string();
        let child = Command::new("caffeinate").args(["-di", "-w", &pid]).spawn();
        *running = Some(child.map_err(|e| e.to_string())?);
    }
    Ok(())
}

/// Formats `HH:MM` local wall-clock time without external dependencies.
pub fn clock_hhmm() -> String {
    let out = Command::new("date").arg("+%H:%M").output().ok();
    if let Some(o) = out
        && o.status.success()
    {
        return String::from_utf8_lossy(&o.stdout).trim().to_string();
    }
    "--:--".into()
}

/// Formats seconds as `MM:SS`.
pub fn format_timer(secs: u32) -> String {
    format!("{:02}:{:02}", secs / 60, secs % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_pmset_battery_output() {
        let sample = "Now drawing from 'Battery Power'\n -InternalBattery-0 (id=123)\t82%; discharging; 5:12 remaining present: true\n";
        let info = parse_pmset(sample).unwrap();
        assert_eq!(info.percent, 82);
        assert!(!info.charging);

        let ac = "Now drawing from 'AC Power'\n -InternalBattery-0 (id=123)\t96%; charging; 0:20 remaining present: true\n";
        let info2 = parse_pmset(ac).unwrap();
        assert_eq!(info2.percent, 96);
        assert!(info2.charging);
    }

    #[test]
    fn formats_timer_mmss() {
        assert_eq!(format_timer(1500), "25:00");
        assert_eq!(format_timer(65), "01:05");
        assert_eq!(format_timer(0), "00:00");
    }
}
