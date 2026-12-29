//! A whole dataset in one small picture, on a plain map of the world.

use std::collections::HashMap;

use bytes::Bytes;
use geozero::error::Result as GeoResult;
use geozero::mvt::{Message, Tile, tile};
use geozero::{GeomProcessor, GeozeroGeometry};
use pmtiles::TileCoord;
use tiny_skia::{Color, FillRule, LineCap, LineJoin, Mask, Paint, PathBuilder, Pixmap, Rect, Stroke, Transform};

use crate::grid::{Square, TILE, world_position};
use crate::raster::{Cog, RasterError, Style, colours, encode, picture_square, preview_window, read_window};
use crate::vector::{Archive, VectorError};

/// The share of a picture that stays free on each side of shapes, so that none of them touches the edge.
const ROOM: f64 = 0.08;
/// A picture needs four. More are only read from an archive that starts at a high zoom level.
const MOST_TILES: usize = 16;
/// Of a file with more shapes in these tiles, some are left out, evenly over all of it.
const MOST_SHAPES: usize = 50_000;
/// What a tile counts across if it does not say so.
const EXTENT: u32 = 4096;

/// Across and down.
type Corner = (f64, f64);

/// The map below a dataset: the outlines of the countries.
pub struct Ground {
    /// The corners of each outline on the web map, from 0 to 1.
    countries: Vec<Vec<Corner>>,
    look: GroundLook,
}

/// The colours of the ground.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GroundLook {
    pub sea: [u8; 3],
    pub land: [u8; 3],
    pub borders: [u8; 3],
}

impl Ground {
    /// Reads the outlines of the countries from GeoJSON, or gives nothing if it holds none.
    pub fn new(countries: &str, look: GroundLook) -> Option<Self> {
        let mut outline = Outline::new(world_position);
        geozero::geojson::GeoJson(countries).process_geom(&mut outline).ok()?;

        (!outline.lines.is_empty()).then_some(Self {
            countries: outline.lines,
            look,
        })
    }

    fn paint(&self, square: Square) -> Pixmap {
        let mut picture = Pixmap::new(TILE as u32, TILE as u32).expect("the size of a tile is a size");
        picture.fill(opaque(self.look.sea));
        let scale = TILE as f64 / square.span;
        let place = |&(across, down): &Corner| ((across - square.left) * scale, (down - square.top) * scale);
        let countries = self
            .countries
            .iter()
            .map(|country| nearby(country.iter().map(place).collect()));
        if let Some(countries) = path(countries, true) {
            let plain = Transform::identity();
            picture.fill_path(&countries, &paint(self.look.land, 1.0), FillRule::EvenOdd, plain, None);
            picture.stroke_path(&countries, &paint(self.look.borders, 1.0), &stroke(0.8), plain, None);
        }

        picture
    }
}

/// The part of an area on and just around the picture. Close up, a country is millions of pixels wide, which the
/// drawing library cannot take. The new edges lie outside the picture.
fn nearby(mut corners: Vec<Corner>) -> Vec<Corner> {
    const LOW: f64 = -8.0;
    const HIGH: f64 = TILE as f64 + 8.0;
    // One side after the other: how far a corner is within it.
    let sides: [fn(Corner) -> f64; 4] = [|(x, _)| x - LOW, |(x, _)| HIGH - x, |(_, y)| y - LOW, |(_, y)| HIGH - y];
    for within in sides {
        let mut kept = Vec::with_capacity(corners.len());
        let before = corners.iter().cycle().skip(corners.len().saturating_sub(1));
        for (&from, &to) in before.zip(&corners) {
            let (start, end) = (within(from), within(to));
            if (start < 0.0) != (end < 0.0) {
                let share = start / (start - end);
                kept.push((from.0 + (to.0 - from.0) * share, from.1 + (to.1 - from.1) * share));
            }
            if end >= 0.0 {
                kept.push(to);
            }
        }
        corners = kept;
    }

    corners
}

fn path(lines: impl IntoIterator<Item = Vec<Corner>>, closes: bool) -> Option<tiny_skia::Path> {
    let mut path = PathBuilder::new();
    for line in lines {
        for (index, (x, y)) in line.into_iter().enumerate() {
            if index == 0 {
                path.move_to(x as f32, y as f32);
            } else {
                path.line_to(x as f32, y as f32);
            }
        }
        if closes {
            path.close();
        }
    }

    path.finish()
}

