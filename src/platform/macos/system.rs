//! Lightweight macOS system helpers for the notch Tools & Timer tabs.
//! All shell calls are run off the UI thread.

use crate::platform::{BatteryInfo, Load, QuickAction};
use std::process::{Child, Command};
use std::sync::Mutex;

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

/// Shows a native macOS notification banner.
pub fn notify(title: &str, body: &str) {
    // A backslash would let the text end the string and go on as script.
    let safe = |text: &str| text.replace('"', "'").replace('\\', "/");
    let (safe_title, safe_body) = (safe(title), safe(body));
    let script = format!("display notification \"{safe_body}\" with title \"{safe_title}\"");
    let _ = Command::new("osascript").args(["-e", &script]).spawn();
}

/// Opens a web page in the browser.
pub fn open_url(url: &str) -> Result<(), String> {
    let status = Command::new("open").arg(url).status().map_err(|e| e.to_string())?;
    if status.success() { Ok(()) } else { Err("The browser did not open".into()) }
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
        QuickAction::DarkMode => {
            let script = "tell application \"System Events\" to tell appearance preferences to set dark mode to not dark mode";
            let out = Command::new("osascript").args(["-e", script]).output().map_err(|e| e.to_string())?;
            if !out.status.success() {
                return Err("Allow eay-notch to control System Events in System Settings, Privacy & Security, Automation.".into());
            }
            Ok("Switched between light and dark".into())
        }
    }
}

/// How busy the Mac is. Takes a second.
pub fn read_load() -> Load {
    let run = |program: &str, args: &[&str]| {
        let out = Command::new(program).args(args).output().map(|o| o.stdout).unwrap_or_default();
        String::from_utf8_lossy(&out).into_owned()
    };
    Load {
        cpu: parse_cpu(&run("iostat", &["-n", "0", "-c", "2", "-w", "1"])).unwrap_or(0),
        memory: parse_memory(&run("memory_pressure", &["-Q"])).unwrap_or(0),
        free_gb: parse_free(&run("df", &["-k", "/System/Volumes/Data"])).unwrap_or(0),
    }
}

/// The last line is the last second: user, system and idle time in percent.
fn parse_cpu(out: &str) -> Option<u8> {
    let idle: u8 = out.lines().last()?.split_whitespace().nth(2)?.parse().ok()?;
    100_u8.checked_sub(idle)
}

fn parse_memory(out: &str) -> Option<u8> {
    let free: u8 = out.lines().find_map(|l| l.strip_prefix("System-wide memory free percentage:"))?.trim().trim_end_matches('%').parse().ok()?;
    100_u8.checked_sub(free)
}

fn parse_free(out: &str) -> Option<u32> {
    let kib: u64 = out.lines().nth(1)?.split_whitespace().nth(3)?.parse().ok()?;
    u32::try_from(kib * 1_024 / 1_000_000_000).ok()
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

/// Local time as `HH:MM`, and how many minutes it is ahead of UTC.
pub fn clock() -> (String, i32) {
    let out = Command::new("date").arg("+%H:%M %z").output().ok().filter(|o| o.status.success());
    out.and_then(|o| parse_clock(&String::from_utf8_lossy(&o.stdout))).unwrap_or(("--:--".into(), 0))
}

fn parse_clock(out: &str) -> Option<(String, i32)> {
    let (time, zone) = out.trim().split_once(' ')?;
    let hhmm: i32 = zone.parse().ok()?;
    Some((time.into(), hhmm / 100 * 60 + hhmm % 100))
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
    fn reads_how_busy_the_mac_is() {
        assert_eq!(parse_cpu("      cpu    load average\n us sy id   1m   5m   15m\n 24 17 58  33.54 29.14 21.56\n 19 11 70  33.54 29.14 21.56\n"), Some(30));
        assert_eq!(parse_memory("The system has 8589934592\nSystem-wide memory free percentage: 36%\n"), Some(64));
        let df = "Filesystem 1024-blocks Used Available Capacity\n/dev/disk3s1 482797652 434789464 21294904 96% 4319001 212949040 2% /System/Volumes/Data\n";
        assert_eq!(parse_free(df), Some(21));
        assert_ne!(read_load().free_gb, 0);
    }

    #[test]
    fn reads_the_clock_and_its_offset() {
        assert_eq!(parse_clock("23:05 +0530\n"), Some(("23:05".into(), 330)));
        assert_eq!(parse_clock("23:05 -0330\n"), Some(("23:05".into(), -210)));
        assert_eq!(parse_clock(""), None);
    }
}
