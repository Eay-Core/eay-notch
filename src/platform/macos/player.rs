//! Spotify and Apple Music, through AppleScript. Only asks players that already run, because asking
//! would start them. macOS asks the user once for each player.

use crate::core::music::{Control, Playing};
use crate::platform::gateway::curl;
use crate::platform::music::wake;
use objc2_app_kit::{NSRunningApplication, NSWorkspace};
use objc2_core_foundation::{CFDictionary, CFNotificationCenter, CFNotificationName, CFNotificationSuspensionBehavior, CFString};
use objc2_foundation::NSString;
use std::ffi::c_void;
use std::process::Command;
use std::ptr::null;
use std::time::Duration;

/// The players announce every change, so this only corrects the position.
pub const PAUSE_FAST: Duration = Duration::from_secs(10);
/// And this only notices a player that quit.
pub const PAUSE_SLOW: Duration = Duration::from_secs(60);

pub const HINT: &str = "Play something in Spotify or Apple Music.";

struct Player {
    name: &'static str,
    /// What people call it.
    title: &'static str,
    id: &'static str,
    /// Sent to every app when the song changes, starts or stops.
    news: &'static str,
    /// AppleScript for the milliseconds, the id and the cover of the track `t`.
    fields: [&'static str; 3],
}

const PLAYERS: [Player; 2] = [
    Player {
        name: "Spotify",
        title: "Spotify",
        id: "com.spotify.client",
        news: "com.spotify.client.PlaybackStateChanged",
        fields: ["duration of t", "id of t", "artwork url of t"],
    },
    Player {
        name: "Music",
        title: "Apple Music",
        id: "com.apple.Music",
        news: "com.apple.Music.playerInfo",
        fields: ["((duration of t) * 1000) div 1", "persistent ID of t", "\"\""],
    },
];

unsafe extern "C-unwind" fn on_news(_: *mut CFNotificationCenter, _: *mut c_void, _: *const CFNotificationName, _: *const c_void, _: *const CFDictionary) {
    wake();
}

/// Starts listening for news of the players. Main thread only.
pub fn listen() {
    let Some(center) = CFNotificationCenter::distributed_center() else {
        return;
    };
    for player in &PLAYERS {
        let name = CFString::from_static_str(player.news);
        // SAFETY: the callback uses none of its arguments, so there is no observer to keep alive.
        unsafe { center.add_observer(null(), Some(on_news), Some(&name), null(), CFNotificationSuspensionBehavior::DeliverImmediately) };
    }
}

fn is_running(player: &Player) -> bool {
    !NSRunningApplication::runningApplicationsWithBundleIdentifier(&NSString::from_str(player.id)).is_empty()
}

/// Names of the players that can be opened.
pub fn installed() -> Vec<&'static str> {
    let workspace = NSWorkspace::sharedWorkspace();
    let found = |p: &&Player| workspace.URLForApplicationWithBundleIdentifier(&NSString::from_str(p.id)).is_some();
    PLAYERS.iter().filter(found).map(|p| p.title).collect()
}

/// Opens the player with this name of [`installed`].
pub fn open(title: &str) -> Result<(), String> {
    let player = PLAYERS.iter().find(|p| p.title == title).ok_or("Unknown player")?;
    let status = Command::new("open").args(["-b", player.id]).status().map_err(|e| e.to_string())?;
    if status.success() { Ok(()) } else { Err(format!("{title} did not open")) }
}

/// The song of a playing player, otherwise of a paused one.
pub fn now_playing() -> Result<Option<Playing>, String> {
    let mut paused = None;
    for player in PLAYERS.iter().filter(|p| is_running(p)) {
        match read(&osascript(player, &song_script(player))?, player.name) {
            Some(song) if song.playing => return Ok(Some(song)),
            song => paused = paused.or(song),
        }
    }
    Ok(paused)
}

/// Whole numbers only: AppleScript writes others with the decimal comma of the user's language.
fn song_script(player: &Player) -> String {
    let [duration, id, cover] = player.fields;
    format!(
        r#"tell application id "{}"
if player state is stopped then return ""
set t to current track
set s to character id 31
set d to 0
set c to ""
try
set d to {duration}
end try
try
set c to {cover}
end try
return ((player state is playing) as text) & s & ((player position * 1000) div 1) & s & d & s & (name of t) & s & (artist of t) & s & ({id}) & s & c
end tell"#,
        player.id
    )
}

fn read(out: &str, player: &str) -> Option<Playing> {
    let mut parts = out.trim_end_matches('\n').split('\u{1f}');
    let mut next = || parts.next();
    Some(Playing {
        playing: next()? == "true",
        position: next()?.parse().unwrap_or(0),
        duration: next()?.parse().unwrap_or(0),
        title: next()?.into(),
        artist: next()?.into(),
        id: next()?.into(),
        cover: next().filter(|c| !c.is_empty()).map(Into::into),
        player: player.into(),
    })
}

