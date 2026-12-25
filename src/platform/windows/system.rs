//! Battery, clock, sound and quick actions.

use crate::platform::{BatteryInfo, Load, QuickAction};
use std::process::Command;
use std::sync::Mutex;
use windows::Win32::Foundation::{CloseHandle, FILETIME, HANDLE, LPARAM, WPARAM};
use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows::Win32::System::Diagnostics::Debug::MessageBeep;
use windows::Win32::System::Power::{
    GetSystemPowerStatus, PowerCreateRequest, PowerRequestDisplayRequired,
    PowerRequestSystemRequired, PowerSetRequest, SYSTEM_POWER_STATUS,
};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, REG_DWORD, RRF_RT_REG_DWORD, RegGetValueW, RegSetKeyValueW};
use windows::Win32::System::Shutdown::LockWorkStation;
use windows::Win32::System::SystemInformation::{GetLocalTime, GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::{
    GetSystemTimes,
    POWER_REQUEST_CONTEXT_SIMPLE_STRING, REASON_CONTEXT, REASON_CONTEXT_0,
};
use windows::Win32::System::Time::{GetTimeZoneInformation, TIME_ZONE_INFORMATION};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, VK_VOLUME_MUTE, keybd_event,
};
use windows::Win32::UI::WindowsAndMessaging::{HWND_BROADCAST, MB_ICONASTERISK, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_SETTINGCHANGE};
use windows::core::{PCWSTR, PWSTR};

/// `None` on a PC without a battery.
pub fn read_battery() -> Option<BatteryInfo> {
    let mut status = SYSTEM_POWER_STATUS::default();
    // SAFETY: only writes to `status`.
    unsafe { GetSystemPowerStatus(&mut status) }.ok()?;
    battery(&status)
}

fn battery(status: &SYSTEM_POWER_STATUS) -> Option<BatteryInfo> {
    const NO_BATTERY: u8 = 128;
    // 255 stands for unknown, in both fields.
    if status.BatteryFlag & NO_BATTERY != 0 || status.BatteryLifePercent > 100 {
        return None;
    }
    Some(BatteryInfo { percent: status.BatteryLifePercent, charging: status.ACLineStatus == 1 })
}

/// The panel already opens with the news, so a sound is enough to draw attention to it.
pub fn notify(_title: &str, _body: &str) {
    // SAFETY: plays a system sound.
    let _ = unsafe { MessageBeep(MB_ICONASTERISK) };
}

/// Opens a web page in the browser.
pub fn open_url(url: &str) -> Result<(), String> {
    // It ends with an error even when it worked, so only starting it can fail.
    Command::new("explorer").arg(url).spawn().map(drop).map_err(|e| e.to_string())
}

pub fn run_quick_action(action: QuickAction) -> Result<String, String> {
    match action {
        QuickAction::Screenshot => {
            Command::new("explorer").arg("ms-screenclip:").spawn().map_err(|e| e.to_string())?;
            Ok("Screenshot copied on capture".into())
        }
        QuickAction::OpenTerminal => {
            // Windows Terminal is missing on older Windows 10. PowerShell gets its own console.
            Command::new("wt.exe")
                .spawn()
                .or_else(|_| Command::new("powershell.exe").spawn())
                .map_err(|e| e.to_string())?;
            Ok("Opened the terminal".into())
        }
        QuickAction::ToggleMute => {
            let key = VK_VOLUME_MUTE.0 as u8;
            // SAFETY: presses and releases the mute key.
            unsafe {
                keybd_event(key, 0, KEYBD_EVENT_FLAGS(0), 0);
                keybd_event(key, 0, KEYEVENTF_KEYUP, 0);
            }
            Ok("Toggled audio mute".into())
        }
        QuickAction::LockScreen => {
            // SAFETY: takes nothing and keeps nothing.
            unsafe { LockWorkStation() }.map_err(|e| e.message())?;
            Ok("Screen locked".into())
        }
        QuickAction::DarkMode => switch_theme().map(|()| "Switched between light and dark".into()),
    }
}

/// Switches apps and the taskbar between light and dark, like the Settings app does.
fn switch_theme() -> Result<(), String> {
    let key = super::wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
    let names = ["AppsUseLightTheme", "SystemUsesLightTheme"].map(super::wide);
    let (key, mut light, mut size) = (PCWSTR(key.as_ptr()), 1_u32, 4_u32);
    let news = super::wide("ImmersiveColorSet");
    // SAFETY: all strings are null-terminated, and both values are four bytes long.
    unsafe {
        // Without the value, Windows is light.
        let _ = RegGetValueW(HKEY_CURRENT_USER, key, PCWSTR(names[0].as_ptr()), RRF_RT_REG_DWORD, None, Some((&raw mut light).cast()), Some(&mut size));
        let light = u32::from(light == 0);
        for name in &names {
            RegSetKeyValueW(HKEY_CURRENT_USER, key, PCWSTR(name.as_ptr()), REG_DWORD.0, Some((&raw const light).cast()), 4).ok().map_err(|e| e.message())?;
        }
        SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0), LPARAM(news.as_ptr() as isize), SMTO_ABORTIFHUNG, 200, None);
    }
    Ok(())
}

