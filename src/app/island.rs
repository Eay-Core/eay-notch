//! How the island moves: springs, glass, opening and closing on hover.

use super::{MEASURE_BODY, MEASURE_FOOTER, Msg, Notch, Reply, Tab};
use crate::core::look::{GlassLayout, Material, tile_radius};
use crate::platform::{self, HANDLE, PANEL_MAX_HEIGHT, PANEL_WIDTH, Shape, Tile, tiles, window};
use eayui_core::{UiArena, spawn};
use std::time::{Duration, Instant};

// Keys for the island springs.
const SPRING_W: u64 = 0xEA7_0001;
const SPRING_H: u64 = 0xEA7_0002;
const SPRING_RADIUS: u64 = 0xEA7_0003;
const SPRING_OPEN: u64 = 0xEA7_0004;

/// How long news stay open that nobody points at.
const NEWS: Duration = Duration::from_secs(10);

/// How much wider the closed notch is on each side while it has news.
const NEWS_WING: f32 = 44.0;

impl Notch {
    /// Whether the island is glass, or a solid panel by choice or on older macOS.
    pub fn is_glass(&self) -> bool {
        self.prefs.liquid_glass && window::has_glass()
    }

    /// Whether every block is its own piece of glass, with nothing behind them.
    pub fn is_tiled(&self) -> bool {
        self.is_glass() && self.prefs.look.layout == GlassLayout::Tiles
    }

    /// Whether only a thin handle shows at the edge of the screen.
    pub(super) fn is_tucked(&self) -> bool {
        let quiet = !self.is_waiting() && !self.is_working() && self.closed.news.is_none();
        let idle = quiet && self.ask.running.is_none() && !self.timer.is_running();
        self.prefs.tuck_away && !window::has_notch() && idle && !self.hovering && !self.files_over
    }

    /// Whether an agent cannot go on without the user.
    pub fn is_waiting(&self) -> bool {
        !self.approvals.is_empty() || !self.questions.is_empty()
    }

    pub(super) fn sync_glass(&self) {
        let glass = self.is_glass().then_some(platform::Glass {
            clear: self.prefs.look.material == Material::Clear,
            dark: !self.prefs.theme_preset.is_light(),
        });
        let tiled = self.is_tiled();
        window::set_glass(glass.filter(|_| !tiled));
        tiles::set_glass(glass.filter(|_| tiled));
    }

    pub(super) fn set_expanded(&mut self, expanded: bool) {
        if self.expanded == expanded {
            return;
        }
        self.expanded = expanded;
        if expanded {
            self.opened_at = Instant::now();
            self.closed.news = None;
            self.refresh_system();
            self.refresh_usage();
        }
    }

    /// The user opens the panel. If the closed notch just said that an agent is done, they want
    /// to see that.
    pub(super) fn open_by_hand(&mut self) {
        if !self.expanded && self.closed.news.is_some() {
            self.tab = Tab::Agents;
        }
        self.set_expanded(true);
    }

    /// Opens the panel for news. If nobody points at it, it closes again by itself.
    pub(super) fn open_for_news(&mut self, tab: Tab) {
        self.tab = tab;
        if !self.expanded {
            self.set_expanded(true);
            self.hover_gen += 1;
            self.later(NEWS, Msg::HoverSettled(self.hover_gen));
        }
    }

    /// Springs the island towards its target. The glass and the pointer area follow it.
    pub(super) fn step_island(&mut self, arena: &mut UiArena) {
        let compact = window::compact();
        let key = self.tab.key();
        if let Some(body) = arena.measured_heights.get(&(MEASURE_BODY + key)) {
            let footer = arena.measured_heights.get(&(MEASURE_FOOTER + key)).unwrap_or(&0.0);
            self.panel_height = (compact.h + body + footer).min(PANEL_MAX_HEIGHT);
        }
        let target = if self.expanded {
            Shape { w: PANEL_WIDTH, h: self.panel_height, radius: self.prefs.corner_radius as f32 }
        } else if self.is_tucked() {
            HANDLE
        } else if self.closed.news.is_some() {
            Shape { w: compact.w + 2.0 * NEWS_WING, ..compact }
        } else {
            compact
        };
        let spring = self.prefs.spring();
        self.shape = Shape {
            w: arena.animate_spring_with(SPRING_W, target.w, spring),
            h: arena.animate_spring_with(SPRING_H, target.h, spring).max(HANDLE.h),
            radius: arena.animate_spring_with(SPRING_RADIUS, target.radius, spring).max(0.0),
        };
        let open = if self.expanded { 1.0 } else { 0.0 };
        self.openness = arena.animate_spring_with(SPRING_OPEN, open, spring).clamp(0.0, 1.0);
        window::set_shape(self.shape);
    }

