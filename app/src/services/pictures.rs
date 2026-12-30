//! The small picture of a version that stands for its dataset in a list. It does not check access: ask only after the
//! policy has allowed it.

use std::sync::LazyLock;

use geotrove_tiles::{ColourBy, Ground, GroundLook, LayerPaint, Value};
use laravel::axum::body::Bytes;
use laravel::container::{Inject, singleton};
use laravel::str::Uuid;
use moka::future::Cache;
use serde_json::Value as Json;

use crate::models::meta::VectorMeta;
use crate::models::{DatasetVersion, LayerStyle, Meta, Mode, Style};
use crate::services::hex_sha256;
use crate::services::large_files::LargeFiles;
use crate::services::styles::{self, rgb};
use crate::services::tiles::{MapFile, Tiles};

/// Enough for some thousand pictures.
const CACHE_BYTES: u64 = 64 * 1024 * 1024;

/// Part of the tag of every picture. Raise it when pictures are drawn in another way, so that browsers ask for them again.
const DRAWING: u8 = 1;

/// The colours that the page gives to layers without one, from `layer-colour.ts`.
pub const LAYER_COLOURS: [&str; 6] = ["#2563eb", "#db2777", "#d97706", "#059669", "#7c3aed", "#dc2626"];

/// The colours of the default basemap, from `basemaps.ts`: the sea, the land and the borders.
pub const GROUND_COLOURS: [&str; 3] = ["#dbe4ea", "#f4f4f1", "#a1a1aa"];

/// The same outlines as below the maps in the browser.
static GROUND: LazyLock<Option<Ground>> = LazyLock::new(|| {
    let [sea, land, borders] = GROUND_COLOURS.map(|colour| colour_of(colour).unwrap_or_default());

    Ground::new(
        include_str!("../../resources/js/assets/world.json"),
        GroundLook { sea, land, borders },
    )
});

/// The pictures that were drawn last.
pub struct Pictures {
    /// By version and style. A version never changes once it is ready.
    drawn: Cache<(Uuid, String), Option<Bytes>>,
}

#[singleton]
async fn pictures() -> laravel::Result<Pictures> {
    Ok(Pictures {
        drawn: Cache::builder()
            .max_capacity(CACHE_BYTES)
            .weigher(|_, picture: &Option<Bytes>| {
                // The key and what the cache itself needs count too.
                let size = picture.as_ref().map_or(0, Bytes::len) + 256;
                u32::try_from(size).unwrap_or(u32::MAX)
            })
            .build(),
    })
}

/// A picture that can be drawn, with the style that it gets.
pub struct Picture {
    version: DatasetVersion,
    style: Option<Style>,
    look: String,
}

impl Picture {
    pub async fn of(version: DatasetVersion) -> laravel::Result<Self> {
        let style = styles::readable(&version).await.map(|(style, _)| style);
        let look = hex_sha256(&serde_json::to_string(&style)?);

        Ok(Self { version, style, look })
    }

    /// Changes whenever the picture would look different.
    pub fn etag(&self) -> String {
        format!("\"{}-picture-{DRAWING}-{}\"", self.version.id, self.look)
    }
}

impl Pictures {
    /// A square PNG of the whole version, or `None` if it is at no place that the map can show.
    pub async fn draw(
        &self,
        tiles: Inject<Tiles>,
        files: Inject<LargeFiles>,
        picture: Picture,
    ) -> laravel::Result<Option<Bytes>> {
        let key = (picture.version.id, picture.look.clone());
        let pictures = self.drawn.clone();

        // Goes on if the browser gives up, as when someone scrolls through a list, so that nothing is drawn twice.
        let drawn = tokio::spawn(async move {
            let drawing = async move {
                let png = draw(&tiles, files, picture).await?;

                Ok::<_, laravel::Error>(png.map(Bytes::from))
            };

            pictures.try_get_with(key, drawing).await
        });

        // The same failure may go to several who waited for the picture.
        drawn
            .await?
            .map_err(|error| laravel::Error::msg(format!("picture: {error}")))
    }
}

async fn draw(
    tiles: &Tiles,
    files: Inject<LargeFiles>,
    Picture { version, style, .. }: Picture,
) -> laravel::Result<Option<Vec<u8>>> {
    let ground = GROUND
        .as_ref()
        .ok_or_else(|| laravel::Error::msg("the outlines of the countries cannot be read"))?;
    let meta = Meta::of(&version)?;
    let fit = |colouring| style.and_then(|style| styles::fit(style, &meta, colouring).style);

    match &meta {
        // There is nothing to draw without places.
        Meta::Table(_) => Ok(None),
        Meta::Raster(raster) => {
            let map = MapFile::first(&version)?;
            let colouring = tiles.colouring(files.clone(), &map).await?;
            let style = styles::raster(fit(Some(colouring)).as_ref(), raster);

            tiles
                .raster_picture(files, &map, raster.extent.bounds, style, ground)
                .await
        }
        Meta::Vector(vector) => {
            let layers = paints(fit(None).as_ref(), vector);

            tiles
                .vector_picture(files, &version, vector.extent.bounds, layers, ground)
                .await
        }
    }
}

/// How each layer looks on the map: `colourOf` in `style.ts` says the same in the browser.
fn paints(style: Option<&Style>, meta: &VectorMeta) -> Vec<LayerPaint> {
    let styled = match style {
        Some(Style::Vector { layers }) => layers.as_slice(),
        _ => &[],
    };

    meta.layers
        .iter()
        .zip(LAYER_COLOURS.iter().cycle())
        .map(|(layer, fallback)| {
            let style = styled.iter().find(|style| style.layer == layer.name);
            let colour = style.and_then(|style| style.colour.as_deref()).unwrap_or(fallback);

            LayerPaint {
                name: layer.name.clone(),
                colour: colour_of(colour).unwrap_or_default(),
                by: style.and_then(colour_by),
            }
        })
        .collect()
}

fn colour_by(style: &LayerStyle) -> Option<ColourBy> {
    let column = style.by.clone()?;
    let stops = style
        .stops
        .iter()
        .filter_map(|stop| Some((&stop.value, colour_of(&stop.colour)?)));

    match style.mode {
        Mode::Single => None,
        Mode::Categories => Some(ColourBy::Categories {
            column,
            stops: stops
                .filter_map(|(value, colour)| Some((value_of(value)?, colour)))
                .collect(),
        }),
        Mode::Steps => Some(ColourBy::Steps {
            column,
            stops: stops
                .filter_map(|(value, colour)| Some((value.as_f64()?, colour)))
                .collect(),
        }),
    }
}

fn value_of(value: &Json) -> Option<Value> {
    match value {
        Json::String(text) => Some(Value::Text(text.clone())),
        Json::Number(number) => number.as_f64().map(Value::Number),
        Json::Bool(truth) => Some(Value::Truth(*truth)),
        _ => None,
    }
}

fn colour_of(text: &str) -> Option<[u8; 3]> {
    rgb(text.strip_prefix('#')?)
}
