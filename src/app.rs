//! Application state, messages, island motion, hover handling, and `EayApp` impl.

mod agents;
mod ask;
mod gateway;
mod island;
mod prefs;
mod shelf;
mod timer;
mod update;
mod usage;

pub use agents::{AgentsMsg, Reply};
pub use ask::{AskMsg, Picker};
pub use gateway::GatewayMsg;
pub use prefs::PrefsMsg;
pub use shelf::ShelfMsg;
pub use timer::TimerMsg;
pub use update::{UpdateMsg, VERSION};
pub use usage::UsageMsg;

use crate::core::gateway::{Approval, Event, Gateway, Question, Waiting};
use crate::core::prefs::Prefs;
use crate::core::shelf::{Clip, Shelf};
use crate::core::theme;
use crate::core::timer::Timer;
use crate::platform::gateway::find as find_gateway;
use crate::platform::{self, BatteryInfo, QuickAction, Shape, Tile, hotkey, pasteboard, system, window};
use crate::ui;
use eayui_core::{AppHandle, DroppedFile, EayApp, EayTheme, Message, NodeId, Rgba, ScrollId, UiArena, WindowConfig, spawn};
use std::time::{Duration, Instant};
use winit::keyboard::{ModifiersState, NamedKey};

pub const FIELD_TASK: u64 = 1;
pub const FIELD_NOTE: u64 = 2;
/// Own words for a prompt of the open question: this plus the number of the prompt.
pub const FIELD_ANSWER: u64 = 100;

/// Scroll area of a tab: this plus [`Tab::key`].
pub const SCROLL_BODY: ScrollId = 1;

/// Natural height of a tab: this plus [`Tab::key`].
pub const MEASURE_BODY: u64 = 0xEA7_0100;
pub const MEASURE_FOOTER: u64 = 0xEA7_0200;