/// How one layer of a vector file is drawn.
#[derive(Debug, Clone, PartialEq)]
pub struct LayerPaint {
    /// The layer's name in the tiles.
    pub name: String,
    /// For every shape that `by` says nothing about.
    pub colour: [u8; 3],
    pub by: Option<ColourBy>,
}

/// Colours that depend on the value of a column.
#[derive(Debug, Clone, PartialEq)]
pub enum ColourBy {
    /// The colour of the same value.
    Categories {
        column: String,
        stops: Vec<(Value, [u8; 3])>,
    },
    /// The colour of the last number that is not above the value. They rise.
    Steps { column: String, stops: Vec<(f64, [u8; 3])> },
}

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Text(String),
    Number(f64),
    Truth(bool),
}

/// Draws all of `bounds` of a raster as a PNG, or nothing if the bounds are no place. They are west, south, east and
/// north in degrees.
pub async fn raster_picture(
    cog: &Cog,
    bounds: [f64; 4],
    style: &Style,
    ground: &'static Ground,
) -> Result<Option<Vec<u8>>, RasterError> {
    let Some((index, place)) = preview_window(bounds, cog.levels()) else {
        return Ok(None);
    };
    let square = picture_square(&cog.levels()[index], &place);
    let window = read_window(cog, index, place).await?;
    let style = style.clone();
    let drawn = tokio::task::spawn_blocking(move || {
        let mut picture = ground.paint(square);
        let below = picture.data_mut().as_chunks_mut::<4>().0;
        for (below, [red, green, blue, alpha]) in below.iter_mut().zip(colours(&window, &style).as_chunks::<4>().0) {
            let mix = |over: u8, under: u8| {
                let alpha = u32::from(*alpha);
                ((u32::from(over) * alpha + u32::from(under) * (255 - alpha) + 127) / 255) as u8
            };
            *below = [mix(*red, below[0]), mix(*green, below[1]), mix(*blue, below[2]), 255];
        }

        encode(picture.data())
    });

    Ok(Some(drawn.await?))
}

/// Draws all of `bounds` of a vector file as a PNG, or nothing if the bounds are no place. They are west, south, east
/// and north in degrees. The first layer is at the bottom, but lines are above areas, and points above both.
pub async fn vector_picture(
    archive: &Archive,
    bounds: [f64; 4],
    layers: Vec<LayerPaint>,
    ground: &'static Ground,
) -> Result<Option<Vec<u8>>, VectorError> {
    let zooms = archive.zooms();
    // A single point is shown with the land around it, as far as the deepest tile goes.
    let Some(square) = Square::around(bounds, 0.5f64.powi(i32::from(*zooms.end()))) else {
        return Ok(None);
    };
    let square = square.with_room(ROOM);
    let zoom = ((-square.span.log2()).max(0.0) as u8).clamp(*zooms.start(), *zooms.end());
    let mut tiles = Vec::new();
    for (x, y) in tiles_of(square, zoom).take(MOST_TILES) {
        if let Some(bytes) = archive.unpacked(TileCoord::new(zoom, x, y)?).await? {
            tiles.push((x, y, bytes));
        }
    }

    let drawn = tokio::task::spawn_blocking(move || {
        let mut picture = ground.paint(square);
        let tiles = tiles
            .into_iter()
            .map(|(x, y, bytes)| Piece::read(square, (zoom, x, y), bytes))
            .collect::<Result<Vec<_>, _>>()?;
        draw(&mut picture, &tiles, &layers);

        Ok::<_, VectorError>(encode(picture.data()))
    });

    Ok(Some(drawn.await??))
}

/// The tiles that a part of the map touches.
fn tiles_of(square: Square, zoom: u8) -> impl Iterator<Item = (u32, u32)> {
    let count = 2f64.powi(i32::from(zoom));
    let range = move |start: f64| {
        let tile = |place: f64| (place * count).floor().clamp(0.0, count - 1.0) as u32;
        tile(start)..=tile(start + square.span)
    };

    range(square.top).flat_map(move |y| range(square.left).map(move |x| (x, y)))
}

/// One tile, and where it lies on the picture.
struct Piece {
    layers: Vec<tile::Layer>,
    left: f64,
    top: f64,
    width: f64,
    /// Tiles hold what is just beyond their edge too, which the next one draws.
    within: Option<Mask>,
}

