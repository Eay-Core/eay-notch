//! The song that is playing, and its lyrics.

use crate::core::look::choices;
use serde::{Deserialize, Serialize};

choices! {
    /// How the Music tab shows the cover.
    CoverStyle { Cover => "Cover", Sleeve => "Sleeve", Record => "Record", Turntable => "Turntable", Cassette => "Cassette" }
}
choices! {
    /// What the record is made of.
    RecordKind { Classic => "Classic", Picture => "Picture", Clear => "Clear", Splatter => "Splatter", Cd => "CD" }
}
choices! {
    /// How the words come alive as they are sung.
    WordMotion { Line => "Line", Fill => "Fill", Sweep => "Sweep", Ball => "Ball", Wave => "Wave", Pop => "Pop", Type => "Type" }
}
choices! {
    /// What is behind the song: the colours of its cover, or the same as in the other tabs.
    Backdrop { Colours => "Colours", Theme => "Theme" }
}

/// All times are in milliseconds.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct Playing {
    /// Tells songs apart.
    pub id: String,
    /// Name of the app that plays it.
    pub player: String,
    pub title: String,
    pub artist: String,
    pub duration: u32,
    pub position: u32,
    pub playing: bool,
    /// Where the player keeps the cover, if it says so.
    pub cover: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Control {
    Toggle,
    Next,
    Previous,
    /// To this time.
    Seek(u32),
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub enum Lyrics {
    /// Not asked for.
    #[default]
    Off,
    Loading,
    /// When each line starts, in order. A line without words is a pause in the singing.
    Synced(Vec<(u32, String)>),
    Plain(String),
    Instrumental,
    Missing,
    Failed(String),
}

/// What LRCLIB answers. It leaves everything out if it does not know the song.
#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct Record {
    duration: f64,
    instrumental: bool,
    plain_lyrics: Option<String>,
    synced_lyrics: Option<String>,
}

impl Record {
    fn lyrics(self) -> Option<Lyrics> {
        let lines = self.synced_lyrics.as_deref().map(parse_lrc).unwrap_or_default();
        if !lines.is_empty() {
            return Some(Lyrics::Synced(lines));
        }
        match self.plain_lyrics {
            Some(text) if !text.trim().is_empty() => Some(Lyrics::Plain(text)),
            _ => self.instrumental.then_some(Lyrics::Instrumental),
        }
    }
}

/// Lyrics from the answer for exactly one song.
pub fn read_record(json: &[u8]) -> Result<Option<Lyrics>, String> {
    serde_json::from_slice::<Record>(json).map(Record::lyrics).map_err(|e| format!("Unexpected answer: {e}"))
}

/// Lyrics from search results. Another length means another recording, whose times do not fit.
pub fn read_results(json: &[u8], duration: u32) -> Result<Option<Lyrics>, String> {
    let all: Vec<Record> = serde_json::from_slice(json).map_err(|e| format!("Unexpected answer: {e}"))?;
    let near = |r: &Record| (r.duration - f64::from(duration) / 1_000.0).abs() <= 3.0;
    let mut found: Vec<Lyrics> = all.into_iter().filter(near).filter_map(Record::lyrics).collect();
    let synced = found.iter().position(|l| matches!(l, Lyrics::Synced(_)));
    Ok((!found.is_empty()).then(|| found.swap_remove(synced.unwrap_or(0))))
}

/// `Song - Remastered 2011` and `Song (feat. Somebody)` as `Song`.
pub fn plain_title(title: &str) -> &str {
    let end = [" - ", " (", " ["].iter().filter_map(|mark| title.find(mark)).min().unwrap_or(title.len());
    if end == 0 { title } else { &title[..end] }
}

/// Reads lines such as `[01:02.50] words`. A line can have several times.
fn parse_lrc(text: &str) -> Vec<(u32, String)> {
    let mut lines = Vec::new();
    for line in text.lines() {
        let (mut rest, mut starts) = (line.trim(), Vec::new());
        while let Some((time, after)) = rest.strip_prefix('[').and_then(|r| r.split_once(']')) {
            let Some(ms) = parse_time(time) else { break };
            starts.push(ms);
            rest = after.trim_start();
        }
        lines.extend(starts.into_iter().map(|ms| (ms, rest.to_string())));
    }
    lines.sort_by_key(|(ms, _)| *ms);
    // A long intro is a pause like any other.
    if lines.first().is_some_and(|(ms, _)| *ms > 3_000) {
        lines.insert(0, (0, String::new()));
    }
    lines
}

fn parse_time(time: &str) -> Option<u32> {
    let (minutes, seconds) = time.split_once(':')?;
    let (minutes, seconds): (u32, f64) = (minutes.parse().ok()?, seconds.parse().ok()?);
    (minutes < 1_000 && (0.0..60.0).contains(&seconds)).then(|| minutes * 60_000 + (seconds * 1_000.0).round() as u32)
}

/// Index of the line that is sung at `position`. `None` before the first one.
pub fn line_at(lines: &[(u32, String)], position: u32) -> Option<usize> {
    lines.partition_point(|(ms, _)| *ms <= position).checked_sub(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lyrics_follow_the_song() {
        let text = "[ar: Nobody]\n[00:10.50] second line\n[00:01.00][00:20.25] first line\n[00:15.00]\nno time\n[00:99.00] not a time";
        let lines = parse_lrc(text);
        let expected = [(1_000, "first line"), (10_500, "second line"), (15_000, ""), (20_250, "first line")];
        assert_eq!(lines, expected.map(|(ms, l)| (ms, l.to_string())));
        for (position, line) in [(0, None), (1_000, Some(0)), (10_499, Some(0)), (16_000, Some(2)), (90_000, Some(3))] {
            assert_eq!(line_at(&lines, position), line, "{position}");
        }
    }

    #[test]
    fn reads_every_answer_of_lrclib() {
        assert_eq!(parse_lrc("[00:09.00] late"), [(0, String::new()), (9_000, "late".into())], "the intro");
        let missing = br#"{"message":"Failed to find specified track","name":"TrackNotFound","statusCode":404}"#;
        assert_eq!(read_record(missing), Ok(None));
        let record = br#"{"instrumental":true,"plainLyrics":null,"syncedLyrics":null,"duration":60.0}"#;
        assert_eq!(read_record(record), Ok(Some(Lyrics::Instrumental)));
        assert!(read_record(b"<html>").is_err());

        let results = br#"[{"duration":300,"syncedLyrics":"[00:01.00] other recording"},
            {"duration":201.5,"plainLyrics":"words"}, {"duration":199,"syncedLyrics":"[00:01.00] words"}]"#;
        assert_eq!(read_results(results, 200_000), Ok(Some(Lyrics::Synced(vec![(1_000, "words".into())]))));
        assert_eq!(read_results(results, 100_000), Ok(None));
    }

    #[test]
    fn titles_lose_what_other_catalogues_do_not_have() {
        for (title, plain) in [("Song - Remastered 2011", "Song"), ("Song (feat. Me) - Live", "Song"), ("(Intro)", "(Intro)"), ("A-B", "A-B")] {
            assert_eq!(plain_title(title), plain);
        }
    }
}
