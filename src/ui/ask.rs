//! Ask tab: suggestions, answers, and the task composer pinned below them.

use crate::app::{FIELD_TASK, Msg, Notch, QUICK_PROMPTS};
use crate::core::gateway::Gateway;
use crate::ui::controls::{card, field, group, icon, icon_button, pill, quiet};
use eayui_components::{IconKind, LoadingDots, Typeset, ui};
use eayui_core::{AccessRole, Accessible, EayTheme, NodeId, UiArena, div};

pub fn view(app: &Notch, arena: &mut UiArena, t: &EayTheme) -> NodeId {
    let c = &t.colors;
    let mut feed: Vec<NodeId> = Vec::new();

    if app.asking {
        let dots = LoadingDots::new().build(arena, t);
        feed.push(ui!(arena, t =>
            Row(gap: 10.0, items_center, children: [
                dots,
                Text("Working on it", size: t.type_scale.small, color: c.text_secondary),
            ])
        ));
    }

    for entry in &app.ask_history {
        let copy = Msg::CopyText(entry.answer.clone(), "Answer copied".into());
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
    if !app.ask_history.is_empty() {
        let clear = quiet("Clear answers", Msg::ClearAskHistory).build(arena, t);
        feed.push(div().row().child(clear).build(arena));
    }

    if feed.is_empty() {
        let ready = !app.asking && app.connected;
        let suggestions: Vec<NodeId> = QUICK_PROMPTS
            .iter()
            .map(|(label, prompt)| {
                pill(label, false, Msg::AskPreset((*prompt).to_string()))
                    .disabled(!ready)
                    .build(arena, t)
            })
            .collect();
        let hint = if app.connected {
            format!("Sent to {}. Tools that write wait for your approval.", Gateway::model_name())
        } else {
            "Start eay-gateway to send tasks.".into()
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

/// Capsule field with its send button inside.
pub fn composer(app: &Notch, arena: &mut UiArena, t: &EayTheme) -> NodeId {
    let c = &t.colors;
    let ready = app.connected && !app.asking && !app.draft.trim().is_empty();
    let (fill, glyph) = if ready { (c.accent, c.on_accent) } else { (c.elevated, c.text_muted) };
    let arrow = icon(arena, t, IconKind::ArrowUp, 16.0, glyph);
    let mut send = div()
        .row()
        .items_center()
        .justify_center()
        .w(30.0)
        .h(30.0)
        .shrink_0()
        .rounded(15.0)
        .bg(fill)
        .accessible(Accessible::new(AccessRole::Button, "Run task").disabled(!ready))
        .child(arrow);
    if ready {
        send = send.press_scale(0.9).on_click(Msg::Ask);
    }
    let send = send.build(arena);

    field(app, arena, t, FIELD_TASK, &app.draft, "Describe a task", vec![send])
}