impl Piece {
    fn read(square: Square, (zoom, x, y): (u8, u32, u32), bytes: Bytes) -> Result<Self, VectorError> {
        let count = 2f64.powi(i32::from(zoom));
        let pixels = TILE as f64 / square.span;
        let edge = |tile: u32, start: f64| (f64::from(tile) / count - start) * pixels;
        let (left, top, width) = (edge(x, square.left), edge(y, square.top), pixels / count);
        let whole = |edge: f64| edge.round() as f32;
        // On whole pixels, so that two neighbours meet and do not overlap.
        let within = Rect::from_ltrb(whole(left), whole(top), whole(left + width), whole(top + width))
            .zip(Mask::new(TILE as u32, TILE as u32))
            .map(|(rect, mut mask)| {
                let path = PathBuilder::from_rect(rect);
                mask.fill_path(&path, FillRule::Winding, false, Transform::identity());
                mask
            });

        Ok(Self {
            layers: Tile::decode(bytes)
                .map_err(|error| VectorError::Tile(Box::new(error)))?
                .layers,
            left,
            top,
            width,
            within,
        })
    }
}

/// What is drawn after what, so that nothing small is covered.
#[derive(Clone, Copy, PartialEq)]
enum Pass {
    Areas,
    Lines,
    Points,
}

fn draw(picture: &mut Pixmap, tiles: &[Piece], paints: &[LayerPaint]) {
    let mut groups = Vec::new();
    for pass in [Pass::Areas, Pass::Lines, Pass::Points] {
        for paint in paints {
            let count: usize = shapes(tiles, paint, pass).map(|(.., shapes)| shapes.count()).sum();
            if count > 0 {
                groups.push((pass, paint, count));
            }
        }
    }

    // Each layer has a share of its own, so that a large one takes nothing from the others.
    let most = (MOST_SHAPES / groups.len().max(1)).max(1);
    for (pass, look, count) in groups {
        let every = count.div_ceil(most);
        // Goes on from tile to tile, so that none is left out for having few.
        let mut index = 0;
        for (piece, layer, shapes) in shapes(tiles, look, pass) {
            let chosen = shapes.filter(|_| {
                index += 1;
                (index - 1) % every == 0
            });
            draw_layer(picture, piece, layer, look, pass, chosen);
        }
    }
}

/// The shapes of one kind in a layer, for each tile that has the layer.
fn shapes<'a>(
    tiles: &'a [Piece],
    look: &'a LayerPaint,
    pass: Pass,
) -> impl Iterator<Item = (&'a Piece, &'a tile::Layer, impl Iterator<Item = &'a tile::Feature>)> {
    tiles.iter().flat_map(move |piece| {
        let layers = piece.layers.iter().filter(|layer| layer.name == look.name);

        layers.map(move |layer| {
            let shapes = layer.features.iter().filter(move |shape| pass_of(shape) == Some(pass));
            (piece, layer, shapes)
        })
    })
}

fn draw_layer<'a>(
    picture: &mut Pixmap,
    piece: &Piece,
    layer: &tile::Layer,
    look: &LayerPaint,
    pass: Pass,
    shapes: impl Iterator<Item = &'a tile::Feature>,
) {
    let scale = piece.width / f64::from(layer.extent.unwrap_or(EXTENT).max(1));
    let place = |x: f64, y: f64| (piece.left + x * scale, piece.top + y * scale);
    let colour_of = Colours::of(layer, look);
    let (plain, within) = (Transform::identity(), piece.within.as_ref());
    for feature in shapes {
        let mut outline = Outline::new(place);
        // A shape that cannot be read is no reason to go without the others.
        if feature.process_geom(&mut outline).is_err() {
            continue;
        }
        let colour = colour_of.feature(feature);
        if pass == Pass::Points {
            for (x, y) in outline.points {
                // A white rim around the colour, as on the map.
                for (radius, colour) in [(5.0, [255; 3]), (4.0, colour)] {
                    if let Some(circle) = PathBuilder::from_circle(x as f32, y as f32, radius) {
                        picture.fill_path(&circle, &paint(colour, 1.0), FillRule::Winding, plain, within);
                    }
                }
            }
            continue;
        }
        let Some(path) = path(outline.lines, pass == Pass::Areas) else {
            continue;
        };
        if pass == Pass::Areas {
            // The same shares as on the map in the browser.
            let share = if look.by.is_some() { 0.6 } else { 0.25 };
            picture.fill_path(&path, &paint(colour, share), FillRule::EvenOdd, plain, within);
            picture.stroke_path(&path, &paint(colour, 1.0), &stroke(1.0), plain, within);
        } else {
            picture.stroke_path(&path, &paint(colour, 1.0), &stroke(2.0), plain, within);
        }
    }
}

