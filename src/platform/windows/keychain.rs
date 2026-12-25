//! Secrets in the Windows Credential Manager.

use super::wide;
use windows::Win32::Security::Credentials::{
    CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredDeleteW, CredFree, CredReadW, CredWriteW,
};
use windows::core::{PCWSTR, PWSTR};

fn target(name: &str) -> Vec<u16> {
    wide(&format!("eay-notch/{name}"))
}

pub fn read(name: &str) -> Option<String> {
    let target = target(name);
    let mut found: *mut CREDENTIALW = std::ptr::null_mut();
    // SAFETY: `target` is null-terminated. Windows sets `found` to a credential that stays valid
    // until `CredFree`, and its blob has `CredentialBlobSize` bytes.
    unsafe {
        CredReadW(PCWSTR(target.as_ptr()), CRED_TYPE_GENERIC, 0, &raw mut found).ok()?;
        let blob = std::slice::from_raw_parts((*found).CredentialBlob, (*found).CredentialBlobSize as usize).to_vec();
        CredFree(found.cast());
        String::from_utf8(blob).ok()
    }
}

pub fn write(name: &str, secret: &str) -> Result<(), String> {
    let (mut target, mut user, mut blob) = (target(name), wide(name), secret.as_bytes().to_vec());
    let credential = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        TargetName: PWSTR(target.as_mut_ptr()),
        UserName: PWSTR(user.as_mut_ptr()),
        CredentialBlobSize: blob.len() as u32,
        CredentialBlob: blob.as_mut_ptr(),
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        ..CREDENTIALW::default()
    };
    // SAFETY: everything `credential` points to lives until the end of this function.
    unsafe { CredWriteW(&raw const credential, 0) }.map_err(|e| e.message())
}

pub fn delete(name: &str) -> Result<(), String> {
    let target = target(name);
    // SAFETY: `target` is null-terminated.
    unsafe { CredDeleteW(PCWSTR(target.as_ptr()), CRED_TYPE_GENERIC, 0) }.map_err(|e| e.message())
}
