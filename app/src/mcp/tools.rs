//! What an assistant can do. `tests/access-tools.json` lists every tool with the right that it needs.

use std::sync::LazyLock;

use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use laravel::rate_limit::{self, Limit, TooManyAttempts};
use laravel::str::Uuid;
use laravel::validation::{InvalidInput, ValidationError};
use rmcp::handler::server::router::tool::ToolRouter;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{CallToolResult, ContentBlock};
use rmcp::schemars::{self, JsonSchema};
use rmcp::{ErrorData, tool, tool_router};
use serde::Deserialize;
use serde_json::{Value, json};

use super::Geotrove;
use crate::models::{AccessLog, Dataset, DatasetKind, DatasetVersion, Kind, Meta};
use crate::services::catalog::{self, Asked};
use crate::services::details::{self, Described};
use crate::services::facts;
use crate::services::large_files::LargeFiles;
use crate::services::series_styles;
use crate::services::styles::{self, Fitted};
use crate::services::tiles::{MapFile, Tiles};
use crate::validation::reasons;

/// Datasets in one answer.
const PER_PAGE: u64 = 20;

/// The same for a dataset that is hidden and for one that does not exist.
pub(super) const NOT_FOUND: &str = "There is no dataset with this id that you may read. If the person you work for \
can open it in Geotrove, its owner has not let AI assistants read it.";

pub(super) static ALL: LazyLock<ToolRouter<Geotrove>> = LazyLock::new(|| {
    Geotrove::tool_router() + Geotrove::question_router() + Geotrove::changing() + Geotrove::presentation_router()
});

// An unknown name is an error, or a misspelled filter would list everything.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Find {
    /// Words that are in the title, the description or the keywords, in any order. Put a phrase in double quotes,
    /// write `or` between two choices, and a minus sign in front of a word to leave out. Whole words only.
    words: Option<String>,
    /// A box that the data touches: west, south, east and north in degrees. West is greater than east for a box
    /// across longitude 180.
    area: Option<[f64; 4]>,
    /// The start of a time, such as 2024-05-31. Finds data that is about at least one day from `from` to `to`, and
    /// either may be left out. Data without a start or an end counts as open on that side.
    from: Option<String>,
    /// The end of that time, such as 2024-06-30.
    to: Option<String>,
    kind: Option<Shape>,
    /// A keyword that the dataset has, written whole. Capitals do not matter.
    keyword: Option<String>,
    /// The licence, written exactly as `find_datasets` gives it.
    licence: Option<String>,
    sort: Option<Order>,
    /// The page of the list, from 1.
    page: Option<u32>,
}

#[derive(Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
enum Shape {
    Raster,
    Vector,
    /// A collection of photos.
    Images,
    /// Rows without places.
    Table,
}

#[derive(Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
enum Order {
    Newest,
    Oldest,
    Title,
}

impl Find {
    /// As the catalog page sends it, so that both check it in one place.
    fn asked(&self) -> Asked {
        Asked {
            q: self.words.clone().unwrap_or_default(),
            bbox: self
                .area
                .map(|area| area.map(|side| side.to_string()).join(","))
                .unwrap_or_default(),
            from: self.from.clone().unwrap_or_default(),
            to: self.to.clone().unwrap_or_default(),
            kind: match self.kind {
                None => "",
                Some(Shape::Raster) => "raster",
                Some(Shape::Vector) => "vector",
                Some(Shape::Images) => "images",
                Some(Shape::Table) => "table",
            }
            .to_owned(),
            keyword: self.keyword.clone().unwrap_or_default(),
            licence: self.licence.clone().unwrap_or_default(),
            sort: match self.sort {
                None => "",
                Some(Order::Newest) => "newest",
                Some(Order::Oldest) => "oldest",
                Some(Order::Title) => "title",
            }
            .to_owned(),
        }
    }
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct One {
    /// The `id` of a dataset, as `find_datasets` or `create_dataset` gives it.
    pub(super) dataset_id: String,
}

impl One {
    /// A text that is no id gets the same answer as an id of nothing.
    pub(super) fn id(&self) -> laravel::Result<Uuid> {
        self.dataset_id.parse().map_err(|_| laravel::abort(404))
    }
}

#[tool_router]
impl Geotrove {
    #[tool(
        title = "Find datasets",
        description = "Finds the datasets that you may read, 20 per page. Without filters it lists all, newest first. With \
            words and no order, the best match comes first. A dataset has to fit every filter that you give. One without a time or \
            an outline is not found by that filter.",
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn find_datasets(&self, Parameters(asked): Parameters<Find>) -> Result<CallToolResult, ErrorData> {
        finish(self.found(asked).await, NOT_FOUND)
    }