/// How busy the PC is. Takes a second.
pub fn read_load() -> Load {
    let before = cpu_times();
    std::thread::sleep(std::time::Duration::from_secs(1));
    let now = cpu_times();
    let mut memory = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    let mut free = 0_u64;
    // SAFETY: both only write to the locals passed to them. No path means the current disk.
    unsafe {
        let _ = GlobalMemoryStatusEx(&mut memory);
        let _ = GetDiskFreeSpaceExW(PCWSTR::null(), Some(&mut free), None, None);
    }
    Load { cpu: busy(before, now), memory: memory.dwMemoryLoad as u8, free_gb: (free / 1_000_000_000) as u32 }
}

/// Idle time, and all time. The time of the kernel includes the idle time.
fn cpu_times() -> (u64, u64) {
    let mut times = [FILETIME::default(); 3];
    let [idle, kernel, user] = &mut times;
    // SAFETY: only writes to `times`.
    let _ = unsafe { GetSystemTimes(Some(idle), Some(kernel), Some(user)) };
    let [idle, kernel, user] = times.map(|t| u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime));
    (idle, kernel + user)
}

fn busy(before: (u64, u64), now: (u64, u64)) -> u8 {
    let (idle, all) = (now.0.saturating_sub(before.0), now.1.saturating_sub(before.1));
    (idle * 100).checked_div(all).map_or(0, |idle| 100 - idle.min(100) as u8)
}

/// Keeps the PC and its display awake until turned off or until this app ends.
pub fn set_awake(on: bool) -> Result<(), String> {
    /// Handle of the open power request.
    static REQUEST: Mutex<Option<isize>> = Mutex::new(None);
    let mut request = REQUEST.lock().map_err(|e| e.to_string())?;
    // SAFETY: the handle is closed once, and `reason` outlives the call that copies it.
    unsafe {
        if let Some(open) = request.take() {
            let _ = CloseHandle(HANDLE(open as *mut _));
        }
        if on {
            let mut reason = super::wide("Keep awake is on in eay-notch");
            let context = REASON_CONTEXT {
                Version: 0,
                Flags: POWER_REQUEST_CONTEXT_SIMPLE_STRING,
                Reason: REASON_CONTEXT_0 { SimpleReasonString: PWSTR(reason.as_mut_ptr()) },
            };
            let handle = PowerCreateRequest(&context).map_err(|e| e.message())?;
            *request = Some(handle.0 as isize);
            for kind in [PowerRequestSystemRequired, PowerRequestDisplayRequired] {
                PowerSetRequest(handle, kind).map_err(|e| e.message())?;
            }
        }
    }
    Ok(())
}

/// Local time as `HH:MM`, and how many minutes it is ahead of UTC.
pub fn clock() -> (String, i32) {
    const DAYLIGHT: u32 = 2;
    let mut zone = TIME_ZONE_INFORMATION::default();
    // SAFETY: only writes to `zone`.
    let (now, id) = unsafe { (GetLocalTime(), GetTimeZoneInformation(&mut zone)) };
    let extra = if id == DAYLIGHT { zone.DaylightBias } else { zone.StandardBias };
    (format!("{:02}:{:02}", now.wHour, now.wMinute), -(zone.Bias + extra))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_battery_only_where_there_is_one() {
        let status = |flag, percent, ac| SYSTEM_POWER_STATUS {
            BatteryFlag: flag,
            BatteryLifePercent: percent,
            ACLineStatus: ac,
            ..Default::default()
        };
        assert_eq!(battery(&status(8, 82, 1)), Some(BatteryInfo { percent: 82, charging: true }));
        assert_eq!(battery(&status(1, 40, 0)), Some(BatteryInfo { percent: 40, charging: false }));
        assert_eq!(battery(&status(128, 255, 1)), None);
        assert_eq!(battery(&status(255, 255, 255)), None);
    }

    #[test]
    fn reads_how_busy_the_pc_is() {
        assert_eq!((busy((0, 0), (75, 100)), busy((5, 5), (5, 5))), (25, 0));
        let load = read_load();
        assert!(load.cpu <= 100 && (1..=100).contains(&load.memory) && load.free_gb > 0, "{load:?}");
    }

    #[test]
    fn the_clock_is_a_time_of_day() {
        let (time, offset) = clock();
        assert!(time.len() == 5 && time.as_bytes()[2] == b':', "{time}");
        assert!((-12 * 60..=14 * 60).contains(&offset), "{offset}");
    }

    #[test]
    fn keep_awake_can_be_turned_on_and_off_again() {
        for on in [true, true, false, false] {
            assert_eq!(set_awake(on), Ok(()));
        }
    }
}
