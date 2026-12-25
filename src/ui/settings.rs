//! The settings window: a page for each subject, one control per line. The whole
//! window is one sheet of the glass that the user chose for the notch.

use crate::app::{ActionsMsg, FIELD_REPOS, FIELD_TOKEN, GatewayMsg, Msg, MusicMsg, Notch, Page, PrefsMsg, ShelfMsg, UpdateMsg, VERSION};
use crate::core::music::{Backdrop, CoverStyle, RecordKind, WordMotion};
use crate::core::prefs::{AnimSpeed, AnimStyle};
use crate::core::look::{EdgeLight, GlassLayout, GlassTint, Look, LookPreset, Material};
use crate::core::theme::{AccentSwatch, ThemePreset};
use crate::platform::github::{Login, RECENT};
use crate::platform::{hotkey, window};
use crate::ui::UPDATE;
use crate::ui::controls::{dot, gateway_action, icon, note, over_glass, pill, quiet, segments};
use crate::ui::music::LYRICS_SOURCE;
use eayui_components::{ControlSize, IconKind, Switch, TextInput, ui};
use eayui_core::{AccessRole, Accessible, EayTheme, NodeId, Rgba, ScrollId, SystemGlass, UiArena, div, text_medium};

/// Scroll area of a page: this plus the number of the page.
const SCROLL_PAGE: ScrollId = 0x5E77;

const PAGES: [(Page, IconKind, &str); 5] = [
    (Page::General, IconKind::Settings, "General"),
    (Page::Appearance, IconKind::Sliders, "Appearance"),
    (Page::Music, IconKind::Music, "Music"),
    (Page::GitHub, IconKind::GitHub, "GitHub"),
    (Page::Updates, IconKind::Download, "Updates"),
];

pub fn view(app: &Notch, arena: &mut UiArena, t: &EayTheme) -> NodeId {
    let sidebar = sidebar(app, arena, t);
    let sections = match app.page {
        Page::General => general(app, arena, t),
        Page::Appearance => appearance(app, arena, t),
        Page::Music => music(app, arena, t),
        Page::GitHub => github(app, arena, t),
        Page::Updates => {
            let rows = updates(app, arena, t);
            vec![section(arena, t, "Installed versions", rows)]
        }
    };
    let title = PAGES.iter().find(|(p, ..)| *p == app.page).map_or("", |(.., label)| label);
    let content = ui!(arena, t =>
        Column(w_full, shrink_0, p: 24.0, pt: 24.0 - window::TITLE_BAR / 2.0, gap: 18.0, children: [
            Text(title, size: t.type_scale.heading, weight: SemiBold, color: t.colors.text),
            for s in sections { s }
        ])
    );
    let page = div().col().w_full().grow(1.0).min_h(0.0).clip().scroll_y(SCROLL_PAGE + app.page as ScrollId).child(content);
    let mut main = vec![page.build(arena)];
    let message = match (&app.error, &app.feedback) {
        (Some(error), _) => Some(note(arena, t, IconKind::CircleX, error, t.colors.danger)),
        (None, Some(text)) => Some(note(arena, t, IconKind::Check, text, t.colors.text_secondary)),
        _ => None,
    };
    if let Some(message) = message {
        main.push(div().w_full().shrink_0().px(24.0).py(12.0).child(message).build(arena));
    }
    let main = div().col().grow(1.0).min_w(0.0).h_full().pt(window::TITLE_BAR).children(main).build(arena);
    let sheet = sheet(app, arena);
    div().row().w_full().h_full().child(sheet).children([sidebar, main]).build(arena)
}

