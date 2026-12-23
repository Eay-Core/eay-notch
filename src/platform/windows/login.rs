//! Opens the app at login through the user's `Run` key, which Windows lists under
//! Settings > Apps > Startup.

use super::wide;
use windows::Win32::Foundation::ERROR_FILE_NOT_FOUND;
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_BINARY, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW,
    RegSetKeyValueW,
};
use windows::core::PCWSTR;

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
/// Where Windows keeps what the user switched off in Settings or Task Manager.
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
const NAME: &str = "eay-notch";

pub fn is_on() -> bool {
    has_entry() && !is_switched_off()
}

fn has_entry() -> bool {
    let (key, name) = (wide(RUN), wide(NAME));
    // SAFETY: both strings are null-terminated, and no data is asked for.
    unsafe { RegGetValueW(HKEY_CURRENT_USER, PCWSTR(key.as_ptr()), PCWSTR(name.as_ptr()), RRF_RT_REG_SZ, None, None, None) }
        .is_ok()
}

fn is_switched_off() -> bool {
    let (key, name) = (wide(APPROVED), wide(NAME));
    let mut data = [0_u8; 12];
    let mut len = data.len() as u32;
    // SAFETY: `len` is the size of `data`, and both strings are null-terminated.
    let found = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(key.as_ptr()),
            PCWSTR(name.as_ptr()),
            RRF_RT_REG_BINARY,
            None,
            Some(data.as_mut_ptr().cast()),
            Some(&mut len),
        )
    };
    // Even numbers mean on, odd ones mean the user turned it off.
    found.is_ok() && data[0] & 1 == 1
}

/// Returns the state Windows ended up with.
pub fn set(on: bool) -> Result<bool, String> {
    let (key, name) = (wide(RUN), wide(NAME));
    let (key, name) = (PCWSTR(key.as_ptr()), PCWSTR(name.as_ptr()));
    if on {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let command = wide(&format!("\"{}\"", exe.display()));
        // SAFETY: the length is that of `command` in bytes, its null included.
        let done = unsafe {
            RegSetKeyValueW(HKEY_CURRENT_USER, key, name, REG_SZ.0, Some(command.as_ptr().cast()), size_of_val(&*command) as u32)
        };
        done.ok().map_err(|e| e.message())?;
        if is_switched_off() {
            return Err("Allow eay-notch in Settings > Apps > Startup, then try again.".into());
        }
    } else {
        // SAFETY: both strings are null-terminated.
        let done = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key, name) };
        if done != ERROR_FILE_NOT_FOUND {
            done.ok().map_err(|e| e.message())?;
        }
    }
    Ok(on)
}
