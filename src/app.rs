//! Application state, messages, island motion, hover handling, and `EayApp` impl.

mod actions;
mod agents;
mod ask;
mod closed;
mod gateway;
mod island;
mod music;
mod prefs;
mod shelf;
mod timer;
mod tools;
mod update;
mod usage;

pub use actions::{ActionsMsg, FIELD_REPOS, FIELD_TOKEN};
pub use agents::{AgentsMsg, Reply};
pub use ask::{AskMsg, Picker, QUICK_PROMPTS};
pub use closed::{ClosedMsg, Glance, face, snores};
pub use gateway::GatewayMsg;
pub use music::MusicMsg;
pub use prefs::{Page, PrefsMsg};
pub use shelf::{PREVIEWS, SEND_ZONE, ShelfMsg};
pub use timer::TimerMsg;
pub use tools::ToolMsg;
pub use update::{UpdateMsg, VERSION};
pub use usage::{Calendar, Side, UsageMsg};

use crate::core::focus;
use crate::core::gateway::{Approval, Event, Gateway, Question, Waiting};
use crate::core::prefs::Prefs;
use crate::core::shelf::Shelf;
use crate::core::theme;
use crate::core::timer::Timer;
use crate::core::work::Works;
use crate::platform::gateway::find as find_gateway;
use crate::platform::{self, BatteryInfo, Shape, Tile, hotkey, pasteboard, player, window};
use crate::ui;
use eayui_core::{AppHandle, DroppedFile, EayApp, EayTheme, Message, NodeId, ScrollId, UiArena, WindowConfig, WindowKey, spawn};
use std::time::{Duration, Instant};
use winit::keyboard::{ModifiersState, NamedKey};

pub const FIELD_TASK: u64 = 1;
pub const FIELD_NOTE: u64 = 2;
pub const FIELD_SEARCH: u64 = 5;
/// Own words for a prompt of the open question: this plus the number of the prompt.
pub const FIELD_ANSWER: u64 = 100;

/// Scroll area of a tab: this plus [`Tab::key`].
pub const SCROLL_BODY: ScrollId = 1;

/// Natural height of a tab: this plus [`Tab::key`].
pub const MEASURE_BODY: u64 = 0xEA7_0100;
pub const MEASURE_FOOTER: u64 = 0xEA7_0200;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Tab {
    Agents,
    Ask,
    Shelf,
    Timer,
    Tools,
    Usage,
    Music,
    /// Opens from Tools: the bar has no room for it.
    Actions,
}

