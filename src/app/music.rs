//! The Music tab: which song plays, its cover, its lyrics and the buttons.

use super::{Msg, Notch, Tab};
use crate::core::cover::Cover;
use crate::core::music::{Backdrop, Control, CoverStyle, Lyrics, Playing, WordMotion, line_at};
use crate::platform::music::{self, Pace};
use crate::platform::player;
use eayui_core::{AppHandle, spawn};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Players have some covers only a moment after the song.
const COVER_TRIES: u8 = 3;
/// Between two steps of the light and the bars, in milliseconds. Moving them with every frame of
/// the screen takes six times the power, all day long.
const STEP: u32 = 100;
/// The same while a record turns or words are sung on screen, which are too fast for longer steps.
const SMOOTH_STEP: u32 = 33;

#[derive(Clone, PartialEq, Eq, Hash)]
pub enum MusicMsg {
    /// Switches following the player on or off.
    Follow,
    /// Switches looking up lyrics on or off.
    ShowLyrics,
    Now(Result<Option<Playing>, String>),
    /// Of the song with this id.
    Cover(String, Option<Arc<Cover>>),
    Lyrics(String, Lyrics),
    Control(Control),
    /// Opens the player with this name.
    Open(&'static str),
    /// Dragging along the bar that shows the position.
    Scrub,
    /// Turning the record by hand, which does the same.
    Turn,
    Tick,
}

#[derive(Default)]
pub struct Music {
    pub now: Option<Playing>,
    /// When `now` was read.
    read_at: Option<Instant>,
    pub cover: Option<Arc<Cover>>,
    cover_tries: u8,
    pub lyrics: Lyrics,
    /// Players that can be opened while nothing plays.
    pub players: Vec<&'static str>,
    /// Why the player cannot be read.
    pub problem: Option<String>,
    ticking: bool,
    ticked_at: Option<Instant>,
    /// Milliseconds the light, the record and the bars have moved. They stand still while the song
    /// does.
    pub moved: u64,
    /// Where the user drags the position to, as a share of the song.
    scrub: Option<f32>,
    /// How far the song was ahead of the record when a hand took hold of it.
    ahead: f32,
}

impl Music {
    pub fn is_playing(&self) -> bool {
        self.now.as_ref().is_some_and(|s| s.playing)
    }

    /// Where the song is by now, in milliseconds.
    pub fn position(&self) -> u32 {
        let Some(song) = &self.now else { return 0 };
        if let Some(share) = self.scrub {
            return (song.duration as f32 * share) as u32;
        }
        let since = self.read_at.filter(|_| song.playing).map_or(0, |at| at.elapsed().as_millis() as u32);
        let position = song.position.saturating_add(since);
        if song.duration > 0 { position.min(song.duration) } else { position }
    }

    /// Where the song is as a share of its length, in steps. The tone arm swings to it, and would
    /// never come to rest behind a place that always moves. That takes twice the power.
    pub fn groove(&self) -> f32 {
        const STEPS: f32 = 50.0;
        (self.share() * STEPS).floor() / STEPS
    }

    fn share(&self) -> f32 {
        let duration = self.now.as_ref().map_or(0, |s| s.duration);
        self.position() as f32 / duration.max(1) as f32
    }

    /// Time until the next line of the lyrics, but at most `pause`.
    fn next_change(&self, pause: u32) -> Duration {
        let now = self.position();
        let line = match &self.lyrics {
            Lyrics::Synced(lines) => lines.get(line_at(lines, now).map_or(0, |i| i + 1)).map(|(ms, _)| ms - now),
            _ => None,
        };
        Duration::from_millis(line.unwrap_or(pause).clamp(20, pause).into())
    }
}

/// Follows the player on a thread of its own.
pub(super) fn follow(handle: AppHandle) {
    spawn(move || music::follow(|now| handle.dispatch(Msg::Music(MusicMsg::Now(now)))));
}

impl Notch {
    /// The song for the closed notch, while nothing more urgent needs that place.
    pub fn strip_song(&self) -> Option<&Playing> {
        let busy = self.is_waiting() || self.is_working() || self.closed.news.is_some() || self.timer.is_running();
        self.music.now.as_ref().filter(|s| s.playing && !busy)
    }

