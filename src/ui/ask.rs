//! Ask tab: suggestions, answers, and the task composer pinned below them.

use crate::app::{AskMsg, FIELD_TASK, Msg, Notch, Picker, QUICK_PROMPTS, ToolMsg};
use crate::core::gateway::Gateway;
use crate::ui::controls::{card, field, group, icon, icon_button, pill, quiet};
use eayui_components::{IconKind, LoadingDots, Typeset, ui};
use eayui_core::{AccessRole, Accessible, DivBuilder, EayTheme, NodeId, Rgba, UiArena, div};

pub fn view(app: &Notch, arena: &mut UiArena, t: &EayTheme) -> NodeId {
    let c = &t.colors;
    if let Some(picker) = app.ask.picker {
        let choices = choices(app, arena, t, picker);
        return card(app, arena, t, choices);
    }
    let mut feed: Vec<NodeId> = Vec::new();

    if let Some(running) = &app.ask.running {
        let mut parts = vec![ui!(arena, t => Text(running.entry.prompt.as_str(), size: t.type_scale.small, weight: SemiBold, color: c.text))];
        if !running.entry.answer.is_empty() {
            let answer = Typeset::markdown(running.entry.answer.as_str()).build(arena, t);
            parts.push(group(app, arena, t, 14.0, vec![answer]));
        }
        let dots = LoadingDots::new().build(arena, t);
        // What the agent does right now, for the long stretches without any text.
        let doing = match app.runs.as_slice() {
            [only] if !only.message.is_empty() => only.message.as_str(),
            _ => "Working on it",
        };
        parts.push(ui!(arena, t =>
            Row(w_full, gap: 10.0, items_center, children: [
                dots,
                Container(grow: 1.0, min_w: 0.0, child: Text(doing, size: t.type_scale.caption, color: c.text_secondary, max_lines: 1)),
            ])
        ));
        feed.push(ui!(arena, t => Column(w_full, shrink_0, gap: 8.0, children: [for p in parts { p }])));
    }

    for entry in &app.ask.history {
        let copy = Msg::Tool(ToolMsg::Copy(entry.answer.clone(), "Answer copied".into()));
        let copy = icon_button(arena, t, IconKind::Clipboard, "Copy answer", c.text_muted, copy);
        let answer = Typeset::markdown(entry.answer.as_str()).build(arena, t);
        let answer = group(app, arena, t, 14.0, vec![answer]);
        feed.push(ui!(arena, t =>
            Column(w_full, shrink_0, gap: 6.0, children: [
                Row(w_full, items_center, justify_between, gap: 12.0, children: [
                    Container(grow: 1.0, min_w: 0.0, child: Text(entry.prompt.as_str(), size: t.type_scale.small, weight: SemiBold, color: c.text)),
                    copy,
                ]),
                answer,
            ])
        ));
    }
    if !app.ask.history.is_empty() && app.ask.running.is_none() {
        let clear = quiet("New conversation", Msg::Ask(AskMsg::Clear)).build(arena, t);
        feed.push(div().row().child(clear).build(arena));
    }

    if feed.is_empty() {
        let suggestions: Vec<NodeId> = QUICK_PROMPTS
            .iter()
            .map(|(label, prompt)| {
                pill(label, false, Msg::Ask(AskMsg::Preset((*prompt).to_string())))
                    .disabled(!app.connected)
                    .build(arena, t)
            })
            .collect();
        let hint = if app.connected {
            "Tools that write wait for your approval."
        } else {
            "Start eay-gateway to send tasks."
        };
        feed.push(ui!(arena, t =>
            Column(w_full, gap: 12.0, children: [
                Column(gap: 3.0, children: [
                    Text("What should the agent do?", size: t.type_scale.body, weight: SemiBold, color: c.text),
                    Text(hint, size: t.type_scale.caption, color: c.text_muted),
                ]),
                Row(w_full, wrap, gap: 8.0, children: [for s in suggestions { s }]),
            ])
        ));
    }

    let feed = ui!(arena, t => Column(w_full, gap: 14.0, children: [for item in feed { item }]));
    card(app, arena, t, feed)
}

