//! Pictures of the panel in its main states, drawn off screen. Look at them after a change:
//! `cargo test shots -- --ignored` writes them to `target/shots`. With `SHOTS=timer,shelf` only
//! those whose name starts like that.

use crate::app::{ActionsMsg, AgentsMsg, AskMsg, Msg, MusicMsg, Notch, Page, Picker, PrefsMsg, ShelfMsg, Side, Tab, TimerMsg, UpdateMsg, UsageMsg};
use crate::core::actions;
use crate::platform::github::{Found, Login};
use crate::core::gateway::{Approval, Event, Gateway, Prompt, Question, Targets, Waiting};
use crate::core::brand::Brand;
use crate::core::limits::{Account, Limits, Window};
use crate::core::shelf::{Clip, Picture, look_at};
use crate::core::theme::ThemePreset;
use crate::core::timer::Phase;
use crate::core::usage::{Day, Range, Share, Usage};
use crate::core::music::{Backdrop, CoverStyle, Lyrics, Playing, RecordKind, WordMotion};
use crate::platform::{BatteryInfo, CANVAS, Load, SETTINGS_SIZE};
use eayui_core::headless::{HeadlessRenderer, save_png};
use eayui_core::text::TextEngine;
use eayui_core::{DroppedFile, EayApp, Rgba, TestHarness, UiArena};
use std::time::{Duration, Instant};

const SCALE: f32 = 2.0;
/// Stands in for the desktop.
const DESKTOP: Rgba = Rgba::rgba8(96, 125, 160, 255);

fn run(id: &str, agent: &str, message: &str) -> Event {
    Event { id: id.into(), agent: Some(agent.into()), phase: "thinking".into(), message: message.into(), ..Event::default() }
}

fn connected(app: &mut Notch) {
    app.expanded = true;
    app.connected = true;
    app.battery = Some(BatteryInfo { percent: 82, charging: false });
    app.clock = "14:05".into();
    // A Thursday, 18 December 2025.
    app.today = 20_440;
    app.ask.targets = Targets {
        agents: ["builder", "reviewer", "researcher"].map(String::from).into(),
        projects: vec![("p1".into(), "eay-notch".into()), ("p2".into(), "eay-core".into())],
    };
}

fn busy(app: &mut Notch) {
    app.runs = vec![run("r1", "builder", "Reading src/app.rs"), run("r2", "reviewer", "Thinking")];
    work(app, "claude", "cc/claude-sonnet-5-5", "calling_tool", 312);
    work(app, "codex", "cx/gpt-5.5-codex", "generating", 48);
}

/// A provider that has been at work for some seconds.
fn work(app: &mut Notch, provider: &str, target: &str, phase: &str, seconds: u64) {
    let event = |phase: &str| Event {
        id: provider.into(),
        brand: Some(Brand::of(provider)),
        target: Some(target.into()),
        phase: phase.into(),
        tool: Some("mcp__files__read_file".into()),
        message: "Calling tool".into(),
        ..Event::default()
    };
    let now = Instant::now();
    app.works.note(&event("thinking"), now - Duration::from_secs(seconds));
    app.works.note(&event(phase), now);
}

fn closed(app: &mut Notch) {
    app.expanded = false;
    app.closed.tokens = 42_300_000;
    app.closed.time = 1.0;
}

fn copied(app: &mut Notch) {
    app.tab = Tab::Shelf;
    for file in ["/tmp/plan.pdf", concat!(env!("CARGO_MANIFEST_DIR"), "/assets/providers/deepseek.png"), env!("CARGO_MANIFEST_DIR")] {
        app.on_file_drop_in(None, DroppedFile::from_path_raw(file.into()), (0.0, 0.0));
    }
    let seen: Vec<_> = app.shelf.files.iter().map(|f| (f.id, look_at(&f.path))).collect();
    for (id, info) in seen {
        app.update(Msg::Shelf(ShelfMsg::Seen(id, info.into())));
    }
    let thumb = (0..192 * 120).flat_map(|i| [(i % 192) as u8, 90, (i / 192) as u8 + 100, 255]).collect();
    let picture = Picture { width: 1920, height: 1200, thumb: (192, 120, thumb), png: Vec::new() };
    let clips = [
        Clip::Files(vec!["/tmp/plan.pdf".into(), "/tmp/b.pdf".into()]),
        Clip::Text("#ffd60a".into()),
        Clip::Image(picture.into()),
        Clip::Text("https://github.com/Eay-Core/eay-notch/pull/9".into()),
        Clip::Text("fn main() {\n    println!(\"hello\");\n    another_line();\n}".into()),
        Clip::Text("cargo test".into()),
    ];
    for clip in clips {
        app.update(Msg::Shelf(ShelfMsg::Clipped(clip)));
    }
    let first = app.shelf.clips.last().unwrap().id;
    app.update(Msg::Shelf(ShelfMsg::Pin(first)));
}

