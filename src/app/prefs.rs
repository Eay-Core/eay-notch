//! The settings window, changing preferences, and what has to follow at once.

use super::{Msg, Notch};
use crate::core::look::Look;
use crate::core::music::{Backdrop, CoverStyle, RecordKind, WordMotion};
use crate::core::prefs::{AnimSpeed, AnimStyle, Prefs};
use crate::core::theme::{self, AccentSwatch, ThemePreset};
use crate::platform::{SETTINGS_SIZE, SETTINGS_TITLE, hotkey, pasteboard, window};
use eayui_core::{UiArena, WindowConfig, spawn};
use std::time::Duration;

/// Pages of the settings window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Page {
    #[default]
    General,
    Appearance,
    Music,
    GitHub,
    Updates,
}

/// Variants without a value switch their preference on or off.
#[derive(Clone, PartialEq, Eq, Hash)]
pub enum PrefsMsg {
    /// Opens the settings window, or brings it forward.
    Open,
    Raise,
    Page(Page),
    Preview,
    PreviewEnd,
    AnimStyle(AnimStyle),
    AnimSpeed(AnimSpeed),
    CornerRadius(u16),
    HoverExpand,
    AutoCollapse,
    CollapseDelay(u64),
    ShowClock,
    ShowBattery,
    ShowTokens,
    Face,
    TellDone,
    Theme(ThemePreset),
    Accent(AccentSwatch),
    LiquidGlass,
    Look(Look),
    BorderGlow,
    Words(WordMotion),
    Cover(CoverStyle),
    Record(RecordKind),
    Backdrop(Backdrop),
    Shortcut,
    TuckAway,
    Reset,
}

impl Notch {
    pub(super) fn update_prefs(&mut self, msg: PrefsMsg) {
        let p = &mut self.prefs;
        match msg {
            PrefsMsg::Open => {
                if self.notch_update().or(self.gateway_update()).is_some() {
                    self.page = Page::Updates;
                }
                return self.show_settings();
            }
            PrefsMsg::Raise => return window::raise_settings(!p.theme_preset.is_light()),
            PrefsMsg::Page(page) => return self.show_page(page),
            PrefsMsg::Preview => {
                self.set_expanded(true);
                return self.later(Duration::from_millis(1_400), Msg::Prefs(PrefsMsg::PreviewEnd));
            }
            PrefsMsg::PreviewEnd => {
                if !self.hovering {
                    self.set_expanded(false);
                }
                return;
            }
            PrefsMsg::AnimStyle(style) => p.anim_style = style,
            PrefsMsg::AnimSpeed(speed) => p.anim_speed = speed,
            PrefsMsg::CornerRadius(radius) => p.corner_radius = radius.into(),
            PrefsMsg::HoverExpand => p.hover_to_expand = !p.hover_to_expand,
            PrefsMsg::AutoCollapse => p.auto_collapse_on_leave = !p.auto_collapse_on_leave,
            PrefsMsg::CollapseDelay(ms) => p.collapse_delay_ms = ms,
            PrefsMsg::ShowClock => p.show_clock = !p.show_clock,
            PrefsMsg::ShowBattery => p.show_battery = !p.show_battery,
            PrefsMsg::ShowTokens => {
                p.show_tokens = !p.show_tokens;
                self.load_tokens();
            }
            PrefsMsg::Face => p.face = !p.face,
            PrefsMsg::TellDone => p.tell_done = !p.tell_done,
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
            PrefsMsg::Words(motion) => p.words = motion,
            PrefsMsg::Cover(style) => p.cover = style,
            PrefsMsg::Record(kind) => p.record = kind,
            PrefsMsg::Backdrop(backdrop) => p.backdrop = backdrop,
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

    pub(super) fn show_page(&mut self, page: Page) {
        self.page = page;
        self.feedback = None;
        if page == Page::GitHub {
            self.load_login();
        }
    }

    pub(super) fn show_settings(&mut self) {
        self.feedback = None;
        self.check_service();
        let Some(handle) = self.handle.clone() else {
            return;
        };
        if self.settings.is_none() {
            let (w, h) = SETTINGS_SIZE;
            let config = WindowConfig::new().title(SETTINGS_TITLE).size(w.into(), h.into()).resizable(false).transparent(true);
            match handle.open_window(config) {
                Ok(key) => self.settings = Some(key),
                Err(e) => self.error = Some(e.to_string()),
            }
        }
        // The panel would be in front of the window.
        self.set_expanded(false);
        handle.dispatch(Msg::Prefs(PrefsMsg::Raise));
    }

    pub(super) fn close_settings(&mut self) {
        if let (Some(handle), Some(key)) = (&self.handle, self.settings) {
            handle.close_window(key);
        }
    }

    /// Whether `arena` belongs to the settings window. The island must not follow its frames.
    // shortcut: eayui does not tell `on_frame` which window it draws, so the width has to. Use the
    // window key once `on_frame` gets it.
    pub(super) fn is_settings_frame(&self, arena: &UiArena) -> bool {
        self.settings.is_some() && (arena.viewport_width - SETTINGS_SIZE.0).abs() < 2.0
    }

    /// Sends `msg` after `delay`.
    pub(super) fn later(&self, delay: Duration, msg: Msg) {
        if let Some(handle) = self.handle.clone() {
            spawn(move || {
                std::thread::sleep(delay);
                handle.dispatch(msg);
            });
        }
    }

    fn rebuild_theme(&mut self) {
        self.theme = theme::build_theme(self.prefs.theme_preset, self.prefs.accent);
        self.sync_glass();
        if self.settings.is_some() {
            window::raise_settings(!self.prefs.theme_preset.is_light());
        }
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
