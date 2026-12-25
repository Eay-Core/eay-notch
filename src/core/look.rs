//! What the glass looks like: ready-made looks and the settings they are made of.

use eayui_core::Rgba;
use serde::{Deserialize, Serialize};

/// A small enum shown as one row of choices.
macro_rules! choices {
    ($(#[$doc:meta])* $name:ident { $($variant:ident => $label:literal),+ $(,)? }) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
        pub enum $name { $($variant),+ }

        impl $name {
            pub const ALL: &[$name] = &[$($name::$variant),+];

            pub fn label(self) -> &'static str {
                match self { $($name::$variant => $label),+ }
            }
        }
    };
}
pub(crate) use choices;

choices! {
    /// One sheet of glass, or a separate piece for every block like Control Center.
    GlassLayout { Tiles => "Tiles", Panel => "Panel" }
}
choices! {
    /// Apple's two Liquid Glass materials. Clear bends the desktop, Regular also blurs it.
    Material { Clear => "Clear", Regular => "Regular" }
}
choices! {
    /// Strength of the accent colour in the glass.
    GlassTint { Off => "Off", Soft => "Soft", Strong => "Strong" }
}
choices! {
    /// Light caught by the edge of the glass.
    EdgeLight { Off => "Off", Soft => "Soft", Bright => "Bright" }
}
choices! {
    /// Ready-made looks.
    LookPreset {
        ControlCenter => "Control Center",
        Crystal => "Crystal",
        Tinted => "Tinted",
        Frosted => "Frosted",
        Smoke => "Smoke",
    }
}

impl GlassTint {
    fn alpha(self) -> f32 {
        match self {
            GlassTint::Off => 0.0,
            GlassTint::Soft => 0.12,
            GlassTint::Strong => 0.30,
        }
    }
}

impl EdgeLight {
    pub fn alpha(self) -> f32 {
        match self {
            EdgeLight::Off => 0.0,
            EdgeLight::Soft => 0.16,
            EdgeLight::Bright => 0.38,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    pub layout: GlassLayout,
    pub material: Material,
    /// Percent of theme colour laid over the glass. More of it makes text easier to read.
    pub darkness: u8,
    pub tint: GlassTint,
    pub edge: EdgeLight,
}

impl Look {
    pub const DARKNESS: [u8; 5] = [0, 20, 40, 60, 80];

    /// What to paint over the glass: `base` for legibility, then `accent` as the tint.
    /// Apple's own tint is strong on Clear and nearly invisible on Regular, so it is not used.
    pub fn fill(self, base: Rgba, accent: Rgba) -> Rgba {
        // The prefs file can hold any number.
        let dark = f32::from(self.darkness.min(100)) / 100.0;
        let tint = self.tint.alpha();
        let alpha = tint + dark * (1.0 - tint);
        let mix = |b: f32, a: f32| (a * tint + b * dark * (1.0 - tint)) / alpha.max(f32::EPSILON);
        Rgba { r: mix(base.r, accent.r), g: mix(base.g, accent.g), b: mix(base.b, accent.b), a: alpha }
    }
}

impl Default for Look {
    fn default() -> Self {
        LookPreset::ControlCenter.look()
    }
}

impl LookPreset {
    pub fn look(self) -> Look {
        use {EdgeLight as E, GlassLayout as L, GlassTint as T, Material as M};
        let (layout, material, darkness, tint, edge) = match self {
            LookPreset::ControlCenter => (L::Tiles, M::Regular, 40, T::Off, E::Soft),
            LookPreset::Crystal => (L::Tiles, M::Clear, 40, T::Off, E::Bright),
            LookPreset::Tinted => (L::Tiles, M::Regular, 40, T::Strong, E::Soft),
            LookPreset::Frosted => (L::Panel, M::Regular, 40, T::Soft, E::Soft),
            LookPreset::Smoke => (L::Panel, M::Regular, 80, T::Off, E::Soft),
        };
        Look { layout, material, darkness, tint, edge }
    }
}

const TILE: u64 = 0xEA771 << 40;

/// Key a glass tile is tracked under. It carries the radius, which the layout does not report.
pub fn tile_key(index: u64, radius: f32) -> u64 {
    TILE | (index & 0xFFFF) << 16 | (radius * 8.0) as u64 & 0xFFFF
}

/// Corner radius of a tracked tile, or `None` if `key` is not a tile.
pub fn tile_radius(key: u64) -> Option<f32> {
    (key & !0xFFFF_FFFF == TILE).then_some((key & 0xFFFF) as f32 / 8.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_can_be_told_apart_and_reached_by_hand() {
        for (i, a) in LookPreset::ALL.iter().enumerate() {
            assert!(Look::DARKNESS.contains(&a.look().darkness), "{}", a.label());
            assert!(LookPreset::ALL[i + 1..].iter().all(|b| a.look() != b.look()));
        }
    }

    #[test]
    fn fill_layers_the_tint_over_the_scrim() {
        let (base, accent) = (Rgba::rgba8(0, 0, 0, 255), Rgba::rgba8(255, 0, 0, 255));
        let look = Look { darkness: 0, tint: GlassTint::Off, ..Look::default() };
        assert_eq!(look.fill(base, accent).a, 0.0);
        let dark = Look { darkness: 40, ..look }.fill(base, accent);
        assert!((dark.a - 0.4).abs() < 1e-6 && dark.r == 0.0);
        let tinted = Look { tint: GlassTint::Strong, ..look }.fill(base, accent);
        assert!((tinted.a - 0.3).abs() < 1e-6 && (tinted.r - 1.0).abs() < 1e-6);
    }

    #[test]
    fn tile_keys_carry_their_radius() {
        assert_eq!(tile_radius(tile_key(3, 22.5)), Some(22.5));
        assert_ne!(tile_key(1, 22.0), tile_key(2, 22.0));
        assert_eq!(tile_radius(7), None);
    }
}