fn usage(range: Range, days: &[u64]) -> UsageMsg {
    let share = |id: &str, name: &str, tokens, micros| Share { name: name.into(), brand: Brand::of(id), tokens, micros };
    let providers: Vec<Share> = [
        ("antigravity", 83_400_000, 8_560_000),
        ("nvidia", 33_000_000, 2_790_000),
        ("claude", 28_200_000, 83_600_000),
        ("openai", 9_100_000, 6_200_000),
        ("minimax-code-global", 1_600_000, 128_000),
        ("my-proxy", 600_000, 0),
    ]
    .map(|(id, tokens, micros)| share(id, id, tokens, micros))
    .into();
    let usage = Usage {
        requests: 5_471,
        tokens: providers.iter().map(|p| p.tokens).sum(),
        cached: 93_000_000,
        micros: 95_870_000,
        days: days.iter().zip(1..).map(|(tokens, n)| Day { label: format!("{n} Dec"), tokens: *tokens, requests: 182, micros: 3_190_000, until: None }).collect(),
        providers,
        models: vec![
            share("antigravity", "gemini-3.8-flash-medium", 44_300_000, 6_091_000),
            share("nvidia", "nemotron-3-ultra-550b-a55b", 26_100_000, 1_870_000),
            share("claude", "claude-sonnet-5-5", 16_600_000, 35_145_000),
        ],
        apps: vec![share("eay-code", "eay-code", 90_000_000, 60_000_000), share("claude-code", "claude-code", 20_000_000, 9_000_000)],
    };
    UsageMsg::Loaded(range, Ok(usage))
}

fn limits() -> UsageMsg {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    let window = |name: &str, left, hours: u64| Window { name: name.into(), left, resets_at: Some(now + hours * 3_600 + 1_500) };
    let account = |id: &str, plan: &str, windows| Account { brand: Brand::of(id), plan: plan.into(), windows };
    let accounts = vec![
        account("codex", "Plus", vec![window("Session (5h)", 8, 1), window("Weekly (7d)", 44, 90)]),
        account("claude", "Claude Code", vec![window("Session (5h)", 30, 3), window("Weekly (7d)", 21, 15)]),
        account("antigravity", "Free", vec![window("Claude & GPT (Weekly)", 99, 153)]),
    ];
    UsageMsg::Limits(Ok(Limits { accounts, full: ["copilot", "kiro"].map(Brand::of).into(), unknown: vec![Brand::of("cline")] }))
}

fn week(app: &mut Notch) {
    app.tab = Tab::Usage;
    app.update(Msg::Usage(UsageMsg::Range(Range::Week)));
    app.update(Msg::Usage(usage(Range::Week, &[0, 4_413, 0, 1_400, 0, 3_000, 22_178])));
}

