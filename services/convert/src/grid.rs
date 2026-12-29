//! Finds the place of a raster on the web map.

use std::f64::consts::PI;

use crate::job::{Failure, Tools};
use crate::raster::{self, Info, PICKED, info};

/// Half the width of the web map, in metres.
const HALF_WORLD: f64 = 20_037_508.342_789_244;
const TILE_PIXELS: f64 = 256.0;
/// The last zoom level that GDAL's web map grid has.
const LAST_ZOOM: f64 = 24.0;

/// The map tiles that a raster touches, at the zoom level nearest to its own detail.
#[derive(Clone)]
pub struct Grid {
    pub zoom: u32,
    /// Columns from the west and rows from the north, each up to but without the second number.
    columns: [f64; 2],
    rows: [f64; 2],
    /// West, south, east and north in degrees.
    pub bounds: [f64; 4],
}

impl Grid {
    /// Reads no pixels. Reprojecting to the web map itself would misjudge a raster that crosses
    /// longitude 180, because its two ends lie at the two ends of the map. So this measures on a
    /// map that is cut open on the other side of the Earth.
    pub fn of(tools: &Tools, source: &Info) -> Result<Self, Failure> {
        let refused = || Failure::refused("This file cannot be placed on the web map");
        let [right, bottom] = source.size.map(|pixels| pixels.saturating_sub(1));
        // Some rasters have a pole in the middle, so this then tries places nearer to the edges.
        let places = [
            (right / 2, bottom / 2),
            (right / 2, bottom / 4),
            (right / 2, 0),
            (right / 2, bottom),
            (0, 0),
            (right, bottom),
        ];
        let mut pixel = None;
        for place in places {
            pixel = Pixel::measure(tools, place)?;
            if pixel.is_some() {
                break;
            }
        }
        let pixel = pixel.ok_or_else(refused)?;
        let zoom = (2.0 * HALF_WORLD / TILE_PIXELS / pixel.size).log2().round();
        let zoom = zoom.clamp(0.0, LAST_ZOOM);

        let ([west, south, east, north], error) = match Self::extent_in_degrees(tools, source)? {
            Some(extent) => (extent, 0.0),
            None => extent(tools, pixel.longitude)?.ok_or_else(refused)?,
        };
        // A pole is endlessly far away on the web map, which leaves the other edges uncertain.
        let margin = if error > 2.0 * pixel.size { error } else { 0.0 };
        let (mut west, mut east) = (west - margin, east + margin);
        let slack = pixel.size.max(1.0);
        if west < -HALF_WORLD - slack || east > HALF_WORLD + slack || east - west > 1.8 * HALF_WORLD {
            (west, east) = (-HALF_WORLD, HALF_WORLD);
        }

        let last = zoom.exp2();
        let tile = 2.0 * HALF_WORLD / last;
        // A raster that ends where a tile ends does not touch the next one.
        let tiles = |from: f64, to: f64| {
            let first = (from / tile + 1e-6).floor().clamp(0.0, last - 1.0);
            [first, (to / tile - 1e-6).ceil().clamp(first + 1.0, last)]
        };
        let longitude = |x: f64| (x / HALF_WORLD * 180.0).clamp(-180.0, 180.0);
        let latitude = |y: f64| {
            let y = y.clamp(-HALF_WORLD, HALF_WORLD);
            (y / HALF_WORLD * PI).sinh().atan().to_degrees()
        };
        Ok(Self {
            zoom: zoom as u32,
            columns: tiles(west + HALF_WORLD, east + HALF_WORLD),
            rows: tiles(HALF_WORLD - north - margin, HALF_WORLD - south + margin),
            bounds: [longitude(west), latitude(south), longitude(east), latitude(north)],
        })
    }

    /// Exact also at the poles, for a source that counts in degrees from Greenwich.
    fn extent_in_degrees(tools: &Tools, source: &Info) -> Result<Option<[f64; 4]>, Failure> {
        let system = source.coordinate_system.as_ref();
        let Some([left, across, 0.0, top, 0.0, down]) = source.geo_transform else {
            return Ok(None);
        };
        if !system.is_some_and(|system| system.wkt.starts_with("GEOG")) {
            return Ok(None);
        }
        // They differ if the source counts in another unit, from another meridian, or on another
        // model of the Earth. A pole has no longitude, so this looks at the middle.
        let [x, y] = source.size.map(|pixels| pixels / 2);
        let is_same = degrees(tools, x, y)?.is_some_and(|[longitude, latitude]| {
            turned(longitude - left - across * x as f64).abs() < across.abs() / 2.0
                && (latitude - top - down * y as f64).abs() < down.abs() / 2.0
        });
        if !is_same {
            return Ok(None);
        }
        let [right, bottom] = [
            left + across * source.size[0] as f64,
            top + down * source.size[1] as f64,
        ];
        // Turns the middle, because the edge may lie a hair beyond longitude 180.
        let middle = f64::midpoint(left, right);
        let metres = |longitude: f64| (longitude - middle + turned(middle)) / 180.0 * HALF_WORLD;
        Ok(Some([
            metres(left.min(right)),
            northing(top.min(bottom)),
            metres(left.max(right)),
            northing(top.max(bottom)),
        ]))
    }