    /// Keeps the song moving while it is on screen. Called every frame.
    pub(super) fn step_music(&mut self, still: bool) {
        let visible = self.expanded && self.tab == Tab::Music;
        music::set_pace(match (self.prefs.music, visible) {
            (false, _) => Pace::Off,
            (true, false) => Pace::Slow,
            (true, true) => Pace::Fast,
        });
        let strip = !self.expanded && !still && !self.is_tucked() && self.strip_song().is_some();
        if (visible && self.music.is_playing() || strip) && !self.music.ticking && self.handle.is_some() {
            self.music.ticking = true;
            let sung = matches!(self.music.lyrics, Lyrics::Synced(_)) && self.prefs.words != WordMotion::Line;
            let pause = match (self.prefs.cover, self.prefs.backdrop) {
                _ if still => 1_000,
                _ if strip => STEP,
                _ if sung => SMOOTH_STEP,
                // Only the time moves.
                (CoverStyle::Cover, Backdrop::Theme) => 1_000,
                (CoverStyle::Cover, Backdrop::Colours) => STEP,
                _ => SMOOTH_STEP,
            };
            self.later(self.music.next_change(pause), Msg::Music(MusicMsg::Tick));
        }
    }

    pub(super) fn update_music(&mut self, msg: MusicMsg) {
        match msg {
            MusicMsg::Follow => {
                self.prefs.music = !self.prefs.music;
                self.music = Music { ticking: self.music.ticking, players: player::installed(), ..Music::default() };
                self.save_prefs();
            }
            MusicMsg::ShowLyrics => {
                self.prefs.lyrics = !self.prefs.lyrics;
                self.music.lyrics = Lyrics::Off;
                self.load_lyrics();
                self.save_prefs();
            }
            // It was still reading when the user switched it off.
            MusicMsg::Now(_) if !self.prefs.music => {}
            MusicMsg::Now(Err(e)) => self.music.problem = Some(e),
            MusicMsg::Now(Ok(now)) => self.now_playing(now),
            MusicMsg::Cover(id, cover) if self.is_song(&id) => {
                self.music.cover = cover;
                if self.music.cover.is_none() {
                    self.load_cover(Duration::from_secs(1));
                }
            }
            MusicMsg::Lyrics(id, lyrics) if self.is_song(&id) && self.prefs.lyrics => self.music.lyrics = lyrics,
            // Of a song that is over.
            MusicMsg::Cover(..) | MusicMsg::Lyrics(..) => {}
            MusicMsg::Control(control) => {
                let Some(song) = self.music.now.clone() else { return };
                // Show it at once. The player says a moment later whether it did.
                self.expect(control);
                let Some(handle) = self.handle.clone() else { return };
                spawn(move || match player::control(&song, control) {
                    Ok(()) => music::wake(),
                    Err(e) => handle.dispatch(Msg::Failed(e)),
                });
            }
            MusicMsg::Open(name) => {
                let Some(handle) = self.handle.clone() else { return };
                spawn(move || match player::open(name) {
                    Ok(()) => music::wake(),
                    Err(e) => handle.dispatch(Msg::Failed(e)),
                });
            }
            // Comes with a position, see `scrub`.
            MusicMsg::Scrub | MusicMsg::Turn => {}
            MusicMsg::Tick => {
                self.music.ticking = false;
                let step = self.music.ticked_at.replace(Instant::now()).map_or(0, |t| t.elapsed().as_millis() as u64);
                // Nothing moved while it was out of sight.
                self.music.moved += step.min(2 * u64::from(STEP));
            }
        }
    }

    pub(super) fn scrub(&mut self, share: f32) {
        self.music.scrub = Some(share.clamp(0.0, 1.0));
    }

    /// The record says where it is turned to, which starts at [`Music::groove`].
    pub(super) fn turn_record(&mut self, groove: f32) {
        if self.music.scrub.is_none() {
            self.music.ahead = self.music.share() - self.music.groove();
        }
        self.scrub(groove + self.music.ahead);
    }

    pub(super) fn end_scrub(&mut self) {
        let position = self.music.position();
        // A tap on the record that stops the song is a drag to where it already is.
        if self.music.scrub.take().is_some() && self.music.position().abs_diff(position) > 500 {
            self.update_music(MusicMsg::Control(Control::Seek(position)));
        }
    }

    fn expect(&mut self, control: Control) {
        let position = self.music.position();
        let Some(song) = &mut self.music.now else { return };
        match control {
            Control::Toggle => (song.position, song.playing) = (position, !song.playing),
            Control::Seek(ms) => song.position = ms,
            Control::Next | Control::Previous => return,
        }
        self.music.read_at = Some(Instant::now());
    }