fn pass_of(feature: &tile::Feature) -> Option<Pass> {
    match feature.r#type() {
        tile::GeomType::Polygon => Some(Pass::Areas),
        tile::GeomType::Linestring => Some(Pass::Lines),
        tile::GeomType::Point => Some(Pass::Points),
        tile::GeomType::Unknown => None,
    }
}

/// The colours of one layer of one tile. A tile lists each column and each value once, and shapes name their places
/// in these lists, so each value is looked up only once.
struct Colours {
    column: Option<u32>,
    values: HashMap<u32, [u8; 3]>,
    other: [u8; 3],
}

impl Colours {
    fn of(layer: &tile::Layer, look: &LayerPaint) -> Self {
        let column = match &look.by {
            Some(ColourBy::Categories { column, .. } | ColourBy::Steps { column, .. }) => {
                layer.keys.iter().position(|key| key == column).map(|at| at as u32)
            }
            None => None,
        };
        let values = match (&look.by, column) {
            (Some(by), Some(_)) => (0u32..)
                .zip(&layer.values)
                .filter_map(|(at, value)| Some((at, by.colour(&read_value(value)?)?)))
                .collect(),
            _ => HashMap::new(),
        };

        Self {
            column,
            values,
            other: look.colour,
        }
    }

    fn feature(&self, feature: &tile::Feature) -> [u8; 3] {
        let pairs = feature.tags.as_chunks::<2>().0;
        let value = pairs.iter().find(|[key, _]| Some(*key) == self.column);

        value
            .and_then(|[_, value]| self.values.get(value))
            .copied()
            .unwrap_or(self.other)
    }
}

impl ColourBy {
    fn colour(&self, value: &Value) -> Option<[u8; 3]> {
        match (self, value) {
            (Self::Categories { stops, .. }, value) => {
                stops.iter().find(|(stop, _)| stop == value).map(|(_, colour)| *colour)
            }
            (Self::Steps { stops, .. }, Value::Number(number)) => stops
                .iter()
                .take_while(|(from, _)| from <= number)
                .last()
                .map(|(_, colour)| *colour),
            (Self::Steps { .. }, _) => None,
        }
    }
}

fn read_value(value: &tile::Value) -> Option<Value> {
    let whole = value.int_value.or(value.sint_value).map(|number| number as f64);
    let number = value
        .double_value
        .or(value.float_value.map(f64::from))
        .or(whole)
        .or(value.uint_value.map(|number| number as f64));

    value
        .string_value
        .clone()
        .map(Value::Text)
        .or(number.map(Value::Number))
        .or(value.bool_value.map(Value::Truth))
}

/// Collects a shape, with each corner put where `place` says.
struct Outline<F> {
    lines: Vec<Vec<Corner>>,
    points: Vec<Corner>,
    in_line: bool,
    place: F,
}

impl<F: Fn(f64, f64) -> Corner> Outline<F> {
    fn new(place: F) -> Self {
        Self {
            lines: Vec::new(),
            points: Vec::new(),
            in_line: false,
            place,
        }
    }
}

impl<F: Fn(f64, f64) -> Corner> GeomProcessor for Outline<F> {
    fn xy(&mut self, x: f64, y: f64, _idx: usize) -> GeoResult<()> {
        let corner = (self.place)(x, y);
        match self.lines.last_mut() {
            Some(line) if self.in_line => line.push(corner),
            _ => self.points.push(corner),
        }

        Ok(())
    }

    fn linestring_begin(&mut self, _tagged: bool, size: usize, _idx: usize) -> GeoResult<()> {
        self.in_line = true;
        // Whatever the shape says about itself.
        self.lines.push(Vec::with_capacity(size.min(4096)));

        Ok(())
    }

    fn linestring_end(&mut self, _tagged: bool, _idx: usize) -> GeoResult<()> {
        self.in_line = false;

        Ok(())
    }
}

fn opaque([red, green, blue]: [u8; 3]) -> Color {
    Color::from_rgba8(red, green, blue, 255)
}

fn paint([red, green, blue]: [u8; 3], share: f32) -> Paint<'static> {
    let mut paint = Paint::default();
    paint.set_color_rgba8(red, green, blue, (share * 255.0).round() as u8);
    paint.anti_alias = true;

    paint
}

fn stroke(width: f32) -> Stroke {
    Stroke {
        width,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Stroke::default()
    }
}
