//! Pictures of the panel in its main states, drawn off screen. Look at them after a change:
//! `cargo test shots -- --ignored` writes them to `target/shots`.

use crate::app::{AgentsMsg, AskMsg, Msg, Notch, Picker, PrefsMsg, ShelfMsg, Tab, TimerMsg, UpdateMsg, UsageMsg};
use crate::core::gateway::{Approval, Event, Gateway, Prompt, Question, Targets, Waiting};
use crate::core::brand::Brand;
use crate::core::limits::{Account, Limits, Window};
use crate::core::shelf::Clip;
use crate::core::timer::Phase;
use crate::core::usage::{Day, Range, Share, Usage};
use crate::platform::{BatteryInfo, CANVAS};
use eayui_core::headless::{HeadlessRenderer, save_png};
use eayui_core::text::TextEngine;
use eayui_core::{DroppedFile, EayApp, Rgba, TestHarness, UiArena};

const SCALE: f32 = 2.0;
/// Stands in for the desktop.
const DESKTOP: Rgba = Rgba::rgba8(96, 125, 160, 255);

fn run(id: &str, agent: &str, message: &str) -> Event {
    Event { id: id.into(), agent: Some(agent.into()), phase: "thinking".into(), message: message.into() }
}

fn connected(app: &mut Notch) {
    app.expanded = true;
    app.connected = true;
    app.battery = Some(BatteryInfo { percent: 82, charging: false });
    app.clock = "14:05".into();
    app.ask.targets = Targets {
        agents: ["builder", "reviewer", "researcher"].map(String::from).into(),
        projects: vec![("p1".into(), "eay-notch".into()), ("p2".into(), "eay-core".into())],
    };
}

fn busy(app: &mut Notch) {
    app.runs = vec![run("r1", "builder", "Reading src/app.rs"), run("r2", "reviewer", "Thinking")];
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
        days: days.iter().zip(1..).map(|(tokens, n)| Day { label: format!("{n} Dec"), tokens: *tokens, requests: 182, micros: 3_190_000 }).collect(),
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
    ("closed", |app| app.expanded = false),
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
    ("shelf", |app| {
        app.tab = Tab::Shelf;
        app.on_file_drop(DroppedFile::from_path_raw("/tmp/plan.pdf".into()), (0.0, 0.0));
        app.update(Msg::Shelf(ShelfMsg::Clipped(Clip::Text("cargo test".into()))));
    }),
    ("usage-week", week),
    ("usage-week-hover", week),
    ("timer", |app| app.tab = Tab::Timer),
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
    ("updates", |app| {
        app.tab = Tab::Prefs;
        app.service.installed = true;
        app.service.version = Some("0.19.0".into());
        app.update(Msg::Update(UpdateMsg::Checked(Ok(("99.0.0".into(), "0.20.0".into())), false)));
        busy(app);
    }),
    ("tools", |app| app.tab = Tab::Tools),
    ("settings", |app| app.tab = Tab::Prefs),
];

#[test]
#[ignore = "needs a GPU, and someone to look at the result"]
fn shots() {
    let (w, h) = CANVAS;
    let mut gpu = HeadlessRenderer::new((w * SCALE) as u32, (h * SCALE) as u32, SCALE).unwrap();
    let mut text = TextEngine::new();
    for (name, setup) in SCENES {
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
}
