//! Music tab: the song on a stage in the colours of its cover, with the lyrics beside it.

use crate::app::{Msg, MusicMsg, Notch};
use crate::core::cover::Picture;
use crate::core::music::{Backdrop, Control, CoverStyle, Lyrics, Playing, RecordKind};
use crate::platform::{PANEL_WIDTH, format_timer, player, window};
use crate::ui::controls::{card, icon, pill, tile};
use crate::ui::lyrics::{self, DIM};
use eayui_components::{CassetteStyle, CassetteTape, IconKind, VinylKind, VinylRecord, VinylStyle, ui};
use eayui_core::text::TextCut;
use eayui_core::{
    AccessRole, Accessible, CursorStyle, EayTheme, ImageFit, ImageId, NodeId, Rgba, Spring, UiArena, div,
    text_bold, text_cut, text_medium, text_no_wrap,
};

pub const LYRICS_SOURCE: &str = "Lyrics come from lrclib.net, a free collection. The notch sends it the title, artist and length of each song, and nothing about you.";

/// The images of the current song, and which song they show.
const COVER: (ImageId, u64) = (ImageId(0xEA7_C0FE), 0xEA7_6000);
const BACKDROP: (ImageId, u64) = (ImageId(0xEA7_C0FF), 0xEA7_6001);
pub const WHITE: Rgba = Rgba::rgba8(255, 255, 255, 255);
const INK: Rgba = Rgba::rgba8(16, 16, 20, 255);
const COVER_SIZE: u64 = 0xEA7_6003;
/// Side of a sleeve, as a share of its record.
const SLEEVE: f32 = 1.04;
const PADDING: f32 = 20.0;

pub fn view(app: &Notch, arena: &mut UiArena, t: &EayTheme) -> NodeId {
    let m = &app.music;
    if !app.prefs.music {
        let start = vec![pill("Show what is playing", true, Msg::Music(MusicMsg::Follow)).build(arena, t)];
        let text = "See the song, its lyrics and the buttons to control it here.";
        return empty(app, arena, t, "Music in the notch", text, start);
    }
    if let Some(problem) = &m.problem {
        return empty(app, arena, t, "The player cannot be read", problem, vec![]);
    }
    let Some(song) = &m.now else {
        let open = |name: &&'static str| pill(&format!("Open {name}"), false, Msg::Music(MusicMsg::Open(name))).build(arena, t);
        let open = m.players.iter().map(open).collect();
        return empty(app, arena, t, "Nothing is playing", player::HINT, open);
    };
    match m.lyrics {
        Lyrics::Synced(_) | Lyrics::Plain(_) | Lyrics::Loading => with_lyrics(app, arena, t, song),
        _ => alone(app, arena, t, song),
    }
}

fn empty(app: &Notch, arena: &mut UiArena, t: &EayTheme, title: &str, text: &str, actions: Vec<NodeId>) -> NodeId {
    let glyph = icon(arena, t, IconKind::Music, 26.0, t.colors.text_secondary);
    let body = ui!(arena, t =>
        Column(w_full, items_center, gap: 10.0, py: 28.0, children: [
            glyph,
            Text(title, size: t.type_scale.body, weight: SemiBold, color: t.colors.text),
            Text(text, size: t.type_scale.small, color: t.colors.text_secondary),
            Row(gap: 8.0, children: [for a in actions.into_iter() { a }])
        ])
    );
    card(app, arena, t, body)
}

/// Colour of the song: from its cover and lighter, so that it stands out from the stage. Or white.
pub fn color(app: &Notch) -> Rgba {
    let color = app.music.cover.as_ref().and_then(|c| c.color);
    color.map_or(WHITE, |rgb| {
        let [r, g, b] = rgb.map(|v| v + (255 - v) / 3);
        Rgba::rgba8(r, g, b, 255)
    })
}

/// Colour of everything on the stage: white, or dark on a light theme that shows behind it.
pub fn ink(app: &Notch) -> Rgba {
    let light = app.prefs.backdrop == Backdrop::Theme && app.prefs.theme_preset.is_light();
    if light { INK } else { WHITE }
}

/// [`ink`] for less important text, which the theme does not leave as readable as the dark stage.
pub fn faint(app: &Notch, alpha: f32) -> Rgba {
    ink(app).with_alpha(if app.prefs.backdrop == Backdrop::Theme { alpha.max(0.78) } else { alpha })
}

fn width(app: &Notch) -> f32 {
    PANEL_WIDTH - if app.is_tiled() { 0.0 } else { 36.0 }
}