/// Background of the window: the same glass and colours as the notch, or solid.
fn sheet(app: &Notch, arena: &mut UiArena) -> NodeId {
    let palette = app.prefs.theme_preset.palette();
    let fill = || div().absolute().inset_all(0.0).rounded(window::CORNER);
    if !app.is_glass() {
        return fill().bg_linear(180.0, palette.top, palette.bottom).build(arena);
    }
    if window::EAYUI_GLASS {
        return over_glass(app, fill(), palette.bottom).build(arena);
    }
    let mut look = app.prefs.look;
    if app.prefs.theme_preset.is_light() {
        // Apple's light glass turns grey over a dark app, too dark for small dark text.
        look.darkness = look.darkness.max(60);
    }
    let paint = |color: Rgba| look.fill(color, app.prefs.accent.color());
    let color = fill().bg_linear(180.0, paint(palette.top), paint(palette.bottom)).build(arena);
    let glass = if look.material == Material::Clear { SystemGlass::CLEAR } else { SystemGlass::REGULAR };
    // `bg` is for people who turned transparency off in the system.
    fill().bg(palette.bottom).system_glass(glass).child(color).build(arena)
}

fn sidebar(app: &Notch, arena: &mut UiArena, t: &EayTheme) -> NodeId {
    let c = &t.colors;
    let news = app.notch_update().or(app.gateway_update()).is_some();
    let mut items: Vec<NodeId> = PAGES
        .iter()
        .map(|&(page, kind, label)| {
            let on = app.page == page;
            let color = if on { c.text } else { c.text_secondary };
            let glyph = icon(arena, t, kind, 16.0, color);
            let text = text_medium(arena, label, color, t.type_scale.small);
            let mut children = vec![glyph, text];
            if page == Page::Updates && news {
                children.push(dot(arena, UPDATE, 7.0));
            }
            let item = div().row().w_full().h(34.0).px(10.0).gap(10.0).items_center().rounded(9.0);
            let item = if on { item.bg(c.elevated) } else { item.hover_bg(c.surface) };
            item.on_click(Msg::Prefs(PrefsMsg::Page(page)))
                .accessible(Accessible::new(AccessRole::Tab, label).selected(on))
                .children(children)
                .build(arena)
        })
        .collect();
    items.push(div().grow(1.0).build(arena));
    items.push(quiet("Quit eay-notch", Msg::Quit).build(arena, t));
    div()
        .col()
        .w(176.0)
        .h_full()
        .shrink_0()
        .p(12.0)
        .pt(12.0 + window::TITLE_BAR)
        .gap(4.0)
        .bg(c.surface)
        .children(items)
        .build(arena)
}

fn general(app: &Notch, arena: &mut UiArena, t: &EayTheme) -> Vec<NodeId> {
    let p = &app.prefs;
    let mut behavior = vec![
        toggle(arena, t, "Open on hover", p.hover_to_expand, Msg::Prefs(PrefsMsg::HoverExpand)),
        toggle(arena, t, "Close when the pointer leaves", p.auto_collapse_on_leave, Msg::Prefs(PrefsMsg::AutoCollapse)),
    ];
    if p.auto_collapse_on_leave {
        let delays = [200_u64, 350, 700];
        let delay = segments(arena, t, 5, &delays, p.collapse_delay_ms, |ms| format!("{ms} ms"), |v| Msg::Prefs(PrefsMsg::CollapseDelay(v)));
        behavior.push(row(arena, t, "Close after", delay));
    }
    if !window::has_notch() {
        behavior.push(toggle(arena, t, "Tuck away when idle", p.tuck_away, Msg::Prefs(PrefsMsg::TuckAway)));
    }
    let shortcut = format!("Open with {}", hotkey::LABEL);
    behavior.push(toggle(arena, t, &shortcut, p.shortcut, Msg::Prefs(PrefsMsg::Shortcut)));
    let history = Msg::Shelf(ShelfMsg::ToggleHistory);
    behavior.push(toggle(arena, t, "Remember copied items", p.clipboard_history, history));
    let closed = vec![
        toggle(arena, t, "Face that blinks and sleeps", p.face, Msg::Prefs(PrefsMsg::Face)),
        toggle(arena, t, "Show clock", p.show_clock, Msg::Prefs(PrefsMsg::ShowClock)),
        toggle(arena, t, "Show tokens used today", p.show_tokens, Msg::Prefs(PrefsMsg::ShowTokens)),
        toggle(arena, t, "Show battery", p.show_battery, Msg::Prefs(PrefsMsg::ShowBattery)),
        toggle(arena, t, "Tell me when an agent is done", p.tell_done, Msg::Prefs(PrefsMsg::TellDone)),
    ];

    let s = &app.service;
    let startup = vec![
        toggle(arena, t, "Open at login", s.opens_at_login, Msg::Gateway(GatewayMsg::ToggleLogin)),
        toggle(arena, t, "Start eay-gateway automatically", p.start_gateway, Msg::Gateway(GatewayMsg::ToggleAutoStart)),
    ];
    let reset = quiet("Reset to defaults", Msg::Prefs(PrefsMsg::Reset)).build(arena, t);
    vec![section(arena, t, "Behavior", behavior), section(arena, t, "Closed notch", closed), section(arena, t, "Startup", startup), div().row().child(reset).build(arena)]
}