    pub fn pixels(&self) -> u64 {
        let tiles = (self.columns[1] - self.columns[0]) * (self.rows[1] - self.rows[0]);
        // Stops at the largest number instead of wrapping around.
        (tiles * TILE_PIXELS * TILE_PIXELS) as u64
    }

    /// The edges in metres, as `gdalwarp -te` takes them, and the size of a pixel.
    pub fn in_metres(&self) -> ([String; 4], String) {
        let tile = 2.0 * HALF_WORLD / f64::from(self.zoom).exp2();
        let [west, east] = self.columns.map(|column| column * tile - HALF_WORLD);
        let [north, south] = self.rows.map(|row| HALF_WORLD - row * tile);
        let edges = [west, south, east, north].map(|edge| edge.to_string());
        (edges, (tile / TILE_PIXELS).to_string())
    }
}

/// One pixel of the source on the web map.
struct Pixel {
    longitude: f64,
    /// In metres on the map.
    size: f64,
}

impl Pixel {
    /// Gives nothing if the pixel is beyond the end of the web map.
    fn measure(tools: &Tools, (x, y): (u64, u64)) -> Result<Option<Self>, Failure> {
        let corners = [
            degrees(tools, x, y)?,
            degrees(tools, x + 1, y)?,
            degrees(tools, x, y + 1)?,
        ];
        let [Some(first), Some(right), Some(below)] = corners else {
            return Ok(None);
        };
        if [first, right, below].iter().any(|corner| corner[1].abs() > 85.05) {
            return Ok(None);
        }
        let edge = |to: [f64; 2]| {
            // The corners may lie on both sides of longitude 180.
            let x = turned(to[0] - first[0]) / 180.0 * HALF_WORLD;
            (x, northing(to[1]) - northing(first[1]))
        };
        let (across, down) = (edge(right), edge(below));
        let size = (across.0 * down.1 - across.1 * down.0).abs().sqrt();
        let longitude = turned(first[0]);
        Ok((size > 0.0).then_some(Self { longitude, size }))
    }
}

/// The longitude and latitude of the upper left corner of a pixel.
fn degrees(tools: &Tools, x: u64, y: u64) -> Result<Option<[f64; 2]>, Failure> {
    let (x, y) = (x.to_string(), y.to_string());
    let args = ["-t_srs", "EPSG:4326", "-output_xy", "-coord", &x, &y, PICKED];
    let finished = tools.gdal(raster::PICKED_DRIVERS, "gdaltransform", &args)?;
    let answer = String::from_utf8_lossy(&finished.output);
    let mut numbers = answer.split_whitespace().map_while(|text| text.parse::<f64>().ok());
    let place = numbers.next().zip(numbers.next());
    Ok(place
        .filter(|(longitude, latitude)| finished.code == 0 && longitude.is_finite() && latitude.is_finite())
        .map(|(longitude, latitude)| [longitude, latitude]))
}

/// The same longitude, from -180 up to 180.
fn turned(degrees: f64) -> f64 {
    (degrees + 180.0).rem_euclid(360.0) - 180.0
}

/// Metres from the equator on the web map, which ends before the poles.
fn northing(latitude: f64) -> f64 {
    let y = latitude.to_radians().tan().asinh() / PI * HALF_WORLD;
    if latitude.abs() < 85.06 {
        y.clamp(-HALF_WORLD, HALF_WORLD)
    } else {
        HALF_WORLD.copysign(latitude)
    }
}

/// Turns metres from the equator on a true Mercator map into those on the web map, which takes the
/// Earth for a ball.
fn on_the_web_map(y: f64) -> f64 {
    const RADIUS: f64 = 6_378_137.0;
    /// How much the Earth differs from a ball, as WGS 84 says.
    const ECCENTRICITY: f64 = 0.081_819_190_842_621_49;
    let mut latitude: f64 = 0.0;
    // Each round makes the error over 100 times smaller.
    for _ in 0..8 {
        let flattening = ECCENTRICITY * (ECCENTRICITY * latitude.sin()).atanh();
        latitude = (y / RADIUS + flattening).sinh().atan();
    }
    northing(latitude.to_degrees())
}

/// West, south, east and north of the source in metres on the web map, and how far they may be off.
/// The map is cut open on the other side of the Earth from the given longitude.
fn extent(tools: &Tools, longitude: f64) -> Result<Option<([f64; 4], f64)>, Failure> {
    const FILE: &str = "extent.vrt";
    // Not `webmerc`: with that and another middle, PROJ leaves out the shift from other models of
    // the Earth.
    let map = format!("+proj=merc +datum=WGS84 +lon_0={longitude} +units=m +no_defs");
    if tools
        .gdal(
            raster::PICKED_DRIVERS,
            "gdalwarp",
            &["-of", "VRT", "-t_srs", &map, PICKED, FILE],
        )?
        .code
        != 0
    {
        return Ok(None);
    }
    let warped = info(tools, raster::PICKED_DRIVERS, &[FILE])?;
    let centre = longitude / 180.0 * HALF_WORLD;
    Ok(warped.geo_transform.and_then(|[west, across, _, north, _, down]| {
        let east = west + across * warped.size[0] as f64;
        let south = north + down * warped.size[1] as f64;
        let edges = [
            west + centre,
            on_the_web_map(south),
            east + centre,
            on_the_web_map(north),
        ];
        edges.iter().all(|edge| edge.is_finite()).then_some((edges, across))
    }))
}
