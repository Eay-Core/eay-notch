//! Name, logo and colour of the companies behind the models.

use eayui_core::{Rgba, decode_rgba8};
use std::sync::Arc;

/// Provider id and its logo, from `assets/providers`.
static LOGOS: &[(&str, &[u8])] = include!(concat!(env!("OUT_DIR"), "/logos.rs"));

#[derive(Debug, PartialEq, Eq, Hash)]
pub struct Logo {
    /// Tells the logos apart.
    pub id: u64,
    pub width: u32,
    pub height: u32,
    /// RGBA.
    pub pixels: Vec<u8>,
    /// `None` for a black and white logo.
    color: Option<[u8; 3]>,
}

impl Logo {
    pub fn color(&self) -> Option<Rgba> {
        self.color.map(|[r, g, b]| Rgba::rgba8(r, g, b, 255))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Brand {
    pub name: String,
    pub logo: Option<Arc<Logo>>,
}

impl Brand {
    /// The brand of a provider of the gateway. Decodes the logo, so not on the UI thread.
    pub fn of(id: &str) -> Self {
        let (file, name) = known(id);
        let logo = LOGOS.iter().zip(0..).find(|((f, _), _)| *f == file).and_then(|((_, png), id)| {
            let (width, height, pixels) = decode_rgba8(png).ok()?;
            Some(Arc::new(Logo { id, width, height, color: main_color(&pixels), pixels }))
        });
        Self { name: name.map_or_else(|| title(id), String::from), logo }
    }
}

/// Logo file and name of `id`, where they do not follow from the id itself.
fn known(id: &str) -> (&str, Option<&str>) {
    let (file, name) = match id {
        "openai" => (id, "OpenAI"),
        "claude" => (id, "Claude"),
        "deepseek" => (id, "DeepSeek"),
        "openrouter" => (id, "OpenRouter"),
        "github" => (id, "GitHub Models"),
        "copilot" => (id, "GitHub Copilot"),
        "gemini" => (id, "Google Gemini"),
        "gemini-cli" => (id, "Gemini CLI"),
        "xai" => (id, "xAI"),
        "nvidia" => (id, "NVIDIA"),
        "minimax" => (id, "MiniMax"),
        "minimax-cn" => (id, "MiniMax (China)"),
        "minimax-code" | "minimax-code-global" => ("minimax", "MiniMax Code"),
        "sambanova" => (id, "SambaNova"),
        "siliconflow" => (id, "SiliconFlow"),
        "huggingface" => (id, "Hugging Face"),
        "azure-openai" => ("azure", "Azure OpenAI"),
        "bedrock" => (id, "AWS Bedrock"),
        "moonshot" => ("kimi", "Moonshot Kimi"),
        "dashscope" => ("qwen", "Alibaba Qwen"),
        "alicode" | "alicode-intl" => (id, "Alibaba Coding"),
        "alims-intl" => (id, "Alibaba Studio"),
        "alitp-intl" => (id, "Alibaba Token Plan"),
        "qwencloud" => (id, "QwenCloud"),
        "zai" => ("glm", "Z.ai"),
        "glm-coding" => ("glm", "GLM Coding"),
        "glm-cn" => (id, "GLM Coding (China)"),
        "opencode-zen" => ("opencode", "OpenCode Zen"),
        "opencode-go" => (id, "OpenCode Go"),
        "vercel-ai-gateway" => (id, "Vercel AI Gateway"),
        "cloudflare-ai" => (id, "Cloudflare Workers AI"),
        "byteplus" => (id, "BytePlus"),
        "xiaomi-mimo" | "xiaomi-tokenplan" => (id, "Xiaomi MiMo"),
        "kilocode" => (id, "Kilo Code"),
        "commandcode" => (id, "Command Code"),
        // An app rather than a provider, but it has the same logo.
        "claude-code" => ("claude", "Claude Code"),
        _ => return (id, None),
    };
    (file, Some(name))
}

/// `grok-cli` as `Grok Cli`.
fn title(id: &str) -> String {
    let words = id.split('-').map(|word| {
        let mut letters = word.chars();
        letters.next().map_or_else(String::new, |first| first.to_uppercase().chain(letters).collect())
    });
    words.collect::<Vec<_>>().join(" ")
}

/// The hue that covers most of the picture, bright enough to see on a dark panel.
pub fn main_color(pixels: &[u8]) -> Option<[u8; 3]> {
    const HUES: usize = 12;
    // Sum of red, green and blue, and the weight of all pixels in that part of the colour wheel.
    let mut found = [[0.0_f32; 4]; HUES];
    for p in pixels.chunks_exact(4).filter(|p| p[3] > 128) {
        let [r, g, b] = [p[0], p[1], p[2]].map(f32::from);
        let (max, min) = (r.max(g).max(b), r.min(g).min(b));
        let chroma = max - min;
        if chroma < 40.0 {
            continue;
        }
        let sector = if max == r {
            ((g - b) / chroma).rem_euclid(6.0)
        } else if max == g {
            (b - r) / chroma + 2.0
        } else {
            (r - g) / chroma + 4.0
        };
        // Half a step on, so that reds on both sides of zero stay together.
        let hue = (sector * 2.0 + 0.5) as usize % HUES;
        for (sum, v) in found[hue].iter_mut().zip([r, g, b, 1.0]) {
            *sum += v * chroma;
        }
    }
    let [r, g, b, weight] = found.into_iter().max_by(|a, b| a[3].total_cmp(&b[3]))?;
    if weight == 0.0 {
        return None;
    }
    let mean = [r, g, b].map(|v| v / weight);
    let light = 0.2126 * mean[0] + 0.7152 * mean[1] + 0.0722 * mean[2];
    let white = ((95.0 - light) / (255.0 - light)).max(0.0);
    Some(mean.map(|v| (v + (255.0 - v) * white) as u8))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_logo_can_be_drawn() {
        assert!(LOGOS.len() > 90);
        for (id, _) in LOGOS {
            assert!(Brand::of(id).logo.is_some(), "{id}");
        }
    }

    #[test]
    fn providers_have_their_own_name_logo_and_colour() {
        let color = |id: &str| Brand::of(id).logo.unwrap().color;
        let [r, g, b] = color("nvidia").unwrap();
        assert!(g > r && r > b, "NVIDIA green: {r} {g} {b}");
        let [r, g, b] = color("claude").unwrap();
        assert!(r > g && g > b, "Claude orange: {r} {g} {b}");
        assert_eq!(color("openai"), None, "black and white");
        assert_eq!(Brand::of("zai").logo, Brand::of("glm").logo);
        assert_eq!(Brand::of("grok-cli").name, "Grok Cli");
        assert_eq!(Brand::of("my-proxy"), Brand { name: "My Proxy".into(), logo: None });
    }
}
