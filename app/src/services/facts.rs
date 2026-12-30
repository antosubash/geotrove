//! What a file holds, as the dataset page and the MCP tool `get_dataset` tell it.

use laravel::str::Str;
use serde_json::{Value, json};

use crate::models::Meta;
use crate::models::meta::{Column, Layer, RasterMeta, TableLayer, Variable};

/// The most layers in one answer, and the most columns of a layer. A file may have thousands.
const LAYERS: usize = 50;
const COLUMNS: usize = 100;
/// The most variables in one answer. There are at most 1000 time steps in all of them together.
const VARIABLES: usize = 100;
/// The most characters of a name or a coordinate system from the file. Without a code, the system is a long text that
/// starts with its name.
const TEXT: usize = 200;

pub fn of(meta: &Meta) -> Value {
    let mut facts = match meta {
        Meta::Raster(raster) => of_raster(raster),
        Meta::Vector(vector) => json!({
            "layer_count": vector.layers.len(),
            "layers": vector.layers.iter().take(LAYERS).map(of_layer).collect::<Vec<_>>(),
        }),
        Meta::Table(table) => json!({
            "layer_count": table.layers.len(),
            "layers": table.layers.iter().take(LAYERS).map(of_table).collect::<Vec<_>>(),
        }),
    };
    if let Some(extent) = meta.extent() {
        facts["bounds"] = json!(extent.bounds);
    }

    facts
}

fn of_raster(raster: &RasterMeta) -> Value {
    let source = &raster.source;
    let mut facts = json!({
        "crs": source.crs.limit(TEXT),
        "crs_name": crs_name(&source.crs),
        "width": source.width,
        "height": source.height,
        "pixel_size": source.pixel_size,
        "bands": source.bands,
        // Of the first band, between the 2nd and the 98th percentile.
        "typical_range": [raster.min, raster.max],
    });
    if let Some(series) = &raster.series {
        // Each variable has a range of its own.
        if let Some(facts) = facts.as_object_mut() {
            facts.remove("typical_range");
        }
        facts["variable_count"] = json!(series.variables.len());
        // In the order of their numbers, which a question about one map names.
        facts["variables"] = series.variables.iter().take(VARIABLES).map(of_variable).collect();
    }

    facts
}

fn of_variable(variable: &Variable) -> Value {
    let text = |text: &String| text.limit(TEXT);
    json!({
        "name": text(&variable.name),
        "title": text(&variable.title),
        "unit": variable.unit.as_ref().map(text),
        "level": variable.level.as_ref().map(text),
        "typical_range": [variable.min, variable.max],
        "times": variable.times.iter().map(|time| time.as_ref().map(text)).collect::<Vec<_>>(),
    })
}

fn of_layer(layer: &Layer) -> Value {
    let source = &layer.source;
    json!({
        "name": layer.name.limit(TEXT),
        "geometry": layer.geometry,
        "crs": source.crs.limit(TEXT),
        "crs_name": crs_name(&source.crs),
        "rows": source.rows,
        "coordinates": layer.coordinates.as_ref().map(|names| names.each_ref().map(|name| name.limit(TEXT))),
        "column_count": source.columns.len(),
        "columns": of_columns(&source.columns),
    })
}

fn of_table(layer: &TableLayer) -> Value {
    let source = &layer.source;
    json!({
        "name": layer.name.limit(TEXT),
        "rows": source.rows,
        "column_count": source.columns.len(),
        "columns": of_columns(&source.columns),
    })
}

fn of_columns(columns: &[Column]) -> Vec<Value> {
    columns
        .iter()
        .take(COLUMNS)
        .map(|column| json!({ "name": column.name.limit(TEXT), "type": column.kind.limit(TEXT) }))
        .collect()
}

/// What people call a coordinate system. The converter gives a code such as `EPSG:3035`, or the whole definition
/// when there is none: as WKT, or as PROJJSON for GeoParquet.
pub fn crs_name(crs: &str) -> String {
    let name = if crs.starts_with('{') {
        // The keys come in any order, and many things inside have names of their own.
        serde_json::from_str::<Value>(crs).ok().and_then(|system| {
            // A system bound to another, to say how to get there, is named by the one that is bound.
            let system = system.get("source_crs").unwrap_or(&system);
            system.get("name")?.as_str().map(str::to_owned)
        })
    } else if crs.contains('[') {
        // In WKT the first quoted text is the name of the system, also of one that is bound.
        crs.split('"').nth(1).map(str::to_owned)
    } else {
        Some(crs.to_owned())
    };

    name.filter(|name| !name.is_empty())
        .map_or_else(|| "Unnamed".to_owned(), |name| name.limit(TEXT))
}

#[cfg(test)]
mod tests {
    use super::crs_name;

    #[test]
    fn a_coordinate_system_is_called_by_its_code_or_its_own_name() {
        assert_eq!(crs_name("EPSG:3035"), "EPSG:3035");
        assert_eq!(crs_name(r#"PROJCRS["Vienna grid",BASEGEOGCRS["MGI"]]"#), "Vienna grid");
        assert_eq!(
            crs_name("BOUNDCRS[\n  SOURCECRS[\n    PROJCRS[\"Vienna grid\",BASEGEOGCRS[\"MGI\"]]]]"),
            "Vienna grid"
        );
        // Keys sorted, as the converter writes them, with other names before the one of the system.
        let projected = r#"{"base_crs":{"name":"MGI"},"coordinate_system":{"axis":[{"name":"Easting"}]},"name":"Vienna grid","type":"ProjectedCRS"}"#;
        assert_eq!(crs_name(projected), "Vienna grid");
        let bound = r#"{"source_crs":{"name":"Vienna grid"},"target_crs":{"name":"WGS 84"},"type":"BoundCRS"}"#;
        assert_eq!(crs_name(bound), "Vienna grid");
        assert_eq!(crs_name(r#"{"type":"GeographicCRS"}"#), "Unnamed");
    }
}
