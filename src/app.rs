//! Application state, messages, island motion, hover handling, and `EayApp` impl.

mod gateway;
mod island;
mod shelf;

pub use gateway::GatewayMsg;
pub use shelf::ShelfMsg;

use crate::core::gateway::{Approval, Event, Gateway};
use crate::core::prefs::{AnimSpeed, AnimStyle, Prefs};
use crate::core::shelf::Shelf;
use crate::core::look::Look;
use crate::core::theme::{self, AccentSwatch, ThemePreset};
use crate::platform::gateway::find as find_gateway;
use crate::platform::pasteboard;
use crate::platform::system::{self, BatteryInfo, QuickAction};
use crate::platform::tiles::Tile;
use crate::platform::window::{self, Shape};
use crate::ui;
use eayui_core::{AppHandle, DroppedFile, EayApp, EayTheme, Message, NodeId, Rgba, ScrollId, UiArena, WindowConfig, spawn};
use std::time::{Duration, Instant};

pub const FIELD_TASK: u64 = 1;
pub const FIELD_NOTE: u64 = 2;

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
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AskEntry {
    pub prompt: String,
    pub answer: String,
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
    SetAnimStyle(AnimStyle),
    SetAnimSpeed(AnimSpeed),
    SetCornerRadius(u16),
    ToggleHoverExpand,
    ToggleAutoCollapse,
    SetCollapseDelay(u64),
    ToggleShowClock,
    ToggleShowBattery,
    SetThemePreset(ThemePreset),
    SetAccent(AccentSwatch),
    ToggleLiquidGlass,
    SetLook(Look),
    ToggleBorderGlow,
    ResetPrefs,
    Quit,
    /// The gateway's version, and the calls that wait for approval.
    Connected(String, Vec<Approval>),
    /// Why, and whether `eay-gateway` is installed on this Mac.
    Disconnected(String, bool),
    Gateway(GatewayMsg),
    Event(Event),
    Approvals(Vec<Approval>),
    Decide(String, bool),
    ApproveAll,
    Failed(String),
    Ask,
    AskPreset(String),
    Answered(String, Result<String, String>),
    ClearAskHistory,
    CopyText(String, String),
    PasteToNote,
    Pasted(Result<String, String>),
    ClearNote,
    TimerPreset(u32),
    TimerAddMinutes(u32),
    TimerToggle,
    TimerReset,
    TimerTick,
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
    pub draft: String,
    pub asking: bool,
    pub ask_history: Vec<AskEntry>,
    pub error: Option<String>,
    pub feedback: Option<String>,
    pub timer_total: u32,
    pub timer_left: u32,
    pub timer_running: bool,
    pub note: String,
    pub battery: Option<BatteryInfo>,
    pub clock: String,
    pub shelf: Shelf,
    files_over: bool,
    /// Glass tiles as last placed, to notice when they still move.
    tiles: Vec<Tile>,
    /// Keeping the Mac from sleeping.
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
            draft: String::new(),
            asking: false,
            ask_history: Vec::new(),
            error: None,
            feedback: None,
            timer_total: 25 * 60,
            timer_left: 25 * 60,
            timer_running: false,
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
        } else if !self.runs.is_empty() {
            (format!("{} running", self.runs.len()), Rgba::rgba8(10, 132, 255, 255))
        } else if self.timer_running {
            (system::format_timer(self.timer_left), GREEN)
        } else if !self.connected {
            ("Offline".into(), Rgba::rgba8(142, 142, 147, 255))
        } else {
            (if self.prefs.show_clock { self.clock.clone() } else { String::new() }, GREEN)
        }
    }

    fn rebuild_theme(&mut self) {
        self.theme = theme::build_theme(
            self.prefs.theme_preset,
            self.prefs.accent,
        );
        self.sync_glass();
    }

    fn save_prefs(&self) {
        let p = self.prefs.clone();
        spawn(move || p.save());
    }

    fn refresh_system(&self) {
        if let Some(handle) = self.handle.clone() {
            spawn(move || {
                handle.dispatch(Msg::SystemSnapshot(system::read_battery(), system::clock_hhmm()));
            });
        }
    }

    fn set_approvals(&mut self, approvals: Vec<Approval>) {
        let has_new = approvals.iter().any(|a| !self.approvals.contains(a));
        self.approvals = approvals;
        if has_new {
            self.tab = Tab::Agents;
            self.set_expanded(true);
        }
    }

    pub fn track(&mut self, event: Event) {
        let known = self.runs.iter().position(|r| r.id == event.id);
        match (known, event.is_finished()) {
            (Some(i), true) => {
                self.runs.remove(i);
                self.recent_runs.insert(0, event);
                self.recent_runs.truncate(5);
            }
            (Some(i), false) => self.runs[i] = event,
            (None, false) => self.runs.push(event),
            (None, true) => {
                if !self.recent_runs.iter().any(|r| r.id == event.id) {
                    self.recent_runs.insert(0, event);
                    self.recent_runs.truncate(5);
                }
            }
        }
    }

    fn run(&self, work: impl FnOnce(&Gateway) -> Msg + Send + 'static) {
        if let Some(handle) = self.handle.clone() {
            let gateway = self.gateway.clone();
            spawn(move || handle.dispatch(work(&gateway)));
        }
    }

    fn ask_prompt(&mut self, prompt: String) {
        let prompt = prompt.trim().to_string();
        if prompt.is_empty() || self.asking {
            return;
        }
        self.draft.clear();
        self.asking = true;
        self.error = None;
        self.feedback = None;
        self.tab = Tab::Ask;
        let sent = prompt.clone();
        self.run(move |g| Msg::Answered(sent, g.ask(&prompt)));
    }

    fn spawn_timer_loop(&self) {
        if let Some(handle) = self.handle.clone() {
            spawn(move || {
                std::thread::sleep(Duration::from_secs(1));
                handle.dispatch(Msg::TimerTick);
            });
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
        let (w, h) = window::canvas();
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

        let hover_handle = handle.clone();
        spawn(move || {
            let mut inside = false;
            loop {
                std::thread::sleep(Duration::from_millis(30));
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
            sys_handle.dispatch(Msg::SystemSnapshot(system::read_battery(), system::clock_hhmm()));
        });

        let gateway = self.gateway.clone();
        spawn(move || loop {
            let result = gateway.follow(
                |version, approvals| handle.dispatch(Msg::Connected(version, approvals)),
                |event, approvals| {
                    handle.dispatch(Msg::Event(event));
                    if let Some(approvals) = approvals {
                        handle.dispatch(Msg::Approvals(approvals));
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
        if std::mem::take(&mut self.remeasure)
            && let Some(handle) = &self.handle
        {
            handle.request_redraw();
        }
    }

    fn update(&mut self, msg: Msg) {
        self.remeasure = true;
        match msg {
            Msg::Attach => { window::attach(); self.sync_glass(); }
            // Hovering already opened it, so the click that follows must not close it again.
            Msg::Toggle => if !self.expanded || self.opened_at.elapsed() > Duration::from_millis(600) {
                self.set_expanded(!self.expanded);
            },
            Msg::TogglePin => self.pinned = !self.pinned,
            Msg::SelectTab(tab) => { self.tab = tab; self.feedback = None; if tab == Tab::Prefs { self.check_service(); } }
            Msg::Hover(inside) => self.set_hovering(inside),
            Msg::HoverSettled(id) => if id == self.hover_gen { self.hover_settled(); },
            Msg::PreviewAnim => {
                self.set_expanded(false);
                if let Some(handle) = self.handle.clone() {
                    spawn(move || { std::thread::sleep(Duration::from_millis(700)); handle.dispatch(Msg::PreviewReopen); });
                }
            }
            Msg::PreviewReopen => { self.tab = Tab::Prefs; self.set_expanded(true); }
            Msg::SetAnimStyle(s) => { self.prefs.anim_style = s; self.save_prefs(); }
            Msg::SetAnimSpeed(s) => { self.prefs.anim_speed = s; self.save_prefs(); }
            Msg::SetCornerRadius(r) => {
                self.prefs.corner_radius = r as f64;
                self.save_prefs();
            }
            Msg::ToggleHoverExpand => { self.prefs.hover_to_expand = !self.prefs.hover_to_expand; self.save_prefs(); }
            Msg::ToggleAutoCollapse => { self.prefs.auto_collapse_on_leave = !self.prefs.auto_collapse_on_leave; self.save_prefs(); }
            Msg::SetCollapseDelay(ms) => { self.prefs.collapse_delay_ms = ms; self.save_prefs(); }
            Msg::ToggleShowClock => { self.prefs.show_clock = !self.prefs.show_clock; self.save_prefs(); }
            Msg::ToggleShowBattery => { self.prefs.show_battery = !self.prefs.show_battery; self.save_prefs(); }
            Msg::SetThemePreset(preset) => { self.prefs.theme_preset = preset; self.rebuild_theme(); self.save_prefs(); }
            Msg::SetAccent(accent) => { self.prefs.accent = accent; self.rebuild_theme(); self.save_prefs(); }
            Msg::ToggleLiquidGlass => { self.prefs.liquid_glass = !self.prefs.liquid_glass; self.sync_glass(); self.save_prefs(); }
            Msg::SetLook(look) => { self.prefs.look = look; self.sync_glass(); self.save_prefs(); }
            Msg::ToggleBorderGlow => {
                self.prefs.border_glow = !self.prefs.border_glow;
                self.save_prefs();
            }
            // Without a Dock icon or a menu this is the only way out.
            Msg::Quit => std::process::exit(0),
            Msg::ResetPrefs => {
                self.prefs = Prefs::default();
                pasteboard::set_watching(self.prefs.clipboard_history);
                self.rebuild_theme();
                self.save_prefs();
                self.feedback = Some("Preferences reset".into());
            }
            Msg::Connected(version, approvals) => { self.gateway_connected(version); self.runs.clear(); self.set_approvals(approvals); }
            Msg::Disconnected(reason, installed) => { self.gateway_lost(reason, installed); self.runs.clear(); self.approvals.clear(); }
            Msg::Gateway(msg) => self.update_gateway(msg),
            Msg::Event(event) => self.track(event),
            Msg::Approvals(approvals) => self.set_approvals(approvals),
            Msg::Decide(id, approve) => {
                self.error = None;
                self.run(move |g| match g.decide(&id, approve).and_then(|()| g.approvals()) {
                    Ok(left) => Msg::Approvals(left),
                    Err(e) => Msg::Failed(e),
                });
            }
            Msg::ApproveAll => {
                let ids: Vec<String> = self.approvals.iter().map(|a| a.id.clone()).collect();
                if ids.is_empty() { return; }
                self.error = None;
                self.run(move |g| {
                    for id in ids { if let Err(e) = g.decide(&id, true) { return Msg::Failed(e); } }
                    match g.approvals() { Ok(left) => Msg::Approvals(left), Err(e) => Msg::Failed(e) }
                });
            }
            Msg::Failed(e) => self.error = Some(e),
            Msg::Ask => self.ask_prompt(self.draft.clone()),
            Msg::AskPreset(prompt) => self.ask_prompt(prompt),
            Msg::Answered(prompt, result) => {
                self.asking = false;
                match result {
                    Ok(answer) => { self.ask_history.insert(0, AskEntry { prompt, answer }); self.ask_history.truncate(8); }
                    Err(e) => self.error = Some(e),
                }
                self.tab = Tab::Ask;
                self.set_expanded(true);
            }
            Msg::ClearAskHistory => self.ask_history.clear(),
            Msg::CopyText(text, label) => {
                if let Some(handle) = self.handle.clone() {
                    spawn(move || match system::pbcopy(&text) {
                        Ok(()) => handle.dispatch(Msg::Feedback(label)),
                        Err(e) => handle.dispatch(Msg::Failed(e)),
                    });
                }
            }
            Msg::PasteToNote => {
                if let Some(handle) = self.handle.clone() {
                    spawn(move || handle.dispatch(Msg::Pasted(system::pbpaste())));
                }
            }
            Msg::Pasted(result) => match result {
                Ok(content) => { let len = content.len(); self.note = content; self.error = None; self.feedback = Some(format!("Pasted {len} chars")); }
                Err(e) => self.error = Some(e),
            },
            Msg::ClearNote => self.note.clear(),
            Msg::TimerPreset(m) => { self.timer_running = false; self.timer_total = m * 60; self.timer_left = m * 60; }
            Msg::TimerAddMinutes(m) => { self.timer_total = self.timer_total.saturating_add(m * 60); self.timer_left = self.timer_left.saturating_add(m * 60); }
            Msg::TimerToggle => {
                if self.timer_running { self.timer_running = false; }
                else { if self.timer_left == 0 { self.timer_left = self.timer_total; } self.timer_running = true; self.spawn_timer_loop(); }
            }
            Msg::TimerReset => { self.timer_running = false; self.timer_left = self.timer_total; }
            Msg::TimerTick => {
                if !self.timer_running { return; }
                if self.timer_left > 1 { self.timer_left -= 1; self.spawn_timer_loop(); }
                else {
                    self.timer_left = 0; self.timer_running = false;
                    self.feedback = Some("Focus timer finished!".into());
                    self.tab = Tab::Timer; self.set_expanded(true);
                    system::notify("eay-notch", "Focus timer completed!");
                }
            }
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
                self.feedback = Some(if on { "Your Mac stays awake" } else { "Your Mac can sleep again" }.into());
            }
            Msg::Awake(Err(e)) => self.error = Some(e),
            Msg::Feedback(text) => { self.error = None; self.feedback = Some(text); }
        }
    }

    fn on_field_change(&mut self, field: u64, text: &str) {
        self.remeasure = true;
        match field { FIELD_TASK => self.draft = text.to_string(), FIELD_NOTE => self.note = text.to_string(), _ => {} }
    }

    fn on_field_submit(&mut self, field: u64) {
        if field == FIELD_TASK { self.ask_prompt(self.draft.clone()); }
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
