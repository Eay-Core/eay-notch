//! Windows has no glass to put behind the blocks of the panel.

use crate::platform::{Glass, Tile};

pub fn set_glass(_glass: Option<Glass>) {}

pub fn set_tiles(_tiles: &[Tile], _opacity: f32) {}