type Setup = fn(&mut Notch);
const SCENES: &[(&str, Setup)] = &[
    ("closed", closed),
    ("closed-offline", |app| {
        closed(app);
        (app.connected, app.closed.time) = (false, 4.0);
    }),
    ("closed-waiting", |app| {
        closed(app);
        app.approvals = vec![Approval { id: "a".into(), agent: None, tool: "run_command".into(), arguments: serde_json::json!({}) }];
    }),
    ("closed-working", |app| {
        closed(app);
        app.closed.time = 0.9;
        work(app, "claude", "cc/claude-sonnet-5-5", "thinking", 40);
    }),
    ("closed-agents", |app| {
        closed(app);
        app.closed.time = 0.6;
        busy(app);
        work(app, "gemini", "gm/gemini-3.8-flash", "thinking", 12);
    }),
    ("closed-done", |app| {
        closed(app);
        app.prefs.tell_done = false;
        work(app, "claude", "cc/claude-sonnet-5-5", "completed", 312);
        let done = app.works.0.pop().unwrap();
        app.announce(done);
    }),
    ("agents", busy),
    ("approval", |app| {
        busy(app);
        let arguments = serde_json::json!({ "command": "cargo publish --dry-run" });
        app.approvals = vec![Approval { id: "a".into(), agent: Some("builder".into()), tool: "run_command".into(), arguments }];
    }),
    ("question", |app| {
        let prompt = |question: &str, options: &[&str], multi_select| Prompt {
            question: question.into(),
            options: options.iter().map(|o| (*o).into()).collect(),
            multi_select,
        };
        let questions = vec![
            prompt("Which database should the new service use?", &["PostgreSQL", "SQLite", "Keep the current one"], false),
            prompt("Which platforms?", &["macOS", "Windows", "Linux"], true),
        ];
        let question = Question { id: "q".into(), agent: Some("builder".into()), questions };
        app.update(Msg::Agents(AgentsMsg::Waiting(Waiting { questions: vec![question], ..Waiting::default() })));
        app.update(Msg::Agents(AgentsMsg::Pick(0, 1)));
    }),
    ("offline", |app| app.connected = false),
    ("ask", |app| app.tab = Tab::Ask),
    ("ask-running", |app| {
        app.tab = Tab::Ask;
        app.ask.draft = "What changed since the last release?".into();
        app.update(Msg::Ask(AskMsg::Send));
        app.ask.running.as_mut().unwrap().entry.answer = "Three things so far:\n\n- **Windows** support\n- A global shortcut".into();
        app.runs = vec![run("r1", "builder", "Reading CHANGELOG.md")];
    }),
    ("ask-picker", |app| {
        app.tab = Tab::Ask;
        app.update(Msg::Ask(AskMsg::Pick(Picker::Agent)));
    }),
    ("usage-today", |app| {
        app.tab = Tab::Usage;
        app.update(Msg::Usage(usage(Range::Today, &[1])));
        app.update(Msg::Usage(limits()));
    }),
    ("usage-month", |app| {
        app.tab = Tab::Usage;
        app.update(Msg::Usage(UsageMsg::Range(Range::Month)));
        let days: Vec<u64> = (0..30).map(|d| if d % 5 == 1 { 0 } else { d * 7_919 % 53 * 100_000 }).collect();
        app.update(Msg::Usage(usage(Range::Month, &days)));
    }),
    ("shelf", copied),
    ("shelf-empty", |app| app.tab = Tab::Shelf),
    ("usage-loading", |app| {
        app.tab = Tab::Usage;
        app.usage.loading = vec![Range::All];
        app.closed.time = 1.3;
        app.update(Msg::Usage(UsageMsg::Range(Range::All)));
    }),
    ("usage-calendar", |app| {
        week(app);
        app.update(Msg::Usage(UsageMsg::Range(Range::Between(20_420, 20_433))));
        app.update(Msg::Usage(usage(Range::Between(20_420, 20_433), &[4, 6, 2, 9, 7, 0, 3, 5, 8, 2, 1, 6, 4, 7])));
        app.update(Msg::Usage(UsageMsg::Pick));
        app.update(Msg::Usage(UsageMsg::Turn(Side::First, -1)));
    }),
    ("usage-week", week),
    ("usage-week-hover", week),
    ("timer", |app| {
        app.tab = Tab::Timer;
        for (day, minutes) in [(20_435, 50), (20_437, 25), (20_438, 100), (20_439, 75), (20_440, 50)] {
            app.focus.add(day, minutes);
        }
    }),
    ("timer-running", |app| {
        app.tab = Tab::Timer;
        app.timer.done = 2;
        app.update(Msg::Timer(TimerMsg::Toggle));
        app.timer.left = 1_000;
    }),
    ("timer-closed", |app| {
        app.expanded = false;
        app.update(Msg::Timer(TimerMsg::Toggle));
        app.timer.left = 1_000;
    }),
    ("timer-break", |app| {
        app.tab = Tab::Timer;
        app.timer.done = 4;
        app.update(Msg::Timer(TimerMsg::Phase(Phase::LongBreak)));
    }),
    ("tools", |app| {
        app.tab = Tab::Tools;
        app.tools.awake = true;
        app.tools.load = Some(Load { cpu: 34, memory: 68, free_gb: 212 });
    }),
    ("music-off", |app| app.tab = Tab::Music),
    ("music-idle", |app| {
        app.tab = Tab::Music;
        app.update(Msg::Music(MusicMsg::Follow));
        app.music.players = vec!["Spotify", "Apple Music"];
    }),
    ("music", playing),
    ("music-record", |app| {
        playing(app);
        app.update(Msg::Prefs(PrefsMsg::Cover(CoverStyle::Record)));
    }),
    ("music-theme", |app| {
        singing(app);
        app.update(Msg::Prefs(PrefsMsg::Cover(CoverStyle::Cover)));
        app.update(Msg::Prefs(PrefsMsg::Backdrop(Backdrop::Theme)));
    }),
    ("music-theme-light", |app| {
        singing(app);
        app.update(Msg::Prefs(PrefsMsg::Theme(ThemePreset::FrostLight)));
        app.update(Msg::Prefs(PrefsMsg::Backdrop(Backdrop::Theme)));
    }),
    ("music-lyrics", singing),
    ("music-turntable", |app| {
        playing(app);
        app.update(Msg::Prefs(PrefsMsg::Cover(CoverStyle::Turntable)));
        app.update(Msg::Prefs(PrefsMsg::Record(RecordKind::Splatter)));
    }),
    ("music-turntable-lyrics", |app| {
        singing(app);
        app.update(Msg::Prefs(PrefsMsg::Cover(CoverStyle::Turntable)));
        app.update(Msg::Prefs(PrefsMsg::Record(RecordKind::Picture)));
        app.update(Msg::Prefs(PrefsMsg::Words(WordMotion::Ball)));
    }),
    ("music-cassette", |app| {
        playing(app);
        app.update(Msg::Prefs(PrefsMsg::Cover(CoverStyle::Cassette)));
    }),
    ("music-cassette-lyrics", |app| {
        singing(app);
        app.update(Msg::Prefs(PrefsMsg::Cover(CoverStyle::Cassette)));
        app.update(Msg::Prefs(PrefsMsg::Words(WordMotion::Sweep)));
    }),
    ("music-loading", |app| {
        playing(app);
        app.update(Msg::Music(MusicMsg::ShowLyrics));
    }),
    ("music-closed", |app| {
        playing(app);
        app.expanded = false;
    }),
    ("actions", |app| {
        actions(app, Login::Cli, &[
            ("feat: workflow runs in the notch, with a title that is much too long for one line of the panel", "Eay-Core/eay-notch", actions::State::Running, 45),
            ("fix: a bug", "Eay-Core/eay-core", actions::State::Queued, 190),
            ("Release 1.2", "someone/website", actions::State::Waiting, 7_500),
        ]);
    }),
    ("actions-light", |app| {
        app.update(Msg::Prefs(PrefsMsg::Theme(ThemePreset::FrostLight)));
        actions(app, Login::Cli, &[("fix: a bug", "Eay-Core/eay-core", actions::State::Queued, 190)]);
    }),
    ("actions-idle", |app| actions(app, Login::Cli, &[])),
    ("actions-out", |app| actions(app, Login::Out, &[])),
    ("actions-loading", |app| app.tab = Tab::Actions),
];

