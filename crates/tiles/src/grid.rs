//! The web map grid that both kinds of tile use.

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
