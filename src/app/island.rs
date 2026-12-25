//! How the island moves: springs, glass, opening and closing on hover.

use super::{MEASURE_BODY, MEASURE_FOOTER, Msg, Notch, Tab};
use crate::core::look::{GlassLayout, Material, tile_radius};
use crate::platform::{self, HANDLE, PANEL_MAX_HEIGHT, PANEL_WIDTH, Shape, Tile, tiles, window};
use eayui_core::{UiArena, spawn};
use std::time::{Duration, Instant};

// Keys for the island springs.
const SPRING_W: u64 = 0xEA7_0001;
const SPRING_H: u64 = 0xEA7_0002;
const SPRING_RADIUS: u64 = 0xEA7_0003;
const SPRING_OPEN: u64 = 0xEA7_0004;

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
        let idle = !self.is_waiting() && self.runs.is_empty() && self.ask.running.is_none() && !self.timer.is_running();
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
            self.refresh_system();
            self.refresh_usage();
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
        // Never take the panel away from someone who still has something to do in it.
        let busy = self.pinned || self.ask.running.is_some() || self.is_waiting() || !self.ask.draft.is_empty();
        if self.hovering && self.prefs.hover_to_expand {
            self.set_expanded(true);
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
