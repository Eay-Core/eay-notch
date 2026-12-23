//! Built-in notch themes, accent swatches, and the colours derived from them.

use eayui_core::{EayTheme, Rgba};
use serde::{Deserialize, Serialize};

/// Selectable notch theme presets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum ThemePreset {
    #[default]
    LiquidGlass,
    Aurora,
    Midnight,
    Sunset,
    Cyber,
    Graphite,
    Oled,
    FrostLight,
}

/// Colours of one preset: panel gradient `top` to `bottom`, and the `tint` of its glass.
#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub top: Rgba,
    pub bottom: Rgba,
    pub tint: Rgba,
}

const fn palette(top: [u8; 3], bottom: [u8; 3], tint: [u8; 3]) -> Palette {
    Palette {
        top: Rgba::rgba8(top[0], top[1], top[2], 255),
        bottom: Rgba::rgba8(bottom[0], bottom[1], bottom[2], 255),
        tint: Rgba::rgba8(tint[0], tint[1], tint[2], 255),
    }
}

impl ThemePreset {
    pub const ALL: [ThemePreset; 8] = [
        ThemePreset::LiquidGlass,
        ThemePreset::Aurora,
        ThemePreset::Midnight,
        ThemePreset::Sunset,
        ThemePreset::Cyber,
        ThemePreset::Graphite,
        ThemePreset::Oled,
        ThemePreset::FrostLight,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ThemePreset::LiquidGlass => "Neutral",
            ThemePreset::Aurora => "Aurora",
            ThemePreset::Midnight => "Midnight",
            ThemePreset::Sunset => "Sunset",
            ThemePreset::Cyber => "Cyber",
            ThemePreset::Graphite => "Graphite",
            ThemePreset::Oled => "OLED",
            ThemePreset::FrostLight => "Frost Light",
        }
    }

    pub fn is_light(self) -> bool {
        matches!(self, ThemePreset::FrostLight)
    }

    pub fn palette(self) -> Palette {
        match self {
            ThemePreset::LiquidGlass => palette([18, 19, 22], [12, 13, 15], [148, 156, 170]),
            ThemePreset::Aurora => palette([6, 16, 20], [15, 10, 26], [16, 185, 129]),
            ThemePreset::Midnight => palette([8, 12, 26], [5, 7, 16], [59, 130, 246]),
            ThemePreset::Sunset => palette([22, 12, 20], [12, 8, 16], [249, 115, 22]),
            ThemePreset::Cyber => palette([5, 9, 12], [5, 14, 13], [6, 182, 212]),
            ThemePreset::Graphite => palette([20, 21, 25], [12, 13, 16], [90, 98, 112]),
            ThemePreset::Oled => palette([0, 0, 0], [4, 5, 7], [0, 0, 0]),
            ThemePreset::FrostLight => palette([236, 241, 250], [216, 226, 242], [255, 255, 255]),
        }
    }
}

/// Selectable accent colour swatches.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum AccentSwatch {
    #[default]
    Emerald,
    Sky,
    Violet,
    Amber,
    Rose,
    Silver,
}

impl AccentSwatch {
    pub const ALL: [AccentSwatch; 6] = [
        AccentSwatch::Emerald,
        AccentSwatch::Sky,
        AccentSwatch::Violet,
        AccentSwatch::Amber,
        AccentSwatch::Rose,
        AccentSwatch::Silver,
    ];

    pub fn label(self) -> &'static str {
        match self {
            AccentSwatch::Emerald => "Emerald",
            AccentSwatch::Sky => "Sky",
            AccentSwatch::Violet => "Violet",
            AccentSwatch::Amber => "Amber",
            AccentSwatch::Rose => "Rose",
            AccentSwatch::Silver => "Silver",
        }
    }

    pub fn color(self) -> Rgba {
        match self {
            AccentSwatch::Emerald => Rgba::rgba8(16, 185, 129, 255),
            AccentSwatch::Sky => Rgba::rgba8(56, 189, 248, 255),
            AccentSwatch::Violet => Rgba::rgba8(139, 92, 246, 255),
            AccentSwatch::Amber => Rgba::rgba8(245, 158, 11, 255),
            AccentSwatch::Rose => Rgba::rgba8(244, 63, 94, 255),
            AccentSwatch::Silver => Rgba::rgba8(203, 213, 225, 255),
        }
    }
}

/// Builds the `EayTheme`. Fills are translucent so they read as part of the glass below.
pub fn build_theme(preset: ThemePreset, accent: AccentSwatch) -> EayTheme {
    let light = preset.is_light();
    let mut t = if light { EayTheme::light() } else { EayTheme::dark() };
    let c = &mut t.colors;
    let base = if light { Rgba::rgba8(15, 23, 42, 255) } else { Rgba::rgba8(255, 255, 255, 255) };
    // eayui clears the window with this colour. Metal expects premultiplied alpha, so only
    // black is see-through at zero alpha.
    c.canvas = Rgba::rgba8(0, 0, 0, 0);
    c.surface = base.with_alpha(0.08);
    c.elevated = base.with_alpha(0.14);
    c.hover = base.with_alpha(0.18);
    c.border = base.with_alpha(0.10);
    c.border_strong = base.with_alpha(0.20);
    c.text = base;
    c.text_secondary = base.with_alpha(0.88);
    c.text_muted = base.with_alpha(0.78);
    c.accent = accent.color();
    c.accent_subtle = accent.color().with_alpha(0.18);
    t
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn themes_never_paint_over_the_glass() {
        for preset in ThemePreset::ALL {
            let t = build_theme(preset, AccentSwatch::Sky);
            assert_eq!(t.colors.canvas, Rgba::rgba8(0, 0, 0, 0));
            assert_eq!(t.colors.accent, AccentSwatch::Sky.color());
        }
    }
}