    fn is_song(&self, id: &str) -> bool {
        self.music.now.as_ref().is_some_and(|s| s.id == id)
    }

    fn now_playing(&mut self, now: Option<Playing>) {
        let same = now.as_ref().is_some_and(|s| self.is_song(&s.id));
        self.music.problem = None;
        self.music.now = now;
        self.music.read_at = Some(Instant::now());
        if !same {
            (self.music.cover, self.music.cover_tries, self.music.lyrics) = (None, 0, Lyrics::Off);
            self.load_cover(Duration::ZERO);
            self.load_lyrics();
        }
    }

    fn load_cover(&mut self, delay: Duration) {
        let Some(song) = self.music.now.clone().filter(|_| self.music.cover_tries < COVER_TRIES) else {
            return;
        };
        self.music.cover_tries += 1;
        self.run(move |_| {
            std::thread::sleep(delay);
            let cover = music::cover(&song).map(Arc::new);
            Msg::Music(MusicMsg::Cover(song.id, cover))
        });
    }

    fn load_lyrics(&mut self) {
        let Some(song) = self.music.now.clone().filter(|_| self.prefs.lyrics) else {
            return;
        };
        self.music.lyrics = Lyrics::Loading;
        self.run(move |_| {
            let lyrics = music::lyrics(&song);
            Msg::Music(MusicMsg::Lyrics(song.id, lyrics))
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::gateway::Gateway;

    fn song(id: &str, position: u32) -> MusicMsg {
        let song = Playing { id: id.into(), position, duration: 10_000, playing: true, ..Playing::default() };
        MusicMsg::Now(Ok(Some(song)))
    }

    #[test]
    fn late_answers_never_reach_the_next_song() {
        let mut app = Notch::new(Gateway::new(String::new()));
        app.update_music(song("a", 0));
        assert!(app.music.now.is_none(), "following is off by default");
        app.update_music(MusicMsg::Follow);
        app.update_music(song("a", 0));
        assert_eq!(app.music.lyrics, Lyrics::Off, "nothing is looked up before the user wants it");
        app.update_music(MusicMsg::ShowLyrics);
        assert_eq!(app.music.lyrics, Lyrics::Loading);
        app.update_music(MusicMsg::Lyrics("a".into(), Lyrics::Missing));
        app.update_music(song("a", 5_000));
        assert_eq!(app.music.lyrics, Lyrics::Missing, "the same song keeps its lyrics");
        app.update_music(song("b", 0));
        app.update_music(MusicMsg::Lyrics("a".into(), Lyrics::Missing));
        assert_eq!(app.music.lyrics, Lyrics::Loading);
    }

    #[test]
    fn dragging_the_position_jumps_there_when_it_ends() {
        let mut app = Notch::new(Gateway::new(String::new()));
        app.update_music(MusicMsg::Follow);
        app.update_music(song("a", 1_000));
        app.end_scrub();
        assert!(app.music.position() < 2_000, "nothing was dragged");
        app.update_music(song("a", 1_150));
        app.turn_record(app.music.groove());
        app.end_scrub();
        assert!((1_150..1_300).contains(&app.music.position()), "a tap on the record does not move the song");
        app.turn_record(app.music.groove() + 0.3);
        assert!((4_150..4_300).contains(&app.music.position()));
        app.scrub(0.8);
        assert_eq!(app.music.position(), 8_000);
        app.scrub(0.5);
        app.end_scrub();
        assert!((5_000..6_000).contains(&app.music.position()));
        app.update_music(MusicMsg::Control(Control::Toggle));
        assert!(!app.music.is_playing(), "the button reacts before the player does");
    }

    #[test]
    fn the_position_goes_on_and_stops_at_the_end() {
        let mut music = Music { now: Some(Playing { position: 9_000, duration: 10_000, playing: true, ..Playing::default() }), ..Music::default() };
        music.read_at = Instant::now().checked_sub(Duration::from_millis(500));
        assert!((9_500..9_900).contains(&music.position()));
        music.lyrics = Lyrics::Synced(vec![(9_000, "a".into()), (9_950, "b".into())]);
        assert!(music.next_change(1_000) <= Duration::from_millis(450));
        music.read_at = Instant::now().checked_sub(Duration::from_secs(5));
        assert_eq!(music.position(), 10_000);
        music.now.as_mut().unwrap().playing = false;
        assert_eq!(music.position(), 9_000);
    }
}
