//! Following the music player, and looking up covers and lyrics.

use super::gateway::curl;
use super::player;
use crate::core::cover::Cover;
use crate::core::music::{Lyrics, Playing, plain_title, read_record, read_results};
use eayui_core::decode_rgba8;
use std::sync::{Condvar, Mutex};

/// How closely to follow the player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pace {
    /// Not at all.
    Off,
    /// The closed notch only shows which song it is.
    Slow,
    /// The song is on screen with its position.
    Fast,
}

struct State {
    pace: Pace,
    /// Something changed, so look now instead of after the pause.
    due: bool,
}

static STATE: Mutex<State> = Mutex::new(State { pace: Pace::Off, due: false });
static WAKE: Condvar = Condvar::new();

pub fn set_pace(pace: Pace) {
    if let Ok(mut state) = STATE.lock()
        && state.pace != pace
    {
        state.due |= pace != Pace::Slow;
        state.pace = pace;
        WAKE.notify_all();
    }
}

/// Looks at the player again as soon as possible.
pub fn wake() {
    if let Ok(mut state) = STATE.lock() {
        state.due = true;
        WAKE.notify_all();
    }
}

/// Reports what is playing, again and again. Never returns.
pub fn follow(report: impl Fn(Result<Option<Playing>, String>)) {
    while let Ok(state) = STATE.lock() {
        let pause = if state.pace == Pace::Fast { player::PAUSE_FAST } else { player::PAUSE_SLOW };
        let waiting = |s: &mut State| s.pace == Pace::Off || !s.due;
        let state = if state.pace == Pace::Off {
            WAKE.wait_while(state, |s| s.pace == Pace::Off).ok()
        } else {
            WAKE.wait_timeout_while(state, pause, waiting).ok().map(|(state, _)| state)
        };
        let Some(mut state) = state else { return };
        state.due = false;
        let off = state.pace == Pace::Off;
        drop(state);
        if !off {
            report(player::now_playing());
        }
    }
}

/// The cover, ready for the panel.
pub fn cover(song: &Playing) -> Option<Cover> {
    let (width, height, pixels) = decode_rgba8(&player::cover(song)?).ok()?;
    Some(Cover::new(width, height, &pixels))
}

/// Asks LRCLIB. It gets the title, artist and length of the song, and nothing about the user.
pub fn lyrics(song: &Playing) -> Lyrics {
    // A radio station.
    if song.duration == 0 {
        return Lyrics::Missing;
    }
    let find = || {
        let artist = format!("artist_name={}", song.artist);
        let seconds = format!("duration={}", (song.duration + 500) / 1_000);
        let exact = ask("get", &[&format!("track_name={}", song.title), &artist, &seconds])?;
        if let Some(lyrics) = read_record(&exact)? {
            return Ok(Some(lyrics));
        }
        let results = ask("search", &[&format!("track_name={}", plain_title(&song.title)), &artist])?;
        read_results(&results, song.duration)
    };
    match find() {
        Ok(found) => found.unwrap_or(Lyrics::Missing),
        Err(e) => Lyrics::Failed(e),
    }
}

fn ask(what: &str, fields: &[&str]) -> Result<Vec<u8>, String> {
    let url = format!("https://lrclib.net/api/{what}");
    // LRCLIB asks apps to name themselves.
    let mut args = vec!["-sSG", "--max-time", "20", "-A", "notch-lyrics/1.0", &url];
    for field in fields {
        args.extend(["--data-urlencode", *field]);
    }
    curl(&args)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "needs the network"]
    fn finds_real_lyrics() {
        let song = |title: &str, duration| Playing { title: title.into(), artist: "Queen".into(), duration, ..Playing::default() };
        for title in ["Bohemian Rhapsody", "Bohemian Rhapsody - Remastered 2011"] {
            let found = lyrics(&song(title, 354_000));
            assert!(matches!(&found, Lyrics::Synced(lines) if lines.len() > 20), "{title}");
        }
        assert_eq!(lyrics(&song("no such song 8d1f", 1_000)), Lyrics::Missing);
    }
}
