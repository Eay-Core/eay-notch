//! Secrets in the login keychain, through the `security` tool like the GitHub CLI does it. An item
//! made by the app itself would ask for permission again after each update.

use crate::platform::gateway::{feed, run};
use std::path::Path;

const SECURITY: &str = "/usr/bin/security";
const SERVICE: &str = "eay-notch";

pub fn read(name: &str) -> Option<String> {
    let secret = run(Path::new(SECURITY), &["find-generic-password", "-s", SERVICE, "-a", name, "-w"]).ok()?;
    Some(secret.trim_end().into())
}

/// `secret` must not contain quotes or backslashes.
pub fn write(name: &str, secret: &str) -> Result<(), String> {
    // Through stdin, because every program can read the arguments of another.
    let command = format!("add-generic-password -U -s {SERVICE} -a {name} -w \"{secret}\"\n");
    feed(Path::new(SECURITY), &["-i"], &command)?;
    // `security -i` does not say when a command failed.
    if read(name).as_deref() == Some(secret) { Ok(()) } else { Err("The keychain did not take the token".into()) }
}

pub fn delete(name: &str) -> Result<(), String> {
    run(Path::new(SECURITY), &["delete-generic-password", "-s", SERVICE, "-a", name]).map(drop)
}