fn appearance(app: &Notch, arena: &mut UiArena, t: &EayTheme) -> Vec<NodeId> {
    let p = &app.prefs;
    let mut glass = Vec::new();
    if window::has_glass() {
        glass.push(toggle(arena, t, window::GLASS_NAME, p.liquid_glass, Msg::Prefs(PrefsMsg::LiquidGlass)));
    }
    if app.is_glass() {
        let l = p.look;
        let presets: Vec<NodeId> = LookPreset::ALL
            .iter()
            .map(|v| pill(v.label(), v.look() == l, Msg::Prefs(PrefsMsg::Look(v.look()))).build(arena, t))
            .collect();
        glass.push(ui!(arena, t => Row(w_full, wrap, gap: 6.0, py: 10.0, children: [for v in presets { v }])));
        let layout = segments(arena, t, 0, GlassLayout::ALL, l.layout, |v| v.label().into(), |v| Msg::Prefs(PrefsMsg::Look(Look { layout: v, ..l })));
        glass.push(row(arena, t, "Layout", layout));
        let material = segments(arena, t, 1, Material::ALL, l.material, |v| v.label().into(), |v| Msg::Prefs(PrefsMsg::Look(Look { material: v, ..l })));
        glass.push(row(arena, t, "Material", material));
        let darkness = segments(arena, t, 6, &Look::DARKNESS, l.darkness, |v| format!("{v}%"), |v| Msg::Prefs(PrefsMsg::Look(Look { darkness: v, ..l })));
        glass.push(row(arena, t, "Darkness", darkness));
        let tint = segments(arena, t, 7, GlassTint::ALL, l.tint, |v| v.label().into(), |v| Msg::Prefs(PrefsMsg::Look(Look { tint: v, ..l })));
        glass.push(row(arena, t, "Tint", tint));
        let edge = segments(arena, t, 8, EdgeLight::ALL, l.edge, |v| v.label().into(), |v| Msg::Prefs(PrefsMsg::Look(Look { edge: v, ..l })));
        glass.push(row(arena, t, "Edge light", edge));
    }

    let mut look = Vec::new();
    let themes = ThemePreset::ALL
        .map(|v| swatch(arena, t, v.label(), v.palette().tint, p.theme_preset == v, Msg::Prefs(PrefsMsg::Theme(v))));
    look.push(swatches(arena, t, "Theme", p.theme_preset.label(), &themes));
    let accents = AccentSwatch::ALL
        .map(|v| swatch(arena, t, v.label(), v.color(), p.accent == v, Msg::Prefs(PrefsMsg::Accent(v))));
    look.push(swatches(arena, t, "Accent", p.accent.label(), &accents));
    look.push(toggle(arena, t, "Accent outline", p.border_glow, Msg::Prefs(PrefsMsg::BorderGlow)));
    let corners = [14_u16, 22, 28];
    let corners = segments(arena, t, 2, &corners, p.corner_radius as u16, |r| r.to_string(), |v| Msg::Prefs(PrefsMsg::CornerRadius(v)));
    look.push(row(arena, t, "Corner radius", corners));

    let style = segments(arena, t, 3, &AnimStyle::ALL, p.anim_style, |s| s.label().into(), |v| Msg::Prefs(PrefsMsg::AnimStyle(v)));
    let speed = segments(arena, t, 4, &AnimSpeed::ALL, p.anim_speed, |s| s.label().into(), |v| Msg::Prefs(PrefsMsg::AnimSpeed(v)));
    let preview = pill("Preview animation", false, Msg::Prefs(PrefsMsg::Preview)).build(arena, t);
    let motion = vec![row(arena, t, "Animation", style), row(arena, t, "Speed", speed), row(arena, t, "Opens the notch for a moment", preview)];

    let mut sections = Vec::new();
    if !glass.is_empty() {
        sections.push(section(arena, t, "Glass", glass));
    }
    sections.push(section(arena, t, "Colours", look));
    sections.push(section(arena, t, "Motion", motion));
    sections
}

