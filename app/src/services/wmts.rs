//! Describes a raster as a WMTS 1.0.0 service with one layer. It does not check access: ask only after the policy has
//! allowed it.

use std::fmt::Write;

use geotrove_tiles::HALF_WORLD;
use quick_xml::escape::escape;

use crate::models::{Dataset, DatasetVersion, Meta, Style};
use crate::services::series_styles;
use crate::services::stac::home;

/// The scale of the one tile that holds the world, as the WMTS standard counts it.
const SCALE: f64 = 559_082_264.028_717_8;

/// The description of the service for one released version. A style that changes shows at the next reading, because
/// the address of the tiles names it.
pub fn describe(dataset: &Dataset, version: &DatasetVersion, meta: &Meta, style: Option<&Style>) -> String {
    let extent = meta.extent();
    let tiles = format!(
        "{}/api/versions/{}/raster/{{TileMatrix}}/{{TileCol}}/{{TileRow}}{}",
        home(),
        version.id,
        query(match meta {
            Meta::Raster(raster) => series_styles::first(style, raster),
            Meta::Vector(_) => style,
        })
    );
    let [west, south, east, north] = extent.bounds;
    let mut matrices = String::new();
    for zoom in 0..=extent.maxzoom {
        let across = 1u64 << zoom;
        // Writing to a `String` cannot fail.
        let _ = write!(
            matrices,
            "<TileMatrix><ows:Identifier>{zoom}</ows:Identifier><ScaleDenominator>{}</ScaleDenominator>\
             <TopLeftCorner>-{HALF_WORLD} {HALF_WORLD}</TopLeftCorner><TileWidth>256</TileWidth><TileHeight>256</TileHeight>\
             <MatrixWidth>{across}</MatrixWidth><MatrixHeight>{across}</MatrixHeight></TileMatrix>",
            SCALE / across as f64,
        );
    }

    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<Capabilities xmlns="http://www.opengis.net/wmts/1.0" xmlns:ows="http://www.opengis.net/ows/1.1" version="1.0.0">
<ows:ServiceIdentification><ows:Title>Geotrove</ows:Title><ows:ServiceType>OGC WMTS</ows:ServiceType><ows:ServiceTypeVersion>1.0.0</ows:ServiceTypeVersion></ows:ServiceIdentification>
<Contents>
<Layer><ows:Title>{title}</ows:Title><ows:WGS84BoundingBox><ows:LowerCorner>{west} {south}</ows:LowerCorner><ows:UpperCorner>{east} {north}</ows:UpperCorner></ows:WGS84BoundingBox><ows:Identifier>{id}</ows:Identifier><Style isDefault="true"><ows:Identifier>default</ows:Identifier></Style><Format>image/png</Format><TileMatrixSetLink><TileMatrixSet>GoogleMapsCompatible</TileMatrixSet></TileMatrixSetLink><ResourceURL format="image/png" resourceType="tile" template="{template}"/></Layer>
<TileMatrixSet><ows:Identifier>GoogleMapsCompatible</ows:Identifier><ows:SupportedCRS>urn:ogc:def:crs:EPSG::3857</ows:SupportedCRS><WellKnownScaleSet>urn:ogc:def:wkss:OGC:1.0:GoogleMapsCompatible</WellKnownScaleSet>{matrices}</TileMatrixSet>
</Contents>
</Capabilities>
"#,
        title = text(&layer_title(&dataset.title, meta)),
        id = dataset.id,
        template = escape(tiles.as_str()),
    )
}

/// A NetCDF file has more maps than this layer shows, so its title names the one.
fn layer_title(title: &str, meta: &Meta) -> String {
    let first = match meta {
        Meta::Raster(raster) => raster.series.as_ref().and_then(|series| series.variables.first()),
        Meta::Vector(_) => None,
    };
    match first {
        Some(variable) => match variable.times.first().and_then(Option::as_ref) {
            Some(time) => format!("{title} ({}, {time})", variable.title),
            None => format!("{title} ({})", variable.title),
        },
        None => title.to_owned(),
    }
}

/// As the dataset page writes it in `dataset-map.ts`. Without a style the tiles take the file's own range.
fn query(style: Option<&Style>) -> String {
    match style {
        Some(Style::Ramp { min, max, ramp, hidden }) => {
            let ramp = serde_json::to_value(ramp).ok();
            let ramp = ramp.as_ref().and_then(|name| name.as_str()).unwrap_or_default();
            let hidden = hidden.map(|value| format!("&hidden={value}")).unwrap_or_default();
            format!("?min={min}&max={max}&ramp={ramp}{hidden}")
        }
        Some(Style::Classes { classes }) => {
            let classes: Vec<_> = classes
                .iter()
                .map(|class| format!("{}:{}", class.value, class.colour.trim_start_matches('#')))
                .collect();
            format!("?classes={}", classes.join(","))
        }
        Some(Style::Vector { .. } | Style::Series { .. }) | None => String::new(),
    }
}

/// XML cannot hold most control characters, not even written as a number.
fn text(value: &str) -> String {
    let allowed: String = value
        .chars()
        .filter(|&c| matches!(c, '\t' | '\n' | '\r') || (c >= ' ' && !matches!(c, '\u{fffe}' | '\u{ffff}')))
        .collect();

    escape(allowed.as_str()).into_owned()
}