/// The song on the left, its words on the right.
fn with_lyrics(app: &Notch, arena: &mut UiArena, t: &EayTheme, song: &Playing) -> NodeId {
    const HEIGHT: f32 = 316.0;
    const SIDE: f32 = 176.0;
    const GAP: f32 = 18.0;
    let cover = cover(app, arena, t, song, SIDE, 138.0);
    let cover = div().row().w_full().justify_center().child(cover).build(arena);
    let words = titles(app, arena, song, 16.0, 12.5);
    let progress = progress(app, arena, song);
    let controls = controls(app, arena, t, song, 40.0);
    let left = div().col().w(SIDE).h(HEIGHT - 2.0 * PADDING).shrink_0().justify_between().children([cover, words, progress, controls]).build(arena);
    let room = width(app) - 2.0 * PADDING - SIDE - GAP + 8.0;
    let lyrics = lyrics::view(app, arena, t, room, HEIGHT);
    // The words run to the edges of the stage, the rest keeps its distance.
    let left = div().col().shrink_0().py(PADDING).child(left).build(arena);
    let content = div().row().gap(GAP).children([left, lyrics]).build(arena);
    stage(app, arena, t, HEIGHT, content)
}

/// The song without words, with room for a larger cover.
fn alone(app: &Notch, arena: &mut UiArena, t: &EayTheme, song: &Playing) -> NodeId {
    const HEIGHT: f32 = 206.0;
    let cover = cover(app, arena, t, song, 250.0, HEIGHT - 2.0 * PADDING);
    let words = titles(app, arena, song, 23.0, 14.0);
    let progress = progress(app, arena, song);
    let controls = controls(app, arena, t, song, 44.0);
    let about = match &app.music.lyrics {
        Lyrics::Off => "Show lyrics",
        Lyrics::Instrumental => "No words in this song",
        Lyrics::Failed(_) => "Lyrics did not load",
        _ => "No lyrics found",
    };
    let off = app.music.lyrics == Lyrics::Off;
    let about_text = text_medium(arena, about, faint(app, if off { 0.95 } else { DIM }), 12.5);
    let mut about_node = div().row().items_center().h(28.0).px(if off { 12.0 } else { 0.0 }).rounded(14.0).child(about_text);
    if off {
        about_node = about_node
            .bg(ink(app).with_alpha(0.14))
            .hover_bg(ink(app).with_alpha(0.24))
            .press_scale(0.96)
            .on_click(Msg::Music(MusicMsg::ShowLyrics))
            .accessible(Accessible::new(AccessRole::Button, about));
    }
    let about = about_node.build(arena);
    let bottom = div().row().w_full().items_center().justify_between().children([controls, about]).build(arena);
    let mut parts = vec![words, progress, bottom];
    if off {
        let source = text_medium(arena, "Finds the words at lrclib.net by title, artist and length.", faint(app, DIM), 11.5);
        parts.push(source);
    }
    let right = div().col().grow(1.0).min_w(0.0).h_full().justify_between().children(parts).build(arena);
    let content = div().row().w_full().h_full().py(PADDING).pr(PADDING).gap(22.0).children([cover, right]).build(arena);
    stage(app, arena, t, HEIGHT, content)
}

/// A solid card lit by the cover, whose light slowly turns while the song plays. Or a tile like in
/// the other tabs.
fn stage(app: &Notch, arena: &mut UiArena, t: &EayTheme, height: f32, content: NodeId) -> NodeId {
    let radius = app.prefs.corner_radius as f32;
    let content = div().absolute().inset_all(0.0).pl(PADDING).child(content).build(arena);
    let node = div().w_full().h(height).shrink_0().clip();
    if app.prefs.backdrop == Backdrop::Theme {
        return tile(app, arena, t, radius, node).child(content).build(arena);
    }
    // Large enough to reach the corners at every angle.
    let size = width(app).hypot(height) + 8.0;
    let light = div()
        .absolute()
        .inset(Some((height - size) / 2.0), None, None, Some((width(app) - size) / 2.0))
        .w(size)
        .h(size)
        .rotate(turn(app, arena, 90_000));
    let light = match app.music.cover.as_deref() {
        Some(cover) => {
            show(arena, BACKDROP, &cover.backdrop);
            light.bg_image(BACKDROP.0, ImageFit::Fill)
        }
        None => light.bg_linear(135.0, Rgba::rgba8(46, 48, 58, 255), Rgba::rgba8(24, 24, 30, 255)),
    };
    let light = light.build(arena);
    node.rounded(radius).border(1.0, WHITE.with_alpha(0.12)).children([light, content]).build(arena)
}

/// Puts `picture` where it is drawn from. One image for all songs, or a whole day of covers would
/// stay in memory.
fn show(arena: &mut UiArena, (id, shown): (ImageId, u64), picture: &Picture) {
    let address = std::ptr::from_ref(picture) as u64;
    if arena.transition_keys.insert(shown, address) != Some(address) {
        arena.images.insert(id, picture.width, picture.height, picture.pixels.clone());
    }
}

