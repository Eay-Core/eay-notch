//! Lyrics that move along with the song. Click a line to hear it.

use crate::app::{Msg, MusicMsg, Notch};
use crate::core::music::{Control, Lyrics, WordMotion};
use crate::ui::music::{WHITE, color, faint, ink};
use eayui_core::theme::contrast::relative_luminance;
use eayui_components::{LyricsMotion, LyricsView, LyricsViewStyle};
use eayui_core::{EayTheme, NodeId, Rgba, ScrollId, UiArena, div, text_medium};

/// Of less important text. See `core::cover` for the contrast.
pub const DIM: f32 = 0.6;
const PLAIN: ScrollId = 0xEA7_6200;

pub fn view(app: &Notch, arena: &mut UiArena, t: &EayTheme, width: f32, height: f32) -> NodeId {
    let node = div().w(width).h(height).shrink_0().clip();
    match &app.music.lyrics {
        Lyrics::Synced(lines) => {
            let words = synced(app, arena, t, lines, height);
            node.child(words).build(arena)
        }
        Lyrics::Plain(text) => {
            let text = text_medium(arena, text.as_str(), faint(app, 0.86), 15.0);
            let text = div().col().w_full().shrink_0().py(20.0).pr(12.0).child(text).build(arena);
            node.col().scroll_y(PLAIN).child(text).build(arena)
        }
        _ => {
            let bars = loading(arena, ink(app), width);
            node.col().justify_center().gap(18.0).children(bars).build(arena)
        }
    }
}

fn synced(app: &Notch, arena: &mut UiArena, t: &EayTheme, lines: &[(u32, String)], height: f32) -> NodeId {
    let motion = match app.prefs.words {
        WordMotion::Line => LyricsMotion::Line,
        WordMotion::Fill => LyricsMotion::Fill,
        WordMotion::Sweep => LyricsMotion::Sweep,
        WordMotion::Ball => LyricsMotion::Ball,
        WordMotion::Wave => LyricsMotion::Wave,
        WordMotion::Pop => LyricsMotion::Pop,
        WordMotion::Type => LyricsMotion::Type,
    };
    let seconds = |ms: u32| ms as f32 / 1_000.0;
    let (sung, waiting) = colors(app);
    LyricsView::new(lines.iter().map(|(start, words)| (seconds(*start), words.as_str())), seconds(app.music.position()))
        .height(height)
        .motion(motion)
        .style(LyricsViewStyle { sung: Some(sung), waiting: Some(waiting) })
        .on_line(|i| Msg::Music(MusicMsg::Control(Control::Seek(lines[i].0))))
        .build(arena, t)
}

/// Of words that are sung and of those to come. The other lines are dimmed too, so words to come
/// keep the full ink wherever the cover has a colour for the sung ones.
fn colors(app: &Notch) -> (Rgba, Rgba) {
    let (ink, color) = (ink(app), color(app));
    if color == WHITE {
        return (ink, ink.with_alpha(DIM));
    }
    if ink == WHITE {
        return (color, ink);
    }
    // Dark enough for a light theme, also where its glass is grey. 2.2 is the gamma of the screen.
    let part = (0.05 / relative_luminance(color)).powf(1.0 / 2.2).min(1.0);
    (Rgba { r: color.r * part, g: color.g * part, b: color.b * part, a: 1.0 }, ink.with_alpha(0.8))
}

/// Where the lines will be, breathing while LRCLIB is asked.
fn loading(arena: &mut UiArena, ink: Rgba, width: f32) -> Vec<NodeId> {
    let breath = (arena.loop_phase(1.6) * std::f32::consts::TAU).sin() * 0.5 + 0.5;
    let shares = [0.62, 0.86, 0.5, 0.74];
    shares
        .iter()
        .map(|share| div().w(width * share).h(16.0).shrink_0().rounded(8.0).bg(ink.with_alpha(0.10 + 0.10 * breath)).build(arena))
        .collect()
}
