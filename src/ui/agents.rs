//! Agents tab: tool calls and questions waiting for the user, live runs, and recent activity.

use crate::app::{AgentsMsg, FIELD_ANSWER, GatewayMsg, Msg, Notch, Tab};
use crate::core::gateway::{Approval, Event, Question};
use crate::ui::controls::{card, field, gateway_action, group, icon, pill, quiet};
use crate::core::work::{Work, span};
use crate::ui::closed::at_work;
use crate::ui::usage::logo;
use eayui_components::{IconKind, ui};
use eayui_core::{EayTheme, NodeId, UiArena, div};

pub fn view(app: &Notch, arena: &mut UiArena, t: &EayTheme) -> NodeId {
    let mut items: Vec<NodeId> = Vec::new();

    if !app.connected {
        let start = pill("Start eay-gateway", true, Msg::Gateway(GatewayMsg::Start));
        let action = gateway_action(app, true).unwrap_or(start).build(arena, t);
        let reason = format!("{} ({})", app.offline, app.gateway.base_url());
        let body = empty(arena, t, "eay-gateway is not connected", &reason, action);
        items.push(card(app, arena, t, body));
    } else if !app.is_waiting() && !app.is_working() {
        let action = pill("New task", app.recent_runs.is_empty(), Msg::SelectTab(Tab::Ask)).build(arena, t);
        let body = empty(arena, t, "No agents running", "Approvals and progress show up here.", action);
        items.push(card(app, arena, t, body));
    }

    if app.approvals.len() > 1 {
        let all = pill("Approve all", false, Msg::Agents(AgentsMsg::ApproveAll)).build(arena, t);
        let title = format!("{} calls need your approval", app.approvals.len());
        let body = ui!(arena, t =>
            Row(w_full, shrink_0, items_center, justify_between, children: [
                Text(title, size: t.type_scale.small, color: t.colors.text_secondary),
                all,
            ])
        );
        items.push(card(app, arena, t, body));
    }
    for a in &app.approvals {
        items.push(approval(app, arena, t, a));
    }
    // One at a time. The next one follows once this is answered.
    if let Some(q) = app.questions.first() {
        items.push(question(app, arena, t, q));
    }
    let mut activity: Vec<NodeId> = Vec::new();
    for w in &app.works.0 {
        activity.push(work_row(app, arena, t, w));
    }

    if !app.recent_runs.is_empty() {
        activity.push(ui!(arena, t =>
            Text("Recent", size: t.type_scale.caption, color: t.colors.text_muted)
        ));
        for r in &app.recent_runs {
            let (kind, color) = match r.phase.as_str() {
                "completed" => (IconKind::CircleCheck, t.colors.success),
                "cancelled" => (IconKind::CircleX, t.colors.text_muted),
                _ => (IconKind::CircleX, t.colors.danger),
            };
            let mark = icon(arena, t, kind, 15.0, color);
            activity.push(recent_row(arena, t, r, mark));
        }
    }

    if !activity.is_empty() {
        let body = ui!(arena, t => Column(w_full, gap: 12.0, children: [for a in activity { a }]));
        items.push(card(app, arena, t, body));
    }

    ui!(arena, t => Column(w_full, gap: 12.0, children: [for item in items { item }]))
}

/// What an agent wants to know, with its suggestions and room for own words.
fn question(app: &Notch, arena: &mut UiArena, t: &EayTheme, q: &Question) -> NodeId {
    let c = &t.colors;
    let agent = q.agent.as_deref().unwrap_or("An agent");
    let glyph = icon(arena, t, IconKind::CircleHelp, 16.0, c.warning);
    let skip = quiet("Skip", Msg::Agents(AgentsMsg::Skip)).build(arena, t);
    let send = pill("Send", true, Msg::Agents(AgentsMsg::Answer)).disabled(!app.is_answered()).build(arena, t);
    let mut lines = vec![ui!(arena, t =>
        Row(w_full, items_center, justify_between, gap: 12.0, children: [
            Row(grow: 1.0, min_w: 0.0, gap: 8.0, items_center, children: [
                glyph,
                Text(format!("{agent} has a question"), size: t.type_scale.body, weight: SemiBold, color: c.text),
            ]),
            Row(gap: 8.0, shrink_0, children: [skip, send]),
        ])
    )];
    for (i, (prompt, reply)) in q.questions.iter().zip(&app.replies).enumerate() {
        let options: Vec<NodeId> = prompt
            .options
            .iter()
            .enumerate()
            .map(|(o, label)| pill(label, reply.picked.contains(&o), Msg::Agents(AgentsMsg::Pick(i, o))).build(arena, t))
            .collect();
        let hint = match (prompt.options.is_empty(), prompt.multi_select) {
            (true, _) => "Your answer",
            (false, true) => "Pick any, or add your own",
            (false, false) => "Or type something else",
        };
        let own = field(app, arena, t, FIELD_ANSWER + i as u64, &reply.text, hint, Vec::new());
        let mut parts = vec![ui!(arena, t => Text(prompt.question.as_str(), size: t.type_scale.small, color: c.text))];
        if !options.is_empty() {
            parts.push(div().row().wrap().w_full().gap(6.0).children(options).build(arena));
        }
        parts.push(own);
        lines.push(ui!(arena, t => Column(w_full, shrink_0, gap: 8.0, children: [for p in parts { p }])));
    }
    let body = ui!(arena, t => Column(w_full, shrink_0, gap: 12.0, children: [for line in lines { line }]));
    card(app, arena, t, body)
}