/// Degrees of something that turns once in `period` milliseconds.
fn turn(app: &Notch, arena: &UiArena, period: u64) -> f32 {
    if arena.reduced_motion { 0.0 } else { (app.music.moved % period) as f32 * 360.0 / period as f32 }
}

/// The cover in the style that the user chose, as large as `wide` and `tall` allow.
fn cover(app: &Notch, arena: &mut UiArena, t: &EayTheme, song: &Playing, wide: f32, tall: f32) -> NodeId {
    let before = arena.wants_continuous_frame;
    let cover = styled_cover(app, arena, t, song, wide, tall);
    // Records and cassettes ask for twice the frames that `Notch::step_music` draws anyway.
    if song.playing {
        arena.wants_continuous_frame = before;
    }
    cover
}

fn styled_cover(app: &Notch, arena: &mut UiArena, t: &EayTheme, song: &Playing, wide: f32, tall: f32) -> NodeId {
    let style = app.prefs.cover;
    let tint = Some(color(app)).filter(|c| *c != WHITE);
    let toggle = Msg::Music(MusicMsg::Control(Control::Toggle));
    let progress = app.music.groove();
    // Width and height of each as eayui draws it, for a size of 1.
    let (w, h) = match style {
        CoverStyle::Cover | CoverStyle::Record => (1.0, 1.0),
        CoverStyle::Sleeve => (1.56, SLEEVE),
        CoverStyle::Turntable => (1.42, 1.2),
        CoverStyle::Cassette => (1.0, 0.635),
    };
    let size = (wide / w).min(tall / h);
    match style {
        CoverStyle::Cover => {
            // White would look like a lamp behind it.
            let glow = tint.unwrap_or(Rgba::rgba8(0, 0, 0, 255));
            // It steps back while the song is paused.
            let scale = arena.animate_spring_with(COVER_SIZE, if song.playing { 1.0 } else { 0.86 }, Spring::BOUNCY);
            let glow = glow.with_alpha(0.45 * ((scale - 0.86) / 0.14).clamp(0.0, 1.0));
            artwork(app, arena, t, size).shadow(30.0, 8.0, glow).scale(scale).build(arena)
        }
        CoverStyle::Cassette => CassetteTape::new(song.playing)
            .size(size)
            .progress(progress)
            .title(song.title.as_str())
            .style(CassetteStyle { stripe: tint, ..Default::default() })
            .on_toggle(toggle)
            .build(arena, t),
        _ => {
            let kind = match app.prefs.record {
                RecordKind::Classic => VinylKind::Classic,
                RecordKind::Picture => VinylKind::Picture,
                RecordKind::Clear => VinylKind::Clear,
                RecordKind::Splatter => VinylKind::Splatter,
                RecordKind::Cd => VinylKind::CompactDisc,
            };
            let label = artwork(app, arena, t, size * kind.cover_share()).rounded(0.0).build(arena);
            let see_through = tint.filter(|_| kind == VinylKind::Clear);
            let mut record = VinylRecord::new(song.playing)
                .size(size)
                .progress(progress)
                .kind(kind)
                .cover(label)
                .deck(style == CoverStyle::Turntable)
                .arm(style == CoverStyle::Turntable)
                .style(VinylStyle { record: see_through, label: tint, deck: None })
                .label("the record")
                .on_toggle(toggle);
            if song.duration > 0 {
                record = record.on_drag(Msg::Music(MusicMsg::Turn));
            }
            if style == CoverStyle::Sleeve {
                record = record.sleeve(artwork(app, arena, t, size * SLEEVE).rounded(0.0).build(arena));
            }
            record.build(arena, t)
        }
    }
}

fn artwork(app: &Notch, arena: &mut UiArena, t: &EayTheme, size: f32) -> eayui_core::DivBuilder {
    let node = div().row().items_center().justify_center().w(size).h(size).shrink_0().rounded(size * 0.1);
    if let Some(cover) = app.music.cover.as_deref() {
        show(arena, COVER, &cover.picture);
        return node.bg_image(COVER.0, ImageFit::Cover);
    }
    let glyph = icon(arena, t, IconKind::Music, size * 0.4, WHITE.with_alpha(0.7));
    node.bg(Rgba::rgba8(58, 60, 72, 255)).child(glyph)
}

fn titles(app: &Notch, arena: &mut UiArena, song: &Playing, large: f32, small: f32) -> NodeId {
    let title = text_bold(arena, song.title.as_str(), ink(app), large);
    let title = text_cut(arena, title, TextCut::End);
    let by = if song.artist.is_empty() { song.player.as_str() } else { song.artist.as_str() };
    let by = text_medium(arena, by, faint(app, 0.76), small);
    let by = text_cut(arena, by, TextCut::End);
    div().col().w_full().min_w(0.0).gap(2.0).children([title, by]).build(arena)
}