pub const QUICK_PROMPTS: &[(&str, &str)] = &[
    ("Repo status", "Give a short status check on the current project."),
    ("Summarize diff", "Summarize the most recent changes concisely."),
    ("Find risks", "Point out any likely bugs or risks to double check."),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Tab {
    Agents,
    Ask,
    Shelf,
    Timer,
    Tools,
    Prefs,
    Usage,
}

impl Tab {
    pub fn key(self) -> u64 {
        match self {
            Tab::Agents => 1,
            Tab::Ask => 2,
            Tab::Timer => 3,
            Tab::Tools => 4,
            Tab::Prefs => 5,
            Tab::Shelf => 6,
            Tab::Usage => 7,
        }
    }
}

#[derive(Clone, PartialEq, Eq, Hash)]
pub enum Msg {
    Attach,
    Toggle,
    TogglePin,
    SelectTab(Tab),
    /// The pointer entered (`true`) or left the island.
    Hover(bool),
    /// The pointer stayed where it was for the configured delay.
    HoverSettled(u64),
    PreviewAnim,
    PreviewReopen,
    Prefs(PrefsMsg),
    Quit,
    /// The gateway's version, and what waits for a person.
    Connected(String, Waiting),
    /// Why, and whether `eay-gateway` is installed on this computer.
    Disconnected(String, bool),
    Gateway(GatewayMsg),
    Agents(AgentsMsg),
    Ask(AskMsg),
    Usage(UsageMsg),
    Failed(String),
    CopyText(String, String),
    PasteToNote,
    Pasted(Option<String>),
    ClearNote,
    Timer(TimerMsg),
    Update(UpdateMsg),
    SystemSnapshot(Option<BatteryInfo>, String),
    RunAction(QuickAction),
    ToggleAwake,
    Awake(Result<bool, String>),
    Shelf(ShelfMsg),
    Feedback(String),
}

impl Message for Msg {}

pub struct Notch {
    theme: EayTheme,
    pub gateway: Gateway,
    handle: Option<AppHandle>,
    pub prefs: Prefs,
    /// Where the island is this frame.
    pub shape: Shape,
    /// `0` is the closed notch, `1` the open panel.
    pub openness: f32,
    /// Height the open panel is heading to.
    pub panel_height: f32,
    /// Draw once more, because content heights are only known after a layout.
    remeasure: bool,
    pub expanded: bool,
    pub pinned: bool,
    hovering: bool,
    hover_gen: u64,
    opened_at: Instant,
    pub tab: Tab,
    pub connected: bool,
    pub offline: String,
    pub service: gateway::Service,
    pub runs: Vec<Event>,
    pub recent_runs: Vec<Event>,
    pub approvals: Vec<Approval>,
    pub questions: Vec<Question>,
    /// Answers so far to the first of `questions`, one for each of its prompts.
    pub replies: Vec<Reply>,
    pub usage: usage::UsageTab,
    pub ask: ask::Ask,
    /// Opened with the shortcut, so the app before gets the keyboard back.
    summoned: bool,
    pub error: Option<String>,
    pub feedback: Option<String>,
    pub timer: Timer,
    /// Counts the starts of the timer.
    timer_start: u64,
    pub updates: update::Updates,
    pub note: String,
    pub battery: Option<BatteryInfo>,
    pub clock: String,
    pub shelf: Shelf,
    files_over: bool,
    /// Glass tiles as last placed, to notice when they still move.
    tiles: Vec<Tile>,
    /// Keeping the computer from sleeping.
    pub awake: bool,
}

impl Notch {
    pub fn new(gateway: Gateway) -> Self {
        let prefs = Prefs::load();
        let theme = theme::build_theme(prefs.theme_preset, prefs.accent);
        Self {
            theme,
            gateway,
            handle: None,
            prefs,
            shape: window::compact(),
            openness: 0.0,
            panel_height: 240.0,
            remeasure: false,
            expanded: false,
            pinned: false,
            hovering: false,
            hover_gen: 0,
            opened_at: Instant::now(),
            tab: Tab::Agents,
            connected: false,
            offline: "connecting".into(),
            service: gateway::Service::default(),
            runs: Vec::new(),
            recent_runs: Vec::new(),
            approvals: Vec::new(),
            questions: Vec::new(),
            replies: Vec::new(),
            usage: usage::UsageTab::default(),
            ask: ask::Ask::default(),
            summoned: false,
            error: None,
            feedback: None,
            timer: Timer::default(),
            timer_start: 0,
            updates: update::Updates::default(),
            note: String::new(),
            battery: None,
            clock: "--:--".into(),
            shelf: Shelf::default(),
            files_over: false,
            tiles: Vec::new(),
            awake: false,
        }
    }

    /// Short text and dot colour for the closed notch.
    pub fn status(&self) -> (String, Rgba) {
        const GREEN: Rgba = Rgba::rgba8(48, 209, 88, 255);
        if !self.approvals.is_empty() {
            ("Approve".into(), Rgba::rgba8(255, 159, 10, 255))
        } else if !self.questions.is_empty() {
            ("Question".into(), Rgba::rgba8(255, 159, 10, 255))
        } else if !self.runs.is_empty() {
            (format!("{} running", self.runs.len()), Rgba::rgba8(10, 132, 255, 255))
        } else if self.timer.is_running() {
            (platform::format_timer(self.timer.left), GREEN)
        } else if !self.connected {
            ("Offline".into(), Rgba::rgba8(142, 142, 147, 255))
        } else {
            (if self.prefs.show_clock { self.clock.clone() } else { String::new() }, GREEN)
        }
    }

    fn refresh_system(&self) {
        if let Some(handle) = self.handle.clone() {
            spawn(move || {
                handle.dispatch(Msg::SystemSnapshot(system::read_battery(), system::clock().0));
            });
        }
    }

    fn run(&self, work: impl FnOnce(&Gateway) -> Msg + Send + 'static) {
        if let Some(handle) = self.handle.clone() {
            let gateway = self.gateway.clone();
            spawn(move || handle.dispatch(work(&gateway)));
        }
    }

    fn open_tab(&mut self, tab: Tab) {
        self.tab = tab;
        self.feedback = None;
        self.ask.picker = None;
        match tab {
            Tab::Prefs => self.check_service(),
            Tab::Ask => self.load_targets(),
            Tab::Usage => self.refresh_usage(),
            _ => {}
        }
    }

    /// Closes the panel from the keyboard.
    fn dismiss(&mut self) {
        self.set_expanded(false);
        if std::mem::take(&mut self.summoned) {
            window::give_back_focus();
        }
    }
}

impl EayApp for Notch {
    type Msg = Msg;

    fn title(&self) -> &str {
        "eay-notch"
    }

    fn window(&self) -> WindowConfig {
        // eayui asks for this right before it creates the window, after winit set up the app.
        window::hide_from_dock();
        let (w, h) = platform::CANVAS;
        WindowConfig::new()
            .size(w.into(), h.into())
            .decorations(false)
            .resizable(false)
            .transparent(true)
    }

    fn theme(&self) -> &EayTheme {
        &self.theme
    }

    fn on_start(&mut self, handle: AppHandle) {
        self.handle = Some(handle.clone());
        handle.dispatch(Msg::Attach);
        self.refresh_system();

        pasteboard::set_watching(self.prefs.clipboard_history);
        let clip_handle = handle.clone();
        spawn(move || pasteboard::watch(|clip| clip_handle.dispatch(Msg::Shelf(ShelfMsg::Clipped(clip)))));

        let summon_handle = handle.clone();
        hotkey::listen(move || summon_handle.dispatch(Msg::Ask(AskMsg::Summon)));

        update::watch(handle.clone());
        let hover_handle = handle.clone();
        spawn(move || {
            let mut inside = false;
            for tick in 0_u64.. {
                std::thread::sleep(Duration::from_millis(30));
                if tick % 32 == 0 {
                    window::keep_in_place();
                }
                // A wider edge on the way out, so the border does not flicker.
                let now = window::is_mouse_inside(if inside { 10.0 } else { 2.0 });
                if now != inside {
                    inside = now;
                    hover_handle.dispatch(Msg::Hover(inside));
                }
            }
        });

        let sys_handle = handle.clone();
        spawn(move || loop {
            std::thread::sleep(Duration::from_secs(30));
            sys_handle.dispatch(Msg::SystemSnapshot(system::read_battery(), system::clock().0));
        });

        let gateway = self.gateway.clone();
        spawn(move || loop {
            let result = gateway.follow(
                |version, waiting| handle.dispatch(Msg::Connected(version, waiting)),
                |event, waiting| {
                    handle.dispatch(Msg::Agents(AgentsMsg::Event(event)));
                    if let Some(waiting) = waiting {
                        handle.dispatch(Msg::Agents(AgentsMsg::Waiting(waiting)));
                    }
                },
            );
            let reason = result.err().unwrap_or_else(|| "the event stream ended".into());
            handle.dispatch(Msg::Disconnected(reason, find_gateway().is_some()));
            std::thread::sleep(Duration::from_secs(3));
        });
    }

    fn on_frame(&mut self, arena: &mut UiArena, _theme: &EayTheme) {
        arena.reduced_motion = arena.prefers_reduced_motion;
        self.follow_file_drag(arena.files_hovering);
        self.step_island(arena);
        self.step_tiles(arena);
        self.step_focus(arena);
        if std::mem::take(&mut self.remeasure)
            && let Some(handle) = &self.handle
        {
            handle.request_redraw();
        }
    }

    fn update(&mut self, msg: Msg) {
        self.remeasure = true;
        match msg {
            Msg::Attach => { window::attach(); self.sync_glass(); self.sync_shortcut(); }
            // Hovering already opened it, so the click that follows must not close it again.
            Msg::Toggle => if !self.expanded || self.opened_at.elapsed() > Duration::from_millis(600) {
                self.set_expanded(!self.expanded);
            },
            Msg::TogglePin => self.pinned = !self.pinned,
            Msg::SelectTab(tab) => self.open_tab(tab),
            Msg::Hover(inside) => self.set_hovering(inside),
            Msg::HoverSettled(id) => if id == self.hover_gen { self.hover_settled(); },
            Msg::PreviewAnim => {
                self.set_expanded(false);
                if let Some(handle) = self.handle.clone() {
                    spawn(move || { std::thread::sleep(Duration::from_millis(700)); handle.dispatch(Msg::PreviewReopen); });
                }
            }
            Msg::PreviewReopen => { self.tab = Tab::Prefs; self.set_expanded(true); }
            Msg::Prefs(msg) => self.update_prefs(msg),
            // Without a Dock icon or a menu this is the only way out.
            Msg::Quit => std::process::exit(0),
            Msg::Connected(version, waiting) => { self.gateway_connected(version); self.announce_updates(); self.runs.clear(); self.set_waiting(waiting); self.refresh_usage(); self.load_targets(); }
            Msg::Disconnected(reason, installed) => { self.gateway_lost(reason, installed); self.runs.clear(); self.set_waiting(Waiting::default()); }
            Msg::Gateway(msg) => self.update_gateway(msg),
            Msg::Agents(msg) => self.update_agents(msg),
            Msg::Ask(msg) => self.update_ask(msg),
            Msg::Usage(msg) => self.update_usage(msg),
            Msg::Failed(e) => self.error = Some(e),
            Msg::CopyText(text, label) => {
                if let Some(handle) = self.handle.clone() {
                    spawn(move || match pasteboard::copy(&Clip::Text(text)) {
                        Ok(()) => handle.dispatch(Msg::Feedback(label)),
                        Err(e) => handle.dispatch(Msg::Failed(e)),
                    });
                }
            }
            Msg::PasteToNote => {
                if let Some(handle) = self.handle.clone() {
                    spawn(move || handle.dispatch(Msg::Pasted(pasteboard::text())));
                }
            }
            Msg::Pasted(Some(text)) => { self.feedback = Some(format!("Pasted {} characters", text.chars().count())); self.note = text; self.error = None; }
            Msg::Pasted(None) => self.error = Some("There is no text on the clipboard".into()),
            Msg::ClearNote => self.note.clear(),
            Msg::Timer(msg) => self.update_timer(msg),
            Msg::Update(msg) => self.update_updates(msg),
            Msg::SystemSnapshot(batt, clock) => { self.battery = batt; self.clock = clock; }
            Msg::RunAction(action) => {
                if let Some(handle) = self.handle.clone() {
                    spawn(move || match system::run_quick_action(action) {
                        Ok(msg) => handle.dispatch(Msg::Feedback(msg)),
                        Err(e) => handle.dispatch(Msg::Failed(e)),
                    });
                }
            }
            Msg::Shelf(msg) => self.update_shelf(msg),
            Msg::ToggleAwake => {
                let on = !self.awake;
                if let Some(handle) = self.handle.clone() {
                    spawn(move || handle.dispatch(Msg::Awake(system::set_awake(on).map(|()| on))));
                }
            }
            Msg::Awake(Ok(on)) => {
                self.awake = on;
                self.error = None;
                self.feedback = Some(format!("Your {} {}", platform::DEVICE, if on { "stays awake" } else { "can sleep again" }));
            }
            Msg::Awake(Err(e)) => self.error = Some(e),
            Msg::Feedback(text) => { self.error = None; self.feedback = Some(text); }
        }
    }

    fn on_field_change(&mut self, field: u64, text: &str) {
        self.remeasure = true;
        match field { FIELD_TASK => self.ask.draft = text.to_string(), FIELD_NOTE => self.note = text.to_string(), _ => self.type_answer(field, text) }
    }

    fn on_field_submit(&mut self, field: u64) {
        match field { FIELD_TASK => self.update_ask(AskMsg::Send), FIELD_NOTE => {} _ => self.update_agents(AgentsMsg::Answer) }
    }

    fn on_key_named(&mut self, key: NamedKey, _modifiers: ModifiersState) {
        if key == NamedKey::Escape && self.expanded {
            self.dismiss();
        }
    }

    fn on_file_drop(&mut self, file: DroppedFile, _pos: (f32, f32)) {
        if let Some(path) = file.path() {
            self.add_files([path.to_path_buf()]);
        }
    }

    fn view(&self, arena: &mut UiArena, t: &EayTheme) -> NodeId {
        ui::root(self, arena, t)
    }
}