    #[tool(
        title = "Describe a dataset",
        description = "Gives the details of one dataset: who made it, its licence, the time and area it covers, and \
            what its file holds, such as the columns of a table or the size of a raster. `typical_range` of a raster \
            leaves out the lowest and highest 2 percent of the first band, so it is not the minimum and maximum. A NetCDF file \
            lists `variables` with their `times`, and each has a `typical_range` of its own, over all of them. \
            `page` and `download` are links for the person you work for, who has to be signed in to open them unless the dataset is public. \
            A collection of photos has neither `file` nor `download`.",
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn get_dataset(&self, Parameters(asked): Parameters<One>) -> Result<CallToolResult, ErrorData> {
        finish(self.details(asked).await, NOT_FOUND)
    }

    #[tool(
        title = "Look at a raster",
        description = "Draws a raster dataset as one picture of 256 by 256 pixels, with north at the top, in the \
            colours that its owner chose. Pixels without data are transparent. The picture is in web mercator, and a \
            raster that is not square has transparent room around it. `picture_bounds` is what the whole picture \
            covers: west, south, east and north in degrees. The picture cannot show a vector dataset, a table or photos.",
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn preview_dataset(&self, Parameters(asked): Parameters<One>) -> Result<CallToolResult, ErrorData> {
        finish(self.picture(asked).await, NOT_FOUND)
    }
}

impl Geotrove {
    async fn found(&self, asked: Find) -> laravel::Result<CallToolResult> {
        let page = asked.page.unwrap_or(1).max(1);
        let filters = asked.asked().filters().map_err(ValidationError::Invalid)?;
        let datasets = catalog::matching(&self.visitor, &filters)
            .with(Dataset::owner)
            .paginate(PER_PAGE)
            .page(u64::from(page))
            .await?;
        let ids: Vec<_> = datasets.items().iter().map(|dataset| dataset.id).collect();
        let shown = catalog::shown(&self.visitor, &ids).await?;
        let rows = datasets.items().iter().map(|dataset| {
            let version = shown.get(&dataset.id);
            let mut row = details::listed(dataset);
            row["kind"] = version.map(|version| version.kind.as_str()).into();
            row["bounds"] = json!(version.and_then(|version| version.bounds));
            row["covers_from"] = json!(dataset.covers_from);
            row["covers_to"] = json!(dataset.covers_to);
            row
        });

        Ok(CallToolResult::structured(json!({
            "total": datasets.total(),
            "page": page,
            "datasets": rows.collect::<Vec<_>>(),
        })))
    }

    pub(super) async fn details(&self, asked: One) -> laravel::Result<CallToolResult> {
        let dataset = self.dataset(&asked).await?;
        let Described { mut shown, version, .. } = details::described(&self.visitor, &dataset).await?;
        let version_id = version.as_ref().map(|version| version.id);
        AccessLog::opened(&self.visitor, None, &dataset, version_id).await?;
        shown["page"] = laravel::url::to(&format!("/datasets/{}", dataset.id)).into();
        // Photos have no such facts, and their archive is never sent.
        if let Some(version) = version.filter(|version| version.kind != Kind::Images) {
            // The rest of the answer helps without the facts.
            let facts = Meta::of(&version).map_err(laravel::report).ok();
            shown["version"]["file"] = facts.as_ref().map(facts::of).into();
            shown["version"]["download"] = laravel::url::to(&format!("/versions/{}/download", version.id)).into();
        }

        Ok(CallToolResult::structured(shown))
    }

