//! The global shortcut that opens the notch from any app. Main thread only.

use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use std::cell::RefCell;

#[cfg(target_os = "macos")]
pub const LABEL: &str = "⌥ Space";
#[cfg(target_os = "macos")]
const MODIFIERS: Modifiers = Modifiers::ALT;
// Alt+Space opens the window menu on Windows.
#[cfg(windows)]
pub const LABEL: &str = "Ctrl+Alt+Space";
#[cfg(windows)]
const MODIFIERS: Modifiers = Modifiers::CONTROL.union(Modifiers::ALT);

thread_local! {
    /// Dropping the manager releases the shortcut.
    static MANAGER: RefCell<Option<GlobalHotKeyManager>> = const { RefCell::new(None) };
}

/// Calls `on_press` whenever the shortcut is pressed.
pub fn listen(on_press: impl Fn() + Send + Sync + 'static) {
    GlobalHotKeyEvent::set_event_handler(Some(move |event: GlobalHotKeyEvent| {
        if event.state == HotKeyState::Pressed {
            on_press();
        }
    }));
}

/// Claims or releases the shortcut. Fails if another app already has it.
pub fn set(on: bool) -> Result<(), String> {
    MANAGER.with_borrow_mut(|slot| {
        *slot = None;
        if on {
            let manager = GlobalHotKeyManager::new().map_err(|e| e.to_string())?;
            manager
                .register(HotKey::new(Some(MODIFIERS), Code::Space))
                .map_err(|_| format!("{LABEL} is already used by another app"))?;
            *slot = Some(manager);
        }
        Ok(())
    })
}