fn osascript(player: &Player, script: &str) -> Result<String, String> {
    const NOT_ALLOWED: &str = "(-1743)";
    let out = Command::new("osascript").args(["-e", script]).output().map_err(|e| e.to_string())?;
    if out.status.success() {
        return Ok(String::from_utf8_lossy(&out.stdout).into_owned());
    }
    let err = String::from_utf8_lossy(&out.stderr);
    if err.contains(NOT_ALLOWED) {
        return Err(format!("Allow eay-notch to control {} in System Settings, Privacy & Security, Automation.", player.name));
    }
    // It has just quit, or has no song yet.
    Ok(String::new())
}

fn player_of(song: &Playing) -> Option<&'static Player> {
    PLAYERS.iter().find(|p| p.name == song.player && is_running(p))
}

pub fn control(song: &Playing, control: Control) -> Result<(), String> {
    let player = player_of(song).ok_or_else(|| format!("{} is not running", song.player))?;
    let command = match control {
        Control::Toggle => "playpause".into(),
        Control::Next => "next track".into(),
        Control::Previous => "previous track".into(),
        Control::Seek(ms) => format!("set player position to {}.{:03}", ms / 1_000, ms % 1_000),
    };
    osascript(player, &format!("tell application id \"{}\" to {command}", player.id)).map(drop)
}

/// The cover as a PNG or JPEG file.
pub fn cover(song: &Playing) -> Option<Vec<u8>> {
    if let Some(url) = &song.cover {
        return download(url);
    }
    let player = player_of(song)?;
    let script = format!("tell application id \"{}\" to get raw data of artwork 1 of current track", player.id);
    from_hex(&osascript(player, &script).ok()?)
}

/// Downloads an image that Spotify names.
fn download(url: &str) -> Option<Vec<u8>> {
    url.starts_with("https://").then(|| curl(&["-fsSL", "--max-time", "20", "--max-filesize", "10000000", url]).ok())?
}

/// `osascript` prints data as `«data tdtaFFD8…»`, with a type of four letters.
fn from_hex(out: &str) -> Option<Vec<u8>> {
    let hex = out.trim().strip_prefix("«data ")?.strip_suffix('»')?.get(4..)?;
    let digits: Vec<u8> = hex.chars().map(|c| c.to_digit(16).map(|d| d as u8)).collect::<Option<_>>()?;
    Some(digits.chunks_exact(2).map(|d| d[0] << 4 | d[1]).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_the_scripts_answer() {
        let song = read("true\u{1f}61500\u{1f}200000\u{1f}A, B & C\u{1f}Somebody\u{1f}spotify:track:1\u{1f}https://i.scdn.co/image/1\n", "Spotify").unwrap();
        assert_eq!((song.playing, song.position, song.duration), (true, 61_500, 200_000));
        assert_eq!((song.title.as_str(), song.artist.as_str(), song.cover.is_some()), ("A, B & C", "Somebody", true));
        // A radio station has no length and no cover.
        let radio = read("false\u{1f}0\u{1f}0\u{1f}Radio\u{1f}\u{1f}7F\u{1f}\n", "Music").unwrap();
        assert_eq!((radio.playing, radio.duration, radio.cover), (false, 0, None));
        assert_eq!(read("\n", "Music"), None);
    }

    #[test]
    fn reads_covers_from_apple_music() {
        assert_eq!(from_hex("«data tdtaFFD8ff»\n"), Some(vec![0xFF, 0xD8, 0xFF]));
        assert_eq!(from_hex("missing value\n"), None);
    }

    #[test]
    fn scripts_are_valid_for_the_installed_players() {
        for player in &PLAYERS {
            let app = Command::new("mdfind").arg(format!("kMDItemCFBundleIdentifier == '{}'", player.id)).output().unwrap();
            if app.stdout.is_empty() {
                continue;
            }
            let file = std::env::temp_dir().join(format!("eay-notch-{}-{}.scpt", player.name, std::process::id()));
            let out = Command::new("osacompile").arg("-o").arg(&file).args(["-e", &song_script(player)]).output().unwrap();
            let _ = std::fs::remove_file(file);
            assert!(out.status.success(), "{}: {}", player.name, String::from_utf8_lossy(&out.stderr));
        }
    }

    #[test]
    fn only_https_covers_are_downloaded() {
        for url in ["file:///etc/passwd", "http://example.com/a.jpg", "-o/tmp/x"] {
            assert_eq!(download(url), None);
        }
    }
}