    async fn picture(&self, asked: One) -> laravel::Result<CallToolResult> {
        let dataset = self.dataset(&asked).await?;
        if dataset.kind == DatasetKind::Images {
            return Err(laravel::abort_with(
                422,
                "This dataset holds photos. Only rasters have a picture here.",
            ));
        }
        let version = self.version(&dataset).await?;
        let meta = Meta::of(&version)?;
        let Meta::Raster(raster) = &meta else {
            let said = match meta {
                Meta::Table(_) => "This is a table. Only rasters have a picture.",
                _ => "This is a vector dataset. Only rasters have a picture.",
            };
            return Err(laravel::abort_with(422, said));
        };
        let token = self.visitor.token_id().ok_or_else(|| laravel::abort(401))?;
        rate_limit::attempt(&format!("previews:{token}"), Limit::per_minute(30)).await??;

        let tiles = laravel::resolve::<Tiles>().await?;
        let files = laravel::resolve::<LargeFiles>().await?;
        let map = MapFile::first(&version)?;
        let colouring = tiles.colouring(files.clone(), &map).await?;
        let (Fitted { style, .. }, _) = styles::fitted(&version, &meta, Some(colouring)).await;
        let drawn = styles::raster(style.as_ref(), raster);
        let range = colouring.range && drawn.classes.is_empty();
        let Some(drawing) = tiles.preview(files, &map, raster.extent.bounds, drawn.clone()).await? else {
            return Err(laravel::abort_with(422, "This raster has no data to show."));
        };
        AccessLog::opened(&self.visitor, None, &dataset, Some(version.id)).await?;
        let mut shown = json!({
            "picture_bounds": drawing.bounds,
            "colours": if range { json!({ "from": drawn.min, "to": drawn.max }) } else { Value::Null },
            "style": series_styles::first(style.as_ref(), raster),
        });
        // A picture of one map among many means nothing without saying which.
        if let Some(variable) = raster.series.as_ref().and_then(|series| series.variables.first()) {
            shown["variable"] = json!(variable.title);
            shown["level"] = json!(variable.level);
            shown["unit"] = json!(variable.unit);
            shown["time"] = json!(variable.times.first());
        }

        let mut result = CallToolResult::structured(shown);
        result
            .content
            .insert(0, ContentBlock::image(BASE64_STANDARD.encode(drawing.png), "image/png"));

        Ok(result)
    }

    pub(super) async fn dataset(&self, asked: &One) -> laravel::Result<Dataset> {
        Dataset::seen_or_404(&self.visitor, asked.id()?).await
    }

    /// The version whose file the tools read.
    pub(super) async fn version(&self, dataset: &Dataset) -> laravel::Result<DatasetVersion> {
        let version = DatasetVersion::newest_shown(dataset.id)
            .await?
            .ok_or_else(|| laravel::abort_with(409, "This dataset has no file that is ready."))?;

        DatasetVersion::served_to(&self.visitor, version.id).await
    }
}

/// Tells the assistant what went wrong if it can do something about it. Anything else goes to the log only.
pub(super) fn finish(result: laravel::Result<CallToolResult>, not_found: &str) -> Result<CallToolResult, ErrorData> {
    let error = match result {
        Ok(result) => return Ok(result),
        Err(error) => error,
    };
    let message = if let Some(limit) = error.downcast_ref::<TooManyAttempts>() {
        let seconds = limit.retry_after().as_secs().max(1);
        format!("Too many calls of this tool. Try again in {seconds} seconds.")
    } else if error.status() == 404 {
        not_found.to_owned()
    } else if let Some(invalid) = error.downcast_ref::<InvalidInput>() {
        reasons(invalid)
    } else if error.status().is_client_error() {
        error.to_string()
    } else {
        laravel::report(error);
        return Err(ErrorData::internal_error(
            "Something went wrong. Try again later.",
            None,
        ));
    };

    Ok(CallToolResult::error(vec![ContentBlock::text(message)]))
}
