//! Actions tab: workflow runs on GitHub that are not finished. It opens from the Tools tab.

use crate::app::{ActionsMsg, Msg, Notch, Tab};
use crate::core::actions::{Run, State, duration};
use crate::platform::github::{Login, RECENT};
use crate::ui::controls::{card, icon, icon_button, note, pill, tile};
use eayui_components::{IconKind, LoadingDots, ui};
use eayui_core::{AccessRole, Accessible, EayTheme, NodeId, Rgba, UiArena, div};

const BLUE: Rgba = Rgba::rgba8(10, 132, 255, 255);

/// The way in from the Tools tab.
pub fn entry(app: &Notch, arena: &mut UiArena, t: &EayTheme) -> NodeId {
    let c = &t.colors;
    let github = icon(arena, t, IconKind::GitHub, 16.0, c.text);
    let more = icon(arena, t, IconKind::ChevronRight, 14.0, c.text_secondary);
    let body = ui!(arena, t =>
        Row(w_full, items_center, gap: 10.0, children: [
            github,
            Container(grow: 1.0, child: Text("GitHub Actions", size: t.type_scale.small, color: c.text)),
            more,
        ])
    );
    let node = div().row().w_full().shrink_0().h(44.0).px(16.0).items_center().hover_bg(c.hover).press_scale(0.98);
    tile(app, arena, t, 20.0, node)
        .on_click(Msg::SelectTab(Tab::Actions))
        .accessible(Accessible::new(AccessRole::Button, "GitHub Actions"))
        .child(body)
        .build(arena)
}

pub fn view(app: &Notch, arena: &mut UiArena, t: &EayTheme) -> NodeId {
    let c = &t.colors;
    let back = icon_button(arena, t, IconKind::ChevronLeft, "Back to Tools", c.text_secondary, Msg::SelectTab(Tab::Tools));
    let settings = icon_button(arena, t, IconKind::Settings, "GitHub settings", c.text_secondary, Msg::Actions(ActionsMsg::Settings));
    let head = ui!(arena, t =>
        Row(w_full, items_center, gap: 6.0, children: [
            back,
            Container(grow: 1.0, child: Text("GitHub Actions", size: t.type_scale.body, weight: SemiBold, color: c.text)),
            settings,
        ])
    );
    let mut parts = vec![head];
    if let Some(error) = &app.actions.error {
        parts.push(note(arena, t, IconKind::CircleX, error, c.danger));
    }
    match &app.actions.found {
        None if app.actions.error.is_some() => {}
        None => {
            let dots = LoadingDots::new().build(arena, t);
            parts.push(ui!(arena, t =>
                Row(w_full, h: 44.0, gap: 10.0, items_center, justify_center, children: [
                    dots,
                    Text("Asking GitHub", size: t.type_scale.small, color: c.text_secondary),
                ])
            ));
        }
        Some(found) if found.login == Login::Out => {
            let sign_in = pill("Sign in", true, Msg::Actions(ActionsMsg::Settings)).build(arena, t);
            parts.push(say(arena, t, "Not signed in to GitHub", "Sign in to see what runs in your repositories.", Some(sign_in)));
        }
        Some(found) => {
            if found.runs.is_empty() {
                let about = match app.prefs.repos.len() {
                    0 => format!("Looks at the {RECENT} repositories you pushed to last."),
                    more => format!("Looks at the {RECENT} repositories you pushed to last and at {more} from the settings."),
                };
                parts.push(say(arena, t, "Nothing is running", &about, None));
            }
            for run in &found.runs {
                parts.push(row(arena, t, run));
            }
            if !found.hidden.is_empty() {
                let text = format!("GitHub does not show the runs of {}", found.hidden.join(", "));
                parts.push(note(arena, t, IconKind::CircleHelp, &text, c.text_secondary));
            }
        }
    }
    let body = ui!(arena, t => Column(w_full, gap: 8.0, children: [for p in parts { p }]));
    card(app, arena, t, body)
}

fn say(arena: &mut UiArena, t: &EayTheme, title: &str, detail: &str, action: Option<NodeId>) -> NodeId {
    ui!(arena, t =>
        Row(w_full, items_center, justify_between, gap: 16.0, px: 6.0, py: 6.0, children: [
            Column(grow: 1.0, min_w: 0.0, gap: 3.0, children: [
                Text(title, size: t.type_scale.small, color: t.colors.text),
                Text(detail, size: t.type_scale.caption, color: t.colors.text_secondary),
            ]),
            for a in action.into_iter() { a }
        ])
    )
}

fn row(arena: &mut UiArena, t: &EayTheme, run: &Run) -> NodeId {
    let c = &t.colors;
    let (kind, color, state) = match run.state {
        State::Running => (IconKind::CirclePlay, BLUE, "Running"),
        State::Queued => (IconKind::Clock, c.text_secondary, "Queued"),
        State::Waiting => (IconKind::Hourglass, c.warning, "Needs approval"),
    };
    let mark = icon(arena, t, kind, 16.0, color);
    let place = format!("{} · {} · {}", run.repo, run.workflow, run.branch);
    let time = duration(run.seconds);
    let body = ui!(arena, t =>
        Row(w_full, items_center, gap: 10.0, children: [
            mark,
            Column(grow: 1.0, min_w: 0.0, gap: 1.0, children: [
                Text(run.title.as_str(), size: t.type_scale.small, color: c.text, max_lines: 1),
                Text(place, size: t.type_scale.caption, color: c.text_secondary, max_lines: 1),
            ]),
            Column(shrink_0, items_end, gap: 1.0, children: [
                Text(state, size: t.type_scale.small, color: c.text, no_wrap),
                Text(time.as_str(), size: t.type_scale.caption, color: c.text_secondary, no_wrap),
            ]),
        ])
    );
    let label = format!("{}, {}, {state}, {time}", run.title, run.repo);
    div()
        .row()
        .w_full()
        .shrink_0()
        .px(6.0)
        .py(6.0)
        .rounded(12.0)
        .items_center()
        .hover_bg(c.hover)
        .on_click(Msg::Actions(ActionsMsg::Open(run.url.clone())))
        .accessible(Accessible::new(AccessRole::Button, label))
        .child(body)
        .build(arena)
}