/// How far the song is. Drag or click it to go somewhere else.
fn progress(app: &Notch, arena: &mut UiArena, song: &Playing) -> NodeId {
    if song.duration == 0 {
        return div().build(arena);
    }
    let position = app.music.position();
    let share = (position as f32 / song.duration as f32).clamp(0.0, 1.0);
    // The colour of a cover can be too light for a light theme.
    let filled = if ink(app) == WHITE { color(app) } else { INK };
    let filled = div().h(5.0).rounded(2.5).grow(share).basis_0().bg(filled).build(arena);
    let rest = div().h(5.0).grow(1.0 - share).basis_0().build(arena);
    let bar = div().row().w_full().h(5.0).rounded(2.5).clip().bg(ink(app).with_alpha(0.2)).children([filled, rest]).build(arena);
    // Taller than it looks, so that it is easy to hit.
    let bar = div()
        .row()
        .w_full()
        .h(17.0)
        .items_center()
        .cursor(CursorStyle::Pointer)
        .on_drag(Msg::Music(MusicMsg::Scrub))
        .accessible(Accessible::new(AccessRole::Slider, "Position in the song"))
        .child(bar)
        .build(arena);
    let times = [format_timer(position / 1_000), format!("-{}", format_timer((song.duration - position.min(song.duration)) / 1_000))];
    let times = times.map(|time| {
        let text = text_medium(arena, time, faint(app, 0.7), 11.0);
        text_no_wrap(arena, text)
    });
    let times = div().row().w_full().justify_between().children(times).build(arena);
    div().col().w_full().children([bar, times]).build(arena)
}

fn controls(app: &Notch, arena: &mut UiArena, t: &EayTheme, song: &Playing, size: f32) -> NodeId {
    let ink = ink(app);
    let on_main = if ink == WHITE { INK } else { WHITE };
    let (kind, label) = if song.playing { (IconKind::Pause, "Pause music") } else { (IconKind::Play, "Play music") };
    let buttons = [
        (IconKind::Rewind, "Previous song", Control::Previous, size * 0.85, false),
        (kind, label, Control::Toggle, size, true),
        (IconKind::FastForward, "Next song", Control::Next, size * 0.85, false),
    ]
    .map(|(kind, label, control, size, main)| {
        let glyph = icon(arena, t, kind, size * 0.5, if main { on_main } else { ink });
        div()
            .row()
            .items_center()
            .justify_center()
            .w(size)
            .h(size)
            .rounded(size / 2.0)
            .bg(ink.with_alpha(if main { 1.0 } else { 0.0 }))
            .hover_bg(ink.with_alpha(if main { 0.88 } else { 0.16 }))
            .press_scale(0.88)
            .on_click(Msg::Music(MusicMsg::Control(control)))
            .accessible(Accessible::new(AccessRole::Button, label))
            .child(glyph)
            .build(arena)
    });
    div().row().items_center().justify_center().gap(14.0).children(buttons).build(arena)
}

/// Bars that dance while the song plays. Nobody can hear the song here, so they only look like it.
fn equalizer(app: &Notch, arena: &mut UiArena, height: f32) -> NodeId {
    let step = app.music.moved as f32 / 100.0;
    let bars = [0.61, 0.83, 0.47, 0.72].map(|speed: f32| {
        // Two waves that do not fit together, so that it does not repeat.
        let wave = ((step * speed + speed * 9.0).sin() + (step * speed * 0.37 + speed * 20.0).sin()) / 4.0 + 0.5;
        let tall = 0.25 + 0.75 * wave;
        div().w(3.0).h(height * tall).shrink_0().rounded(1.5).bg(color(app)).build(arena)
    });
    div().row().items_center().gap(2.5).h(height).shrink_0().children(bars).build(arena)
}

/// The closed notch while music plays. Beside a camera housing there is no room for the title.
pub fn strip(app: &Notch, arena: &mut UiArena, t: &EayTheme, song: &Playing, opacity: f32) -> NodeId {
    let mut children = vec![artwork(app, arena, t, 22.0).build(arena)];
    if !window::has_notch() {
        let title = text_medium(arena, song.title.as_str(), WHITE.with_alpha(0.9), t.type_scale.caption);
        let title = text_cut(arena, title, TextCut::End);
        children.push(div().row().grow(1.0).min_w(0.0).child(title).build(arena));
    }
    children.push(equalizer(app, arena, 15.0));
    div()
        .absolute()
        .inset(Some(0.0), None, None, Some(0.0))
        .w(app.shape.w)
        .h(window::compact().h)
        .row()
        .items_center()
        .justify_between()
        .gap(9.0)
        .px(12.0)
        .opacity(opacity)
        .on_click(Msg::Toggle)
        .accessible(Accessible::new(AccessRole::Button, format!("Open eay-notch, playing {}", song.title)))
        .children(children)
        .build(arena)
}
