//! Agents tab: tool calls waiting for approval, live runs, and recent activity.

use crate::app::{GatewayMsg, Msg, Notch, Tab};
use crate::core::gateway::{Approval, Event};
use crate::ui::controls::{card, copy_install_command, group, icon, pill};
use eayui_components::{IconKind, LoadingDots, ui};
use eayui_core::{EayTheme, NodeId, UiArena};

pub fn view(app: &Notch, arena: &mut UiArena, t: &EayTheme) -> NodeId {
    let mut items: Vec<NodeId> = Vec::new();

    if !app.connected {
        let start = Msg::Gateway(GatewayMsg::Start);
        let action = match app.service.busy {
            Some(doing) => pill(doing, true, start).disabled(true),
            None if app.service.installed => pill("Start eay-gateway", true, start),
            None => copy_install_command(true),
        };
        let action = action.build(arena, t);
        let reason = format!("{} ({})", app.offline, app.gateway.base_url());
        let body = empty(arena, t, "eay-gateway is not connected", &reason, action);
        items.push(card(app, arena, t, body));
    } else if app.approvals.is_empty() && app.runs.is_empty() {
        let action = pill("New task", app.recent_runs.is_empty(), Msg::SelectTab(Tab::Ask)).build(arena, t);
        let body = empty(arena, t, "No agents running", "Approvals and progress show up here.", action);
        items.push(card(app, arena, t, body));
    }

    if app.approvals.len() > 1 {
        let all = pill("Approve all", false, Msg::ApproveAll).build(arena, t);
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
    let mut activity: Vec<NodeId> = Vec::new();
    // A run waiting for approval is already shown by its approval above.
    for r in app.runs.iter().filter(|r| r.phase != "awaiting_approval") {
        let dots = LoadingDots::new().build(arena, t);
        activity.push(run_row(arena, t, r, dots));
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
            activity.push(run_row(arena, t, r, mark));
        }
    }

    if !activity.is_empty() {
        let body = ui!(arena, t => Column(w_full, gap: 12.0, children: [for a in activity { a }]));
        items.push(card(app, arena, t, body));
    }

    ui!(arena, t => Column(w_full, gap: 12.0, children: [for item in items { item }]))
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
    let deny = pill("Deny", false, Msg::Decide(a.id.clone(), false)).build(arena, t);
    let approve = pill("Approve", true, Msg::Decide(a.id.clone(), true)).build(arena, t);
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

fn run_row(arena: &mut UiArena, t: &EayTheme, r: &Event, mark: NodeId) -> NodeId {
    ui!(arena, t =>
        Row(w_full, shrink_0, gap: 10.0, items_center, children: [
            Container(w: 28.0, shrink_0, child: mark),
            Column(grow: 1.0, min_w: 0.0, gap: 1.0, children: [
                Text(r.agent.as_deref().unwrap_or("Agent"), size: t.type_scale.small, color: t.colors.text),
                Text(r.message.as_str(), size: t.type_scale.caption, color: t.colors.text_muted, max_lines: 2),
            ]),
        ])
    )
}