fn playing(app: &mut Notch) {
    app.tab = Tab::Music;
    app.update(Msg::Music(MusicMsg::Follow));
    let song = Playing {
        id: "1".into(),
        player: "Spotify".into(),
        title: "A song with quite a long title for one line".into(),
        artist: "Somebody".into(),
        duration: 214_000,
        position: 72_000,
        playing: true,
        cover: None,
    };
    app.update(Msg::Music(MusicMsg::Now(Ok(Some(song)))));
    let pixels: Vec<u8> = (0..320 * 320).flat_map(|i| [230 - (i / 320 / 3) as u8, (i % 320 / 3) as u8 + 40, (i / 320 / 2) as u8 + 30, 255]).collect();
    let cover = std::sync::Arc::new(crate::core::cover::Cover::new(320, 320, &pixels));
    app.update(Msg::Music(MusicMsg::Cover("1".into(), Some(cover))));
}

fn singing(app: &mut Notch) {
    playing(app);
    app.update(Msg::Music(MusicMsg::ShowLyrics));
    let lines = [
        "", "The first line is over", "So is the second one", "This one is being sung right now, and it needs two rows",
        "Here comes the next one", "", "And the one after the break", "Then another line", "And the last one",
];
    let lines = lines.iter().zip(0..).map(|(l, n)| (n * 22_000, l.to_string())).collect();
    app.update(Msg::Music(MusicMsg::Lyrics("1".into(), Lyrics::Synced(lines))));
}