/// Says what is going on and offers the one useful next step.
fn empty(arena: &mut UiArena, t: &EayTheme, title: &str, detail: &str, action: NodeId) -> NodeId {
    ui!(arena, t =>
        Row(w_full, items_center, justify_between, gap: 16.0, children: [
            Column(grow: 1.0, min_w: 0.0, gap: 3.0, children: [
                Text(title, size: t.type_scale.body, weight: SemiBold, color: t.colors.text),
                Text(detail, size: t.type_scale.caption, color: t.colors.text_muted),
            ]),
            action,
        ])
    )
}

fn approval(app: &Notch, arena: &mut UiArena, t: &EayTheme, a: &Approval) -> NodeId {
    let c = &t.colors;
    let agent = a.agent.as_deref().unwrap_or("An agent");
    let shield = icon(arena, t, IconKind::ShieldAlert, 16.0, c.warning);
    let deny = pill("Deny", false, Msg::Agents(AgentsMsg::Decide(a.id.clone(), false))).build(arena, t);
    let approve = pill("Approve", true, Msg::Agents(AgentsMsg::Decide(a.id.clone(), true))).build(arena, t);
    // In full: nobody should approve a call they cannot read.
    let call = ui!(arena, t =>
        Text(format!("{:#}", a.arguments), size: t.type_scale.caption, color: c.text_secondary, family: Mono)
    );
    let call = group(app, arena, t, 12.0, vec![call]);
    let body = ui!(arena, t =>
        Column(w_full, shrink_0, gap: 10.0, children: [
            Row(w_full, items_center, justify_between, gap: 12.0, children: [
                Row(grow: 1.0, min_w: 0.0, gap: 8.0, items_center, children: [
                    shield,
                    Text(format!("{agent} wants to use {}", a.tool), size: t.type_scale.body, weight: SemiBold, color: c.text),
                ]),
                Row(gap: 8.0, shrink_0, children: [deny, approve]),
            ]),
            call,
        ])
    );
    card(app, arena, t, body)
}

/// An agent at work: what it does, with which model, and since when.
fn work_row(app: &Notch, arena: &mut UiArena, t: &EayTheme, w: &Work) -> NodeId {
    let mark = at_work(app, arena, t, w.brand.as_ref(), 32.0);
    let detail = if w.model.is_empty() { w.doing().to_string() } else { format!("{}, {}", w.doing(), w.model) };
    ui!(arena, t =>
        Row(w_full, shrink_0, gap: 12.0, items_center, children: [
            mark,
            Column(grow: 1.0, min_w: 0.0, gap: 1.0, children: [
                Text(w.name.as_str(), size: t.type_scale.small, weight: SemiBold, color: t.colors.text, max_lines: 1),
                Text(detail, size: t.type_scale.caption, color: t.colors.text_secondary, max_lines: 1),
            ]),
            Text(span(w.lasted()), size: t.type_scale.caption, color: t.colors.text_secondary, no_wrap),
        ])
    )
}

fn recent_row(arena: &mut UiArena, t: &EayTheme, r: &Event, mark: NodeId) -> NodeId {
    let mark = match &r.brand {
        Some(brand) => logo(arena, t, brand, 20.0),
        None => mark,
    };
    let name = r.agent.as_deref().or(r.brand.as_ref().map(|b| b.name.as_str())).unwrap_or("Agent");
    ui!(arena, t =>
        Row(w_full, shrink_0, gap: 12.0, items_center, children: [
            Row(w: 32.0, shrink_0, justify_center, children: [mark]),
            Column(grow: 1.0, min_w: 0.0, gap: 1.0, children: [
                Text(name, size: t.type_scale.small, color: t.colors.text, max_lines: 1),
                Text(r.message.as_str(), size: t.type_scale.caption, color: t.colors.text_muted, max_lines: 2),
            ]),
        ])
    )
}
