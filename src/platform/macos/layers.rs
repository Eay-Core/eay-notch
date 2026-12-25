//! Gives back the memory of closed windows.
//!
//! wgpu 27 draws on a subclass of `CAMetalLayer` whose `dealloc` does not call the one of
//! `CAMetalLayer`, so three pictures of every closed window stay in memory: 17 MB each time the
//! settings were open. This adds the missing call.
// shortcut: wgpu 29 does it right. Delete this file once eayui uses it; the test below says when.

use objc2::runtime::{AnyClass, AnyObject, Imp, Sel};
use objc2::{ffi, msg_send, sel};
use objc2_app_kit::NSView;
use std::sync::OnceLock;

type Dealloc = unsafe extern "C-unwind" fn(*mut AnyObject, Sel);

/// What wgpu does before its layer goes away.
static ORIGINAL: OnceLock<Dealloc> = OnceLock::new();

/// Call it for every window that can close. It changes the class of the layer once.
pub fn free_when_closed(view: &NSView) {
    let Some(metal) = AnyClass::get(c"CAMetalLayer") else {
        return;
    };
    // SAFETY: only read here, on the main thread that owns the layers.
    let layers = view.layer().and_then(|l| unsafe { l.sublayers() });
    let ours = |class: &&AnyClass| class.name().to_bytes().starts_with(b"WgpuObserverLayer@") && class.superclass() == Some(metal);
    let Some(class) = layers.iter().flat_map(|l| l.iter()).map(|l| AnyObject::class(&l)).find(ours) else {
        return;
    };
    ORIGINAL.get_or_init(|| {
        // SAFETY: the class is wgpu's own and defines `dealloc` itself, so no other layer is
        // changed. Both functions have the signature of `dealloc`.
        unsafe {
            let method = ffi::class_getInstanceMethod(class, sel!(dealloc)).cast_mut();
            let before = ffi::method_setImplementation(method, std::mem::transmute::<Dealloc, Imp>(dealloc));
            std::mem::transmute::<Option<Imp>, Dealloc>(before)
        }
    });
}

unsafe extern "C-unwind" fn dealloc(this: *mut AnyObject, cmd: Sel) {
    if let (Some(original), Some(metal)) = (ORIGINAL.get(), AnyClass::get(c"CAMetalLayer")) {
        // SAFETY: called once by the runtime for a layer without owners. The original does not free
        // it, and nothing touches it afterwards.
        unsafe {
            original(this, cmd);
            let _: () = msg_send![super(this, metal), dealloc];
        }
    }
}

#[cfg(test)]
mod tests {
    /// A wgpu that frees its layers itself would free them twice with this file.
    #[test]
    fn wgpu_still_needs_the_missing_call() {
        let lock = include_str!("../../../Cargo.lock");
        assert!(lock.contains("name = \"wgpu-hal\"\nversion = \"27.0.4\""), "see the top of layers.rs");
    }
}
