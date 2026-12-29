//! The web map grid that both kinds of tile use.

use std::f64::consts::PI;

/// Half the width of the world in web mercator metres.
pub const HALF_WORLD: f64 = 20_037_508.342_789_244;
/// Pixels along one side of a map tile.
pub(crate) const TILE: usize = 256;
/// Deeper than any map asks for, and small enough that pixel numbers stay exact.
pub(crate) const MAX_ZOOM: u8 = 30;

/// Whether the web map grid has a tile with these numbers.
pub fn tile_exists(z: u8, x: u32, y: u32) -> bool {
    z <= MAX_ZOOM && x < (1 << z) && y < (1 << z)
}

/// Whether the web map reaches this place.
pub(crate) fn on_the_map(longitude: f64, latitude: f64) -> bool {
    longitude.abs() <= 180.0 && latitude.abs() <= degrees(0.0, 0.0).1
}

/// Where a place lies on the web map, from 0 to 1 across and down. The map ends near 85 degrees north and south.
pub(crate) fn world_position(longitude: f64, latitude: f64) -> (f64, f64) {
    let across = (longitude + 180.0) / 360.0;
    let down = (1.0 - latitude.to_radians().tan().asinh() / PI) / 2.0;
    (across.clamp(0.0, 1.0), down.clamp(0.0, 1.0))
}

/// The longitude and latitude of a place on the web map, the other way round from `world_position`.
pub(crate) fn degrees(across: f64, down: f64) -> (f64, f64) {
    let latitude = (PI * (1.0 - 2.0 * down)).sinh().atan().to_degrees();
    (across * 360.0 - 180.0, latitude)
}

/// A square part of the web map that a picture shows, from 0 to 1 across and down.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Square {
    pub left: f64,
    pub top: f64,
    pub span: f64,
}

impl Square {
    /// The smallest one that holds all of `bounds`, which are west, south, east and north in degrees, but not smaller
    /// than `least`. The shorter side gets room around it.
    pub fn around([west, south, east, north]: [f64; 4], least: f64) -> Option<Self> {
        let ((left, top), (right, bottom)) = (world_position(west, north), world_position(east, south));
        let span = (right - left).max(bottom - top).max(least);

        let square = Self {
            left: (left + right - span) / 2.0,
            top: (top + bottom - span) / 2.0,
            span,
        };

        // `max` passes over what is not a number, but these do not.
        (square.left.is_finite() && square.top.is_finite()).then_some(square)
    }

    /// With this share of its width added on each side.
    pub fn with_room(self, share: f64) -> Self {
        Self {
            left: self.left - self.span * share,
            top: self.top - self.span * share,
            span: self.span * (1.0 + 2.0 * share),
        }
    }
}