fn music(app: &Notch, arena: &mut UiArena, t: &EayTheme) -> Vec<NodeId> {
    let p = &app.prefs;
    let mut rows = vec![toggle(arena, t, "Show what is playing", p.music, Msg::Music(MusicMsg::Follow))];
    if p.music {
        rows.push(toggle(arena, t, "Show lyrics", p.lyrics, Msg::Music(MusicMsg::ShowLyrics)));
        if p.lyrics {
            let label = ui!(arena, t => Text("Words", size: t.type_scale.small, color: t.colors.text));
            let words = segments(arena, t, 11, WordMotion::ALL, p.words, |v| v.label().into(), |v| Msg::Prefs(PrefsMsg::Words(v)));
            rows.push(div().col().w_full().gap(8.0).children([label, words]).build(arena));
        }
        let cover = segments(arena, t, 9, CoverStyle::ALL, p.cover, |v| v.label().into(), |v| Msg::Prefs(PrefsMsg::Cover(v)));
        rows.push(row(arena, t, "Cover", cover));
        if matches!(p.cover, CoverStyle::Sleeve | CoverStyle::Record | CoverStyle::Turntable) {
            let record = segments(arena, t, 12, RecordKind::ALL, p.record, |v| v.label().into(), |v| Msg::Prefs(PrefsMsg::Record(v)));
            rows.push(row(arena, t, "Made of", record));
        }
        let backdrop = segments(arena, t, 10, Backdrop::ALL, p.backdrop, |v| v.label().into(), |v| Msg::Prefs(PrefsMsg::Backdrop(v)));
        rows.push(row(arena, t, "Background", backdrop));
    }
    let about = ui!(arena, t => Text(LYRICS_SOURCE, size: t.type_scale.caption, color: t.colors.text_muted));
    vec![section(arena, t, "Now playing", rows), about]
}

/// Where GitHub makes a token.
const NEW_TOKEN: &str = "https://github.com/settings/personal-access-tokens/new";

