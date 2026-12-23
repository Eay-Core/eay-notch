//! Opens the app at login through macOS, which lists it in System Settings > Login Items.

use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject};
use objc2::msg_send;
use objc2_foundation::NSError;

#[link(name = "ServiceManagement", kind = "framework")]
unsafe extern "C" {}

/// `SMAppServiceStatus`
const ENABLED: isize = 1;
const REQUIRES_APPROVAL: isize = 2;

fn service() -> Result<Retained<AnyObject>, String> {
    let class = AnyClass::get(c"SMAppService").ok_or("Needs macOS 13 or newer")?;
    // SAFETY: `+[SMAppService mainAppService]` takes nothing and returns an object.
    Ok(unsafe { msg_send![class, mainAppService] })
}

fn status(service: &AnyObject) -> isize {
    // SAFETY: `status` is an NSInteger enum property.
    unsafe { msg_send![service, status] }
}

pub fn is_on() -> bool {
    service().is_ok_and(|s| status(&s) == ENABLED)
}

/// Returns the state macOS ended up with.
pub fn set(on: bool) -> Result<bool, String> {
    let service = service()?;
    // SAFETY: both take an `NSError **` and return a BOOL, which is what `_` maps to a Result.
    let result: Result<(), Retained<NSError>> = unsafe {
        if on { msg_send![&*service, registerAndReturnError: _] } else { msg_send![&*service, unregisterAndReturnError: _] }
    };
    match (status(&service), result) {
        (REQUIRES_APPROVAL, _) if on => {
            Err("Allow eay-notch in System Settings > General > Login Items, then try again.".into())
        }
        (_, Err(e)) => Err(e.localizedDescription().to_string()),
        (now, Ok(())) => Ok(now == ENABLED),
    }
}