/// Everyone who can do the task, or every project it can be about.
fn choices(app: &Notch, arena: &mut UiArena, t: &EayTheme, picker: Picker) -> NodeId {
    let c = &t.colors;
    let targets = &app.ask.targets;
    let mut all: Vec<(String, bool, AskMsg)> = Vec::new();
    let title = match picker {
        Picker::Agent => {
            let current = &app.prefs.agent;
            all.push((Gateway::model_name(), current.is_none(), AskMsg::Agent(None)));
            all.extend(targets.agents.iter().map(|a| (a.clone(), current.as_ref() == Some(a), AskMsg::Agent(Some(a.clone())))));
            "Who should do it?"
        }
        Picker::Project => {
            let current = &app.prefs.project;
            all.push(("None".into(), current.is_none(), AskMsg::Project(None)));
            all.extend(targets.projects.iter().map(|(id, name)| (name.clone(), current.as_ref() == Some(id), AskMsg::Project(Some(id.clone())))));
            "Whose files may the agent work on?"
        }
    };
    let all: Vec<NodeId> = all.into_iter().map(|(label, on, msg)| pill(&label, on, Msg::Ask(msg)).build(arena, t)).collect();
    ui!(arena, t =>
        Column(w_full, gap: 10.0, children: [
            Text(title, size: t.type_scale.body, weight: SemiBold, color: c.text),
            Row(w_full, wrap, gap: 6.0, children: [for choice in all { choice }]),
        ])
    )
}

/// Shows a choice and opens the list to change it.
fn choice(arena: &mut UiArena, t: &EayTheme, label: &str, open: bool, picker: Picker) -> NodeId {
    let c = &t.colors;
    let arrow = icon(arena, t, if open { IconKind::ChevronDown } else { IconKind::ChevronUp }, 12.0, c.text_muted);
    let text = ui!(arena, t => Text(label, size: t.type_scale.caption, color: c.text_secondary, max_lines: 1));
    let text = div().min_w(0.0).max_w(220.0).child(text).build(arena);
    div()
        .row()
        .items_center()
        .gap(4.0)
        .h(26.0)
        .px(10.0)
        .rounded(13.0)
        .bg(c.surface)
        .hover_bg(c.hover)
        .press_scale(0.96)
        .on_click(Msg::Ask(AskMsg::Pick(picker)))
        .accessible(Accessible::new(AccessRole::Button, label))
        .children([text, arrow])
        .build(arena)
}

/// Capsule field with its send button inside, and above it who gets the task.
pub fn composer(app: &Notch, arena: &mut UiArena, t: &EayTheme) -> NodeId {
    let targets = &app.ask.targets;
    let open = |picker| app.ask.picker == Some(picker);
    let mut row = Vec::new();
    if !targets.agents.is_empty() {
        let label = format!("Agent: {}", app.prefs.agent.clone().unwrap_or_else(Gateway::model_name));
        row.push(choice(arena, t, &label, open(Picker::Agent), Picker::Agent));
    }
    if !targets.projects.is_empty() {
        let id = app.prefs.project.as_ref();
        let name = targets.projects.iter().find(|(p, _)| Some(p) == id).map_or("none", |(_, name)| name);
        row.push(choice(arena, t, &format!("Project: {name}"), open(Picker::Project), Picker::Project));
    }
    let input = input(app, arena, t);
    if row.is_empty() {
        return input;
    }
    let row = div().row().gap(6.0).children(row).build(arena);
    let row = card(app, arena, t, row);
    ui!(arena, t => Column(w_full, gap: 8.0, children: [row, input]))
}

/// Button at the end of the field. Without a message it is disabled.
fn round_button(fill: Rgba, glyph: NodeId, label: &str, msg: Option<AskMsg>) -> DivBuilder {
    let button = div()
        .row()
        .items_center()
        .justify_center()
        .w(30.0)
        .h(30.0)
        .shrink_0()
        .rounded(15.0)
        .bg(fill)
        .accessible(Accessible::new(AccessRole::Button, label).disabled(msg.is_none()))
        .child(glyph);
    match msg {
        Some(msg) => button.press_scale(0.9).on_click(Msg::Ask(msg)),
        None => button,
    }
}

fn input(app: &Notch, arena: &mut UiArena, t: &EayTheme) -> NodeId {
    let c = &t.colors;
    if app.ask.running.is_some() {
        let square = div().w(10.0).h(10.0).rounded(2.5).bg(c.on_accent).build(arena);
        let stop = round_button(c.accent, square, "Stop", Some(AskMsg::Stop)).build(arena);
        return field(app, arena, t, FIELD_TASK, &app.ask.draft, "Type the next task while you wait", vec![stop]);
    }
    let ready = app.connected && !app.ask.draft.trim().is_empty();
    let (fill, glyph) = if ready { (c.accent, c.on_accent) } else { (c.elevated, c.text_muted) };
    let arrow = icon(arena, t, IconKind::ArrowUp, 16.0, glyph);
    let send = round_button(fill, arrow, "Run task", ready.then_some(AskMsg::Send)).build(arena);
    let hint = if app.ask.history.is_empty() { "Describe a task" } else { "Ask a follow-up" };

    field(app, arena, t, FIELD_TASK, &app.ask.draft, hint, vec![send])
}
