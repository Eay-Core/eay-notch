//! Persistent preferences for `eay-notch` stored at `~/.config/eay-notch/prefs.json`.

use crate::core::look::Look;
use crate::core::music::{Backdrop, CoverStyle, RecordKind, WordMotion};
use crate::core::theme::{AccentSwatch, ThemePreset};
use eayui_core::Spring;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Window expand/collapse curve style.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum AnimStyle {
    #[default]
    Spring,
    Smooth,
    Snappy,
    Instant,
}

impl AnimStyle {
    pub const ALL: [AnimStyle; 4] = [
        AnimStyle::Spring,
        AnimStyle::Smooth,
        AnimStyle::Snappy,
        AnimStyle::Instant,
    ];

    pub fn label(self) -> &'static str {
        match self {
            AnimStyle::Spring => "Spring",
            AnimStyle::Smooth => "Smooth",
            AnimStyle::Snappy => "Snappy",
            AnimStyle::Instant => "Instant",
        }
    }
}

/// Duration preset for notch expand/collapse transitions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum AnimSpeed {
    Fast,
    #[default]
    Normal,
    Relaxed,
}

impl AnimSpeed {
    pub const ALL: [AnimSpeed; 3] = [AnimSpeed::Fast, AnimSpeed::Normal, AnimSpeed::Relaxed];

    pub fn label(self) -> &'static str {
        match self {
            AnimSpeed::Fast => "Fast",
            AnimSpeed::Normal => "Normal",
            AnimSpeed::Relaxed => "Relaxed",
        }
    }

    fn scale(self) -> f32 {
        match self {
            AnimSpeed::Fast => 0.7,
            AnimSpeed::Normal => 1.0,
            AnimSpeed::Relaxed => 1.5,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub anim_style: AnimStyle,
    pub anim_speed: AnimSpeed,
    pub hover_to_expand: bool,
    pub auto_collapse_on_leave: bool,
    pub collapse_delay_ms: u64,
    pub expand_delay_ms: u64,
    pub show_clock: bool,
    pub show_battery: bool,
    /// Tokens of today in the closed notch.
    pub show_tokens: bool,
    /// A face in the closed notch instead of a dot.
    pub face: bool,
    /// A notification when an agent is done.
    pub tell_done: bool,
    pub corner_radius: f64,
    pub theme_preset: ThemePreset,
    pub accent: AccentSwatch,
    pub liquid_glass: bool,
    pub look: Look,
    pub border_glow: bool,
    pub clipboard_history: bool,
    /// Start `eay-gateway` whenever none is running.
    pub start_gateway: bool,
    /// Open the notch with a global shortcut.
    pub shortcut: bool,
    /// Leave only a thin handle while nothing is going on. For screens without a camera housing.
    pub tuck_away: bool,
    /// Follow the music player. Off at first, because macOS then asks for permission.
    pub music: bool,
    /// Look up lyrics. This sends the title and artist of each song to LRCLIB.
    pub lyrics: bool,
    pub words: WordMotion,
    pub cover: CoverStyle,
    pub record: RecordKind,
    pub backdrop: Backdrop,
    /// More repositories whose workflow runs to show, as `owner/name`.
    pub repos: Vec<String>,
    /// Saved agent that does the tasks. `None` lets the gateway choose a model.
    pub agent: Option<String>,
    /// Id of the project the tasks work on.
    pub project: Option<String>,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            anim_style: AnimStyle::Spring,
            anim_speed: AnimSpeed::Normal,
            hover_to_expand: true,
            auto_collapse_on_leave: true,
            collapse_delay_ms: 350,
            // Windows apps have tabs and title bars under the notch, so passing by must not open it.
            expand_delay_ms: if cfg!(windows) { 250 } else { 60 },
            show_clock: true,
            show_battery: true,
            show_tokens: true,
            face: true,
            tell_done: true,
            corner_radius: 22.0,
            theme_preset: ThemePreset::LiquidGlass,
            accent: AccentSwatch::Emerald,
            liquid_glass: true,
            look: Look::default(),
            border_glow: false,
            clipboard_history: true,
            start_gateway: false,
            shortcut: false,
            tuck_away: cfg!(windows),
            music: false,
            lyrics: false,
            words: WordMotion::Fill,
            cover: CoverStyle::Sleeve,
            record: RecordKind::Classic,
            backdrop: Backdrop::Colours,
            repos: Vec::new(),
            agent: None,
            project: None,
        }
    }
}

impl Prefs {
    /// Physics of the island. The spring keeps its velocity when it is redirected mid-flight.
    pub fn spring(&self) -> Spring {
        let (duration, bounce) = match self.anim_style {
            AnimStyle::Spring => (0.48, 0.26),
            AnimStyle::Smooth => (0.44, 0.0),
            AnimStyle::Snappy => (0.28, 0.08),
            AnimStyle::Instant => (0.01, 0.0),
        };
        Spring::with_duration(duration * self.anim_speed.scale(), bounce)
    }

    fn path() -> Option<PathBuf> {
        // Tests must neither depend on the settings of whoever runs them, nor change them.
        if cfg!(test) {
            return None;
        }
        Some(std::env::home_dir()?.join(".config/eay-notch/prefs.json"))
    }

    pub fn load() -> Self {
        let Some(path) = Self::path() else {
            return Self::default();
        };
        std::fs::read_to_string(path)
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let Some(path) = Self::path() else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(path, json);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn peak(style: AnimStyle) -> f32 {
        let spring = Prefs { anim_style: style, ..Prefs::default() }.spring();
        let (mut x, mut v, mut peak) = (0.0, 0.0, 0.0_f32);
        for _ in 0..120 {
            (x, v) = spring.step(x, v, 1.0, 1.0 / 60.0);
            peak = peak.max(x);
        }
        assert!((x - 1.0).abs() < 0.01, "{style:?} settles, got {x}");
        peak
    }

    #[test]
    fn only_spring_overshoots_noticeably_and_all_settle() {
        assert!((1.01..1.15).contains(&peak(AnimStyle::Spring)));
        assert!(peak(AnimStyle::Smooth) < 1.005);
        peak(AnimStyle::Snappy);
        peak(AnimStyle::Instant);
    }

    #[test]
    fn prefs_from_older_versions_still_load() {
        let old = r#"{"anim_style":"Smooth","corner_radius":28.0,"glass_mode":false,"glass_material":"Regular","glass_style":"Thick","glass_tint":"Off","window_opacity":78}"#;
        let p: Prefs = serde_json::from_str(old).unwrap();
        assert_eq!((p.anim_style, p.corner_radius), (AnimStyle::Smooth, 28.0));
        assert!(p.liquid_glass);
    }
}
