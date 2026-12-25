//! Covers, and the background and colour that the Music tab takes from them.

use crate::core::brand::main_color;
use crate::core::shelf::thumbnail;

const SOFT: usize = 48;
/// White text at 60% still has a contrast of 4.5:1 on this brightness.
const MAX_LIGHT: f32 = 0.038;

/// RGBA pixels.
#[derive(Debug, PartialEq, Eq, Hash)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

#[derive(Debug, PartialEq, Eq, Hash)]
pub struct Cover {
    pub picture: Picture,
    /// The colours of the cover, soft and dark enough for white text.
    pub backdrop: Picture,
    /// Its main colour, bright enough to see on `backdrop`. `None` for black and white.
    pub color: Option<[u8; 3]>,
}

impl Cover {
    pub fn new(width: u32, height: u32, pixels: &[u8]) -> Self {
        let small = |max| {
            let (width, height, pixels) = thumbnail(width, height, pixels, max);
            Picture { width, height, pixels }
        };
        let picture = small(320);
        Self { color: main_color(&picture.pixels), backdrop: backdrop(&small(12)), picture }
    }
}

fn backdrop(cover: &Picture) -> Picture {
    let (w, h) = (cover.width as usize, cover.height as usize);
    let mut px: Vec<[f32; 3]> = (0..SOFT * SOFT)
        .map(|i| {
            let at = (i / SOFT * h / SOFT * w + i % SOFT * w / SOFT) * 4;
            [0, 1, 2].map(|c| f32::from(cover.pixels[at + c]))
        })
        .collect();
    // Three box blurs look like one round blur.
    for _ in 0..3 {
        px = blur(&blur(&px, 1), SOFT);
    }
    for p in &mut px {
        // Mixing took the colour out, so put some back.
        let grey = (p[0] + p[1] + p[2]) / 3.0;
        *p = p.map(|v| (grey + (v - grey) * 1.6).clamp(0.0, 255.0));
    }
    let brightest = px.iter().map(light).fold(0.0, f32::max);
    // `light` grows with about the 2.4th power of the values. A little less is on the safe side.
    let dim = (MAX_LIGHT / brightest.max(MAX_LIGHT)).powf(0.5).min(0.8);
    let pixels = px.into_iter().flat_map(|p| {
        let [r, g, b] = p.map(|v| (v * dim) as u8);
        [r, g, b, 255]
    });
    Picture { width: SOFT as u32, height: SOFT as u32, pixels: pixels.collect() }
}

/// Averages each pixel with its neighbours along one axis. `step` is the distance between them.
fn blur(px: &[[f32; 3]], step: usize) -> Vec<[f32; 3]> {
    const REACH: isize = 5;
    (0..px.len())
        .map(|i| {
            let at = (i / step % SOFT) as isize;
            let mut sum = [0.0; 3];
            for d in -REACH..=REACH {
                let near = (at + d).clamp(0, SOFT as isize - 1) - at;
                let p = px[i.wrapping_add_signed(near * step as isize)];
                sum = [sum[0] + p[0], sum[1] + p[1], sum[2] + p[2]];
            }
            sum.map(|v| v / (2 * REACH + 1) as f32)
        })
        .collect()
}

/// Relative luminance as WCAG defines it.
fn light(rgb: &[f32; 3]) -> f32 {
    let [r, g, b] = rgb.map(|v| {
        let v = v / 255.0;
        if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    });
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_can_be_read_on_every_cover() {
        let one = |rgb: [u8; 3]| [rgb[0], rgb[1], rgb[2], 255].repeat(64 * 64);
        let mixed: Vec<u8> = (0..64_u32 * 64).flat_map(|i| [(i % 64 * 4) as u8, 255, (i / 64 * 4) as u8, 255]).collect();
        for pixels in [one([255; 3]), one([255, 255, 0]), one([0; 3]), one([10, 20, 200]), mixed] {
            let cover = Cover::new(64, 64, &pixels);
            for p in cover.backdrop.pixels.chunks_exact(4) {
                let below = [0, 1, 2].map(|c| f32::from(p[c]));
                let text = below.map(|v| v * 0.4 + 255.0 * 0.6);
                let contrast = (light(&text) + 0.05) / (light(&below) + 0.05);
                assert!(contrast >= 4.5, "{contrast} on {below:?}");
            }
        }
    }

    #[test]
    fn the_backdrop_keeps_the_colours_where_they_were() {
        let pixels: Vec<u8> = (0..90 * 60).flat_map(|i| if i % 90 < 45 { [220, 30, 30, 255] } else { [30, 30, 220, 255] }).collect();
        let cover = Cover::new(90, 60, &pixels);
        assert_eq!(cover.backdrop.pixels.len(), SOFT * SOFT * 4);
        let row = &cover.backdrop.pixels[SOFT * 4 * 20..][..SOFT * 4];
        assert!(row[0] > row[2] && row[SOFT * 4 - 4] < row[SOFT * 4 - 2], "red on the left, blue on the right");
        assert!(cover.color.is_some());
    }
}
