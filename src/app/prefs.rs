//! Changing preferences, and what has to follow at once.

use super::Notch;
use crate::core::look::Look;
use crate::core::prefs::{AnimSpeed, AnimStyle, Prefs};
use crate::core::theme::{self, AccentSwatch, ThemePreset};
use crate::platform::{hotkey, pasteboard};
use eayui_core::spawn;

/// Variants without a value switch their preference on or off.
#[derive(Clone, PartialEq, Eq, Hash)]
pub enum PrefsMsg {
    AnimStyle(AnimStyle),
    AnimSpeed(AnimSpeed),
    CornerRadius(u16),
    HoverExpand,
    AutoCollapse,
    CollapseDelay(u64),
    ShowClock,
    ShowBattery,
    Theme(ThemePreset),
    Accent(AccentSwatch),
    LiquidGlass,
    Look(Look),
    BorderGlow,
    Shortcut,
    TuckAway,
    Reset,
}

impl Notch {
    pub(super) fn update_prefs(&mut self, msg: PrefsMsg) {
        let p = &mut self.prefs;
        match msg {
            PrefsMsg::AnimStyle(style) => p.anim_style = style,
            PrefsMsg::AnimSpeed(speed) => p.anim_speed = speed,
            PrefsMsg::CornerRadius(radius) => p.corner_radius = radius.into(),
            PrefsMsg::HoverExpand => p.hover_to_expand = !p.hover_to_expand,
            PrefsMsg::AutoCollapse => p.auto_collapse_on_leave = !p.auto_collapse_on_leave,
            PrefsMsg::CollapseDelay(ms) => p.collapse_delay_ms = ms,
            PrefsMsg::ShowClock => p.show_clock = !p.show_clock,
            PrefsMsg::ShowBattery => p.show_battery = !p.show_battery,
            PrefsMsg::Theme(preset) => {
                p.theme_preset = preset;
                self.rebuild_theme();
            }
            PrefsMsg::Accent(accent) => {
                p.accent = accent;
                self.rebuild_theme();
            }
            PrefsMsg::LiquidGlass => {
                p.liquid_glass = !p.liquid_glass;
                self.sync_glass();
            }
            PrefsMsg::Look(look) => {
                p.look = look;
                self.sync_glass();
            }
            PrefsMsg::BorderGlow => p.border_glow = !p.border_glow,
            PrefsMsg::Shortcut => {
                p.shortcut = !p.shortcut;
                self.sync_shortcut();
            }
            PrefsMsg::TuckAway => p.tuck_away = !p.tuck_away,
            PrefsMsg::Reset => {
                *p = Prefs::default();
                pasteboard::set_watching(p.clipboard_history);
                self.rebuild_theme();
                self.sync_shortcut();
                self.feedback = Some("Preferences reset".into());
            }
        }
        self.save_prefs();
    }

    fn rebuild_theme(&mut self) {
        self.theme = theme::build_theme(self.prefs.theme_preset, self.prefs.accent);
        self.sync_glass();
    }

    /// Two apps cannot have the same shortcut, so claiming it can fail.
    pub(super) fn sync_shortcut(&mut self) {
        if let Err(e) = hotkey::set(self.prefs.shortcut) {
            self.prefs.shortcut = false;
            self.error = Some(e);
        }
    }

    pub(super) fn save_prefs(&self) {
        let p = self.prefs.clone();
        spawn(move || p.save());
    }
}