    /// Puts native glass behind the tiles of the last layout.
    pub(super) fn step_tiles(&mut self, arena: &UiArena) {
        let drawn = platform::lagged_shape().h;
        let mut found: Vec<(u64, Tile)> = arena
            .pointer
            .tracked_rects
            .iter()
            .filter_map(|(&key, &(r, clip))| {
                let c = clip.unwrap_or(r);
                let radius = tile_radius(key)?;
                let tile = Tile { rect: [r.x, r.y, r.width, r.height], clip: [c.x, c.y, c.width, c.height.min(drawn - c.y).max(0.0)], radius };
                Some((key, tile))
            })
            .collect();
        found.sort_by_key(|(key, _)| *key);
        let now: Vec<Tile> = found.into_iter().map(|(_, tile)| tile).collect();
        tiles::set_tiles(&now, self.content_opacity());
        // Tiles are placed one frame after their content, so a move needs one more frame.
        self.remeasure |= now != self.tiles;
        self.tiles = now;
    }

    /// The content of the panel appears once the island is mostly open.
    pub fn content_opacity(&self) -> f32 {
        ((self.openness - 0.3) / 0.7).clamp(0.0, 1.0)
    }

    pub(super) fn set_hovering(&mut self, hovering: bool) {
        self.hovering = hovering;
        window::set_click_through(!hovering);
        self.hover_gen += 1;
        let (id, delay) = (self.hover_gen, if hovering { self.prefs.expand_delay_ms } else { self.prefs.collapse_delay_ms });
        if let Some(handle) = self.handle.clone() {
            spawn(move || {
                std::thread::sleep(Duration::from_millis(delay));
                handle.dispatch(Msg::HoverSettled(id));
            });
        }
    }

    pub(super) fn hover_settled(&mut self) {
        // Never take the panel away from someone who is writing. Everything else goes on without it,
        // and the closed notch says what runs or waits.
        let writing = !self.ask.draft.is_empty() || self.replies.iter().any(|r| *r != Reply::default());
        let busy = self.pinned || writing;
        if self.hovering && self.prefs.hover_to_expand {
            self.open_by_hand();
        } else if !self.hovering && self.prefs.auto_collapse_on_leave && !busy {
            self.set_expanded(false);
        }
    }

    /// Opens the shelf as soon as files are dragged onto the notch.
    pub(super) fn follow_file_drag(&mut self, over: bool) {
        if over && !self.files_over {
            self.tab = Tab::Shelf;
            self.set_expanded(true);
        }
        self.files_over = over;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::AgentsMsg;
    use crate::core::gateway::{Approval, Gateway, Waiting};
    use eayui_core::{EayApp, TestHarness};
    use serde_json::json;

    fn asked() -> Notch {
        let mut app = Notch::new(Gateway::new(String::new()));
        app.prefs = crate::core::prefs::Prefs::default();
        app.connected = true;
        let call = Approval { id: "a".into(), agent: None, tool: "run".into(), arguments: json!({}) };
        app.update(Msg::Agents(AgentsMsg::Waiting(Waiting { approvals: vec![call], ..Waiting::default() })));
        assert!(app.expanded && app.tab == Tab::Agents);
        app
    }

    #[test]
    fn a_waiting_agent_does_not_keep_the_panel_open() {
        // Nobody points at it.
        let mut app = asked();
        app.update(Msg::HoverSettled(app.hover_gen));
        assert!(!app.expanded && app.status().0 == "Approve");

        // The pointer was on it and leaves.
        let mut app = asked();
        let news = app.hover_gen;
        app.update(Msg::Hover(true));
        app.update(Msg::HoverSettled(news));
        assert!(app.expanded, "the pointer is on it");
        app.update(Msg::Hover(false));
        app.update(Msg::HoverSettled(app.hover_gen));
        assert!(!app.expanded);
    }

    #[test]
    fn a_click_on_the_bar_closes_the_panel_while_an_agent_waits() {
        let mut app = asked();
        app.opened_at -= Duration::from_secs(1);
        let mut ui = TestHarness::with_size(app, platform::CANVAS.0, platform::CANVAS.1);
        ui.advance(2.0);
        assert!(ui.click("Close eay-notch"));
        assert!(!ui.app().expanded);
    }

    #[test]
    fn someone_who_writes_an_answer_keeps_the_panel() {
        let mut app = asked();
        app.replies = vec![Reply { picked: Vec::new(), text: "because".into() }];
        app.update(Msg::HoverSettled(app.hover_gen));
        assert!(app.expanded);
    }
}
