//! The web map grid that both kinds of tile use.

use std::f64::consts::PI;

/// Half the width of the world in web mercator metres.
pub(crate) const HALF_WORLD: f64 = 20_037_508.342_789_244;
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
