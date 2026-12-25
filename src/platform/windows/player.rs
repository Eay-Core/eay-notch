//! The media controls of Windows, which Spotify, Apple Music and browsers report to.

use crate::core::music::{Control, Playing};
use std::path::Path;
use std::process::Command;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session, GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};
use windows::Storage::Streams::DataReader;
use windows::core::Result;

pub const PAUSE_FAST: Duration = Duration::from_secs(1);
pub const PAUSE_SLOW: Duration = Duration::from_secs(3);

pub const HINT: &str = "Play something in Spotify, Apple Music or a browser.";

/// Looking is cheap here, so there is nothing to wait for.
pub fn listen() {}

/// Name, variable and folder below it that shows that it is installed, and what opens it.
const PLAYERS: [(&str, &str, &str, &str); 3] = [
    ("Spotify", "APPDATA", "Spotify\\Spotify.exe", "spotify:"),
    ("Spotify", "LOCALAPPDATA", "Packages\\SpotifyAB.SpotifyMusic_zpdnekdrzrea0", "spotify:"),
    ("Apple Music", "LOCALAPPDATA", "Packages\\AppleInc.AppleMusicWin_nzyj5cx40ttqa", "shell:AppsFolder\\AppleInc.AppleMusicWin_nzyj5cx40ttqa!App"),
];

/// Names of the players that can be opened.
pub fn installed() -> Vec<&'static str> {
    let found = |(_, base, path, _): &&(&str, &str, &str, &str)| std::env::var_os(base).is_some_and(|b| Path::new(&b).join(path).exists());
    let mut names: Vec<_> = PLAYERS.iter().filter(found).map(|p| p.0).collect();
    names.dedup();
    names
}

/// Opens the player with this name of [`installed`].
pub fn open(title: &str) -> std::result::Result<(), String> {
    let (.., target) = PLAYERS.iter().find(|p| p.0 == title).ok_or("Unknown player")?;
    // It ends with an error even when it worked, so only starting it can fail.
    Command::new("explorer.exe").arg(target).spawn().map(drop).map_err(|e| e.to_string())
}

fn is_playing(session: &Session) -> bool {
    session.GetPlaybackInfo().and_then(|i| i.PlaybackStatus()).is_ok_and(|s| s == Status::Playing)
}

fn name(session: &Session) -> String {
    let id = session.SourceAppUserModelId().unwrap_or_default().to_string_lossy();
    match id.to_lowercase() {
        id if id.contains("spotify") => "Spotify".into(),
        id if id.contains("applemusic") => "Apple Music".into(),
        _ => "Media".into(),
    }
}

/// A playing session before a paused one, and a music player before anything else.
fn session() -> Result<Option<Session>> {
    let all = Manager::RequestAsync()?.get()?.GetSessions()?;
    Ok(all.into_iter().max_by_key(|s| (is_playing(s), name(s) != "Media")))
}

pub fn now_playing() -> std::result::Result<Option<Playing>, String> {
    session().and_then(|s| s.map(|s| read(&s)).transpose()).map(Option::flatten).map_err(|e| e.message())
}

fn read(session: &Session) -> Result<Option<Playing>> {
    let song = session.TryGetMediaPropertiesAsync()?.get()?;
    let (title, artist) = (song.Title()?.to_string_lossy(), song.Artist()?.to_string_lossy());
    if title.is_empty() {
        return Ok(None);
    }
    let time = session.GetTimelineProperties()?;
    let playing = is_playing(session);
    let duration = time.EndTime()?.Duration - time.StartTime()?.Duration;
    let since = if playing { ticks_now() - time.LastUpdatedTime()?.UniversalTime } else { 0 };
    let position = time.Position()?.Duration + since.max(0);
    Ok(Some(Playing {
        id: format!("{title}\n{artist}"),
        player: name(session),
        title,
        artist,
        duration: millis(duration),
        position: millis(position.min(duration)),
        playing,
        cover: None,
    }))
}

/// Windows counts in steps of 100 ns.
fn millis(ticks: i64) -> u32 {
    u32::try_from(ticks / 10_000).unwrap_or(0)
}

/// Now, on the clock of `LastUpdatedTime`, which starts in 1601.
fn ticks_now() -> i64 {
    const UNIX: i64 = 11_644_473_600 * 10_000_000;
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| (d.as_nanos() / 100) as i64 + UNIX)
}

pub fn control(_song: &Playing, control: Control) -> std::result::Result<(), String> {
    let send = || {
        let Some(session) = session()? else { return Ok(false) };
        match control {
            Control::Toggle => session.TryTogglePlayPauseAsync()?,
            Control::Next => session.TrySkipNextAsync()?,
            Control::Previous => session.TrySkipPreviousAsync()?,
            Control::Seek(ms) => {
                let start = session.GetTimelineProperties()?.StartTime()?.Duration;
                session.TryChangePlaybackPositionAsync(start + i64::from(ms) * 10_000)?
            }
        }
        .get()
    };
    match send() {
        Ok(true) => Ok(()),
        Ok(false) => Err("The player did not accept that".into()),
        Err(e) => Err(e.message()),
    }
}

/// The cover as a PNG or JPEG file.
pub fn cover(song: &Playing) -> Option<Vec<u8>> {
    let read_cover = || -> Result<Option<Vec<u8>>> {
        let Some(session) = session()? else { return Ok(None) };
        let now = session.TryGetMediaPropertiesAsync()?.get()?;
        if now.Title()?.to_string_lossy() != song.title {
            return Ok(None);
        }
        let stream = now.Thumbnail()?.OpenReadAsync()?.get()?;
        let size = u32::try_from(stream.Size()?).unwrap_or(0).min(10_000_000);
        let reader = DataReader::CreateDataReader(&stream)?;
        reader.LoadAsync(size)?.get()?;
        let mut bytes = vec![0; reader.UnconsumedBufferLength()? as usize];
        reader.ReadBytes(&mut bytes)?;
        Ok(Some(bytes))
    };
    read_cover().ok().flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asks_windows_without_an_error() {
        assert!(now_playing().is_ok());
        assert_eq!((millis(15_000_000), millis(-1)), (1_500, 0));
    }
}