fn github(app: &Notch, arena: &mut UiArena, t: &EayTheme) -> Vec<NodeId> {
    let a = &app.actions;
    let send = |msg| Msg::Actions(msg);
    let mut account = Vec::new();
    let about = match a.login {
        None => "",
        Some(Login::Cli) => "Uses the login of the GitHub CLI on this computer.",
        Some(Login::Token) => "The token is in the keychain of this computer. Forgetting it here does not delete it on GitHub.",
        Some(Login::Out) => "Sign in to the GitHub CLI with gh auth login, or paste a token that may read Actions. The token goes to the keychain of this computer.",
    };
    match a.login {
        None => {}
        Some(Login::Cli) => {
            let cli = value(arena, t, "GitHub CLI");
            account.push(row(arena, t, "Signed in with", cli));
        }
        Some(Login::Token) => {
            let forget = pill("Forget token", false, send(ActionsMsg::ForgetToken)).build(arena, t);
            account.push(row(arena, t, "Signed in with a token", forget));
        }
        Some(Login::Out) => {
            let input = TextInput::new(a.token.as_str()).placeholder("github_pat_…").password(true).field_id(FIELD_TOKEN);
            let input = input.size(ControlSize::Sm).width(230.0).disabled(a.saving).build(arena, t);
            let save = pill(if a.saving { "Checking" } else { "Sign in" }, true, send(ActionsMsg::SaveToken));
            let save = save.disabled(a.saving || a.token.trim().is_empty()).build(arena, t);
            let token = pair(arena, input, save);
            account.push(row(arena, t, "Access token", token));
            let open = pill("Open GitHub", false, send(ActionsMsg::Open(NEW_TOKEN.into()))).build(arena, t);
            account.push(row(arena, t, "No token yet?", open));
        }
    }
    let input = TextInput::new(a.repos.as_str()).placeholder("owner/name, owner/name").field_id(FIELD_REPOS);
    let input = input.size(ControlSize::Sm).width(230.0).build(arena, t);
    let changed = a.repos != app.prefs.repos.join(", ");
    let save = pill("Save", changed, send(ActionsMsg::SaveRepos)).disabled(!changed).build(arena, t);
    let recent = value(arena, t, &format!("{RECENT} repositories"));
    let more = pair(arena, input, save);
    let repos = vec![row(arena, t, "Pushed to last", recent), row(arena, t, "And also", more)];
    let about = ui!(arena, t => Text(about, size: t.type_scale.caption, color: t.colors.text_muted));
    vec![section(arena, t, "Account", account), about, section(arena, t, "Repositories to look at", repos)]
}

fn value(arena: &mut UiArena, t: &EayTheme, text: &str) -> NodeId {
    ui!(arena, t => Text(text, size: t.type_scale.small, color: t.colors.text_secondary, no_wrap))
}

fn pair(arena: &mut UiArena, first: NodeId, second: NodeId) -> NodeId {
    div().row().shrink_0().items_center().gap(8.0).children([first, second]).build(arena)
}

/// Installed versions, and a button where there is a newer one.
fn updates(app: &Notch, arena: &mut UiArena, t: &EayTheme) -> Vec<NodeId> {
    let u = &app.updates;
    let current = |arena: &mut UiArena| {
        let text = if u.latest.is_some() { "Up to date" } else { "" };
        ui!(arena, t => Text(text, size: t.type_scale.caption, color: t.colors.text_muted, no_wrap))
    };
    let notch = match app.notch_update() {
        _ if u.installing => pill("Updating", true, Msg::Update(UpdateMsg::Install)).disabled(true).build(arena, t),
        // The notch restarts, which would cut off an answer.
        Some(v) => pill(&format!("Update to {v}"), true, Msg::Update(UpdateMsg::Install)).disabled(app.ask.running.is_some()).build(arena, t),
        None => current(arena),
    };

    let (version, running) = (app.service.version.as_deref(), app.runs.len());
    let newer = app.gateway_update();
    let label = newer.map_or("Update".into(), |v| format!("Update to {v}"));
    // Switching versions restarts the gateway, which would cut off a running agent.
    let update = pill(&label, newer.is_some(), Msg::Gateway(GatewayMsg::Update)).disabled(running > 0);
    let gateway = match (gateway_action(app, false), newer) {
        (Some(action), _) => action.build(arena, t),
        (None, None) if u.latest.is_some() && version.is_some() => current(arena),
        (None, _) => update.build(arena, t),
    };
    let mut name = format!("eay-gateway {}", version.unwrap_or("(not connected)"));
    if newer.is_some() && running > 0 {
        name += if running == 1 { ", can update once the agent is done" } else { ", can update once the agents are done" };
    }

    let check = if u.checking { "Checking" } else { "Check now" };
    let check = pill(check, false, Msg::Update(UpdateMsg::Check)).disabled(u.checking).build(arena, t);
    vec![
        row(arena, t, &format!("eay-notch {VERSION}"), notch),
        row(arena, t, &name, gateway),
        row(arena, t, "Looks for new versions every six hours", check),
    ]
}

