//! What a file holds, as `get_dataset` tells it.

use serde_json::{Value, json};

use crate::models::Meta;
use crate::models::meta::{Layer, RasterMeta};

/// The most layers in one answer, and the most columns of a layer. A file may have thousands.
const LAYERS: usize = 50;
const COLUMNS: usize = 100;

pub fn of(meta: &Meta) -> Value {
    let mut facts = match meta {
        Meta::Raster(raster) => of_raster(raster),
        Meta::Vector(vector) => json!({
            "layer_count": vector.layers.len(),
            "layers": vector.layers.iter().take(LAYERS).map(of_layer).collect::<Vec<_>>(),
        }),
    };
    facts["bounds"] = json!(meta.extent().bounds);

    facts
}

fn of_raster(raster: &RasterMeta) -> Value {
    let source = &raster.source;
    json!({
        "crs": source.crs,
        "width": source.width,
        "height": source.height,
        "pixel_size": source.pixel_size,
        "bands": source.bands,
        // Of the first band, between the 2nd and the 98th percentile.
        "typical_range": [raster.min, raster.max],
    })
}

fn of_layer(layer: &Layer) -> Value {
    let source = &layer.source;
    json!({
        "name": layer.name,
        "geometry": layer.geometry,
        "crs": source.crs,
        "rows": source.rows,
        "column_count": source.columns.len(),
        "columns": source.columns.iter().take(COLUMNS).map(|column| json!({
            "name": column.name,
            "type": column.kind,
        })).collect::<Vec<_>>(),
    })
}