impl Tab {
    pub fn key(self) -> u64 {
        self as u64 + 1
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
    Timer(TimerMsg),
    Update(UpdateMsg),
    /// Battery, `HH:MM`, and the days since 1970.
    SystemSnapshot(Option<BatteryInfo>, String, i64),
    Closed(ClosedMsg),
    Tool(ToolMsg),
    Actions(ActionsMsg),
    Music(MusicMsg),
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
    /// The same agents, but across the requests they send one after the other.
    pub works: Works,
    pub closed: closed::Closed,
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
    /// The user holds the dial of the timer.
    dialing: bool,
    pub focus: focus::Log,
    /// Days since 1970.
    pub today: i64,
    pub updates: update::Updates,
    pub tools: tools::Tools,
    pub actions: actions::Actions,
    pub music: music::Music,
    /// The settings window while it is open, and the page it shows.
    settings: Option<WindowKey>,
    pub page: Page,
    pub battery: Option<BatteryInfo>,
    pub clock: String,
    pub shelf: Shelf,
    /// Dropped to be sent, until the last of them is here.
    sending: Vec<std::path::PathBuf>,
    files_over: bool,
    /// Glass tiles as last placed, to notice when they still move.
    tiles: Vec<Tile>,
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
            works: Works::default(),
            closed: closed::Closed::default(),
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
            dialing: false,
            focus: focus::Log::load(),
            today: 0,
            updates: update::Updates::default(),
            tools: tools::Tools::default(),
            actions: actions::Actions::default(),
            music: music::Music::default(),
            settings: None,
            page: Page::default(),
            battery: None,
            clock: "--:--".into(),
            shelf: Shelf::default(),
            sending: Vec::new(),
            files_over: false,
            tiles: Vec::new(),
        }
    }

    fn refresh_system(&self) {
        self.run(|_| Self::snapshot());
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
            Tab::Ask => self.load_targets(),
            Tab::Usage => self.refresh_usage(),
            Tab::Music => self.music.players = crate::platform::player::installed(),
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
        player::listen();
        music::follow(handle.clone());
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
            sys_handle.dispatch(Self::snapshot());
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
        if self.is_settings_frame(arena) {
            return;
        }
        self.follow_file_drag(arena.files_hovering);
        self.step_island(arena);
        self.step_tiles(arena);
        self.step_focus(arena);
        self.step_music(arena.reduced_motion);
        self.step_load();
        self.step_actions();
        self.step_closed(arena.reduced_motion);
        self.step_shelf(arena);
        if std::mem::take(&mut self.remeasure)
            && let Some(handle) = &self.handle
        {
            handle.request_redraw();
        }
    }

    fn update(&mut self, msg: Msg) {
        // These steps never change a height, and they come ten times a second or more.
        self.remeasure |= !matches!(msg, Msg::Music(MusicMsg::Tick) | Msg::Closed(ClosedMsg::Beat));
        match msg {
            Msg::Attach => { window::attach(); self.sync_glass(); self.sync_shortcut(); }
            // Hovering already opened it, so the click that follows must not close it again.
            Msg::Toggle => if !self.expanded || self.opened_at.elapsed() > Duration::from_millis(600) {
                if self.expanded { self.set_expanded(false) } else { self.open_by_hand() }
            },
            Msg::TogglePin => self.pinned = !self.pinned,
            Msg::SelectTab(tab) => self.open_tab(tab),
            Msg::Hover(inside) => self.set_hovering(inside),
            Msg::HoverSettled(id) => if id == self.hover_gen { self.hover_settled(); },
            Msg::Prefs(msg) => self.update_prefs(msg),
            // Without a Dock icon or a menu this is the only way out.
            Msg::Quit => std::process::exit(0),
            Msg::Connected(version, waiting) => { self.gateway_connected(version); self.announce_updates(); self.runs.clear(); self.set_waiting(waiting); self.refresh_usage(); self.load_targets(); self.load_tokens(); }
            Msg::Disconnected(reason, installed) => { self.gateway_lost(reason, installed); self.runs.clear(); self.works = Works::default(); self.set_waiting(Waiting::default()); }
            Msg::Gateway(msg) => self.update_gateway(msg),
            Msg::Agents(msg) => self.update_agents(msg),
            Msg::Ask(msg) => self.update_ask(msg),
            Msg::Usage(msg) => self.update_usage(msg),
            Msg::Failed(e) => self.error = Some(e),
            Msg::Timer(msg) => self.update_timer(msg),
            Msg::Update(msg) => self.update_updates(msg),
            Msg::SystemSnapshot(batt, clock, today) => { self.battery = batt; self.clock = clock; self.new_day(today); }
            Msg::Closed(msg) => self.update_closed(msg),
            Msg::Tool(msg) => self.update_tools(msg),
            Msg::Actions(msg) => self.update_actions(msg),
            Msg::Music(msg) => self.update_music(msg),
            Msg::Shelf(msg) => self.update_shelf(msg),
            Msg::Feedback(text) => { self.error = None; self.feedback = Some(text); }
        }
    }

    fn on_field_change(&mut self, field: u64, text: &str) {
        self.remeasure = true;
        match field { FIELD_TASK => self.ask.draft = text.to_string(), FIELD_NOTE => self.tools.note = text.to_string(), FIELD_SEARCH => self.shelf.query = text.to_string(), FIELD_TOKEN | FIELD_REPOS => self.type_actions(field, text), _ => self.type_answer(field, text) }
    }

    fn on_field_submit(&mut self, field: u64) {
        match field { FIELD_TASK => self.update_ask(AskMsg::Send), FIELD_NOTE | FIELD_SEARCH => {} FIELD_TOKEN => self.update_actions(ActionsMsg::SaveToken), FIELD_REPOS => self.update_actions(ActionsMsg::SaveRepos), _ => self.update_agents(AgentsMsg::Answer) }
    }

    fn on_key_named(&mut self, key: NamedKey, _modifiers: ModifiersState) {
        if key == NamedKey::Escape {
            if self.expanded { self.dismiss() } else { self.close_settings() }
        }
    }

    fn on_key_char(&mut self, key: &str, modifiers: ModifiersState) {
        if key == "w" && (modifiers.super_key() || modifiers.control_key()) {
            self.close_settings();
        }
    }

    fn on_drag(&mut self, msg: Msg, ratio_x: f32, ratio_y: f32) {
        match msg {
            Msg::Music(MusicMsg::Scrub) => self.scrub(ratio_x),
            Msg::Music(MusicMsg::Turn) => self.turn_record(ratio_x),
            Msg::Timer(TimerMsg::Dial) => self.turn_dial(ratio_x, ratio_y),
            _ => {}
        }
    }

    fn on_drag_end(&mut self, msg: Msg) {
        self.dialing = false;
        if matches!(msg, Msg::Music(MusicMsg::Scrub | MusicMsg::Turn)) {
            self.end_scrub();
        }
    }

    fn on_file_drop_in(&mut self, zone: Option<u64>, file: DroppedFile, _pos: (f32, f32)) {
        if let Some(path) = file.path() {
            self.dropped(zone, path.to_path_buf());
        }
    }

    fn view(&self, arena: &mut UiArena, t: &EayTheme) -> NodeId {
        ui::root(self, arena, t)
    }

    fn view_for_window(&self, window: WindowKey, arena: &mut UiArena, t: &EayTheme) -> NodeId {
        if window.is_main() { self.view(arena, t) } else { ui::settings(self, arena, t) }
    }

    fn on_window_closed(&mut self, _window: WindowKey) {
        self.settings = None;
    }
}