fn section(arena: &mut UiArena, t: &EayTheme, title: &str, rows: Vec<NodeId>) -> NodeId {
    let mut lines = Vec::with_capacity(rows.len() * 2);
    for (i, row) in rows.into_iter().enumerate() {
        if i > 0 {
            lines.push(div().w_full().h(1.0).shrink_0().bg(t.colors.border).build(arena));
        }
        lines.push(row);
    }
    let rows = div().col().w_full().px(14.0).rounded(12.0).bg(t.colors.surface).children(lines).build(arena);
    ui!(arena, t =>
        Column(w_full, shrink_0, gap: 8.0, children: [
            Text(title, size: t.type_scale.caption, color: t.colors.text_muted),
            rows,
        ])
    )
}

fn row(arena: &mut UiArena, t: &EayTheme, label: &str, control: NodeId) -> NodeId {
    ui!(arena, t =>
        Row(w_full, min_h: 42.0, items_center, justify_between, gap: 12.0, children: [
            Text(label, size: t.type_scale.small, color: t.colors.text),
            control,
        ])
    )
}

fn toggle(arena: &mut UiArena, t: &EayTheme, label: &str, on: bool, msg: Msg) -> NodeId {
    // `Switch` puts its own label on the right, so it gets the name for screen readers only.
    let switch = Switch::new("", on).size(ControlSize::Sm).on_click(msg).build(arena, t);
    arena.set_accessible(switch, Accessible::new(AccessRole::Switch, label).checked(on));
    row(arena, t, label, switch)
}

fn swatches(arena: &mut UiArena, t: &EayTheme, label: &str, current: &str, all: &[NodeId]) -> NodeId {
    let control = ui!(arena, t =>
        Row(gap: 4.0, items_center, children: [
            Text(current, size: t.type_scale.caption, color: t.colors.text_muted),
            for s in all { *s }
        ])
    );
    row(arena, t, label, control)
}

fn swatch(arena: &mut UiArena, t: &EayTheme, label: &str, color: Rgba, on: bool, msg: Msg) -> NodeId {
    let fill = div()
        .w(16.0)
        .h(16.0)
        .rounded(8.0)
        .bg(color)
        .border(1.0, t.colors.border_strong)
        .build(arena);
    let ring = if on { t.colors.text } else { t.colors.text.with_alpha(0.0) };
    div()
        .row()
        .items_center()
        .justify_center()
        .w(26.0)
        .h(26.0)
        .rounded(13.0)
        .border(2.0, ring)
        .press_scale(0.88)
        .on_click(msg)
        .accessible(Accessible::new(AccessRole::RadioButton, label).checked(on))
        .child(fill)
        .build(arena)
}

/// The settings window on its own: the test harness only looks into the main window.
#[cfg(test)]
pub struct Alone(pub Notch);

#[cfg(test)]
impl eayui_core::EayApp for Alone {
    type Msg = Msg;

    fn title(&self) -> &str {
        crate::platform::SETTINGS_TITLE
    }

    fn theme(&self) -> &EayTheme {
        eayui_core::EayApp::theme(&self.0)
    }

    fn view(&self, arena: &mut UiArena, t: &EayTheme) -> NodeId {
        view(&self.0, arena, t)
    }
}

#[cfg(test)]
pub fn alone(app: Notch) -> eayui_core::TestHarness<Alone> {
    let (w, h) = crate::platform::SETTINGS_SIZE;
    eayui_core::TestHarness::with_size(Alone(app), w, h)
}