fn actions(app: &mut Notch, login: Login, runs: &[(&str, &str, actions::State, i64)]) {
    let run = |&(title, repo, state, seconds): &(&str, &str, actions::State, i64)| actions::Run {
        repo: repo.into(),
        title: title.into(),
        workflow: "CI".into(),
        branch: "feat/github-actions".into(),
        state,
        seconds,
        url: String::new(),
    };
    app.tab = Tab::Actions;
    app.update(Msg::Actions(ActionsMsg::Found(0, Ok(Found { login, runs: runs.iter().map(run).collect(), hidden: Vec::new() }))));
}

const PAGES: &[(&str, Setup)] = &[
    ("settings-general", |_| {}),
    ("settings-appearance", |app| app.page = Page::Appearance),
    ("settings-music", |app| {
        app.page = Page::Music;
        app.update(Msg::Music(MusicMsg::Follow));
    }),
    ("settings-github", |app| {
        app.page = Page::GitHub;
        app.update(Msg::Actions(ActionsMsg::Login(Login::Out)));
    }),
    ("settings-github-cli", |app| {
        app.page = Page::GitHub;
        app.update(Msg::Actions(ActionsMsg::Login(Login::Cli)));
        app.actions.repos = "rust-lang/rust".into();
    }),
    ("settings-updates", |app| {
        app.page = Page::Updates;
        app.service.installed = true;
        app.service.version = Some("0.19.0".into());
        app.update(Msg::Update(UpdateMsg::Checked(Ok(("99.0.0".into(), "0.20.0".into())), false)));
        busy(app);
    }),
    ("settings-light", |app| app.update(Msg::Prefs(PrefsMsg::Theme(crate::core::theme::ThemePreset::FrostLight)))),
];

#[test]
#[ignore = "needs a GPU, and someone to look at the result"]
fn shots() {
    let only = std::env::var("SHOTS").unwrap_or_default();
    let wanted = |(name, _): &&(&str, Setup)| only.split(',').any(|start| name.starts_with(start));
    let (w, h) = CANVAS;
    let mut gpu = HeadlessRenderer::new((w * SCALE) as u32, (h * SCALE) as u32, SCALE).unwrap();
    let mut text = TextEngine::new();
    for (name, setup) in SCENES.iter().filter(wanted) {
        let mut app = Notch::new(Gateway::new(String::new()));
        connected(&mut app);
        // The glass itself is drawn by the system, so only the solid panel looks like the real one.
        if app.is_glass() {
            app.update(Msg::Prefs(PrefsMsg::LiquidGlass));
        }
        setup(&mut app);
        let mut ui = TestHarness::with_size(app, w, h);
        for _ in 0..60 {
            ui.advance(1.0 / 30.0);
        }
        let theme = *ui.app().theme();
        let mut arena = UiArena::default();
        (arena.viewport_width, arena.viewport_height) = (w, h);
        arena.measured_heights = ui.arena().measured_heights.clone();
        let root = ui.app().view(&mut arena, &theme);
        let mut pixels = gpu.render_scene(&mut arena, &mut text, root, DESKTOP).unwrap();
        if name.ends_with("-hover") {
            // The layout is known now, so a second frame can react to a pointer over the chart.
            arena.pointer.pos = Some((w * 0.3, 170.0));
            arena.clear();
            let root = ui.app().view(&mut arena, &theme);
            pixels = gpu.render_scene(&mut arena, &mut text, root, DESKTOP).unwrap();
        }
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("target/shots/{name}.png"));
        save_png(&path, gpu.width(), gpu.height(), &pixels).unwrap();
    }

    let (w, h) = SETTINGS_SIZE;
    let mut gpu = HeadlessRenderer::new((w * SCALE) as u32, (h * SCALE) as u32, SCALE).unwrap();
    for (name, setup) in PAGES.iter().filter(wanted) {
        let mut app = Notch::new(Gateway::new(String::new()));
        connected(&mut app);
        setup(&mut app);
        let theme = *app.theme();
        let mut arena = UiArena::default();
        (arena.viewport_width, arena.viewport_height) = (w, h);
        let root = super::settings(&app, &mut arena, &theme);
        let pixels = gpu.render_scene(&mut arena, &mut text, root, DESKTOP).unwrap();
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("target/shots/{name}.png"));
        save_png(&path, gpu.width(), gpu.height(), &pixels).unwrap();
    }
}
