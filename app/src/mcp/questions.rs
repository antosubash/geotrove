//! The tools that answer questions about the values in a dataset.

use geotrove_tables::{Question, RowsAsked, SummaryAsked};
use laravel::container::Inject;
use laravel::validation::InvalidInput;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::CallToolResult;
use rmcp::schemars::{self, JsonSchema};
use rmcp::{ErrorData, tool, tool_router};
use serde::Deserialize;
use serde_json::Value;

use super::Geotrove;
use super::tools::{NOT_FOUND, One, finish};
use crate::models::meta::MapAt;
use crate::models::{AccessLog, DatasetVersion, Meta};
use crate::services::large_files::LargeFiles;
use crate::services::places::Person;
use crate::services::questions::{self, Questions};
use crate::services::tiles::Place;

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct AboutRows {
    /// The `id` of a dataset, as `find_datasets` gives it.
    dataset_id: String,
    #[serde(default)]
    question: RowsAsked,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct AboutSummary {
    /// The `id` of a dataset, as `find_datasets` gives it.
    dataset_id: String,
    #[serde(default)]
    question: SummaryAsked,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct AboutPlace {
    /// The `id` of a dataset, as `find_datasets` gives it.
    dataset_id: String,
    place: Place,
    /// For a file with several maps: the number of the variable, as `get_dataset` lists them, from 0.
    #[serde(default)]
    variable: usize,
    /// The number of the time step within that variable, from 0.
    #[serde(default)]
    step: usize,
}

#[tool_router(router = question_router, vis = "pub(super)")]
impl Geotrove {
    #[tool(
        title = "Read rows",
        description = "Gives rows of a vector dataset or a table, at most 100, with filters and in the order you ask for. \
            `get_dataset` lists the layers and columns of the file. `fitting` is how many rows fit the filters, also \
            those that are not given. Each row has its values in the order of `columns`. An empty value is null, and \
            a text of more than 200 characters is cut off and ends in “…”. `skip` reads on after an earlier answer. Shapes are not given. To count or add up, \
            use `summarise_rows` instead of reading many rows. Not for rasters or photos.",
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn read_rows(&self, Parameters(asked): Parameters<AboutRows>) -> Result<CallToolResult, ErrorData> {
        finish(self.rows(asked).await, NOT_FOUND)
    }

    #[tool(
        title = "Summarise rows",
        description = "Counts the rows of a vector dataset or a table and calculates sums, means, lowest and highest values, for \
            all rows that fit the filters or for groups of them. `fitting` is how many rows fit, and `group_count` how \
            many groups there are, also those that are not given. Each group has the `values` of the columns in \
            `group_by`, its number of `rows`, and its `summaries` in the order you asked for them. For a course over time, \
            group by a date with the `step` `day`, `month` or `year`, and set `in_order`. A table with a column for each year or the like \
            is asked with `across` instead, which gives one group for each of those columns. Not for rasters or photos.",
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn summarise_rows(&self, Parameters(asked): Parameters<AboutSummary>) -> Result<CallToolResult, ErrorData> {
        finish(self.summary(asked).await, NOT_FOUND)
    }

    #[tool(
        title = "Read values",
        description = "Gives the value of each band of a raster dataset at one place, except for an alpha band, which only \
            says where data is. `inside` is false outside the \
            raster, and a value is null where there is no data. The values are those of the map, which may lie up to \
            a pixel beside those of the file. Of a file with more than four `bands`, only those that the map draws \
            are given: the first, or the first three if they are colours. A NetCDF file has a map for each variable and \
            time step: name one with `variable` and `step`, or the first is read, and the answer says which it was, \
            with its time and unit. Not for vector data, tables or photos.",
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn read_values(&self, Parameters(asked): Parameters<AboutPlace>) -> Result<CallToolResult, ErrorData> {
        finish(self.values(asked).await, NOT_FOUND)
    }
}

impl Geotrove {
    async fn rows(&self, asked: AboutRows) -> laravel::Result<CallToolResult> {
        self.answer(asked.dataset_id, Question::Rows(asked.question)).await
    }

    async fn summary(&self, asked: AboutSummary) -> laravel::Result<CallToolResult> {
        self.answer(asked.dataset_id, Question::Summary(asked.question)).await
    }

    async fn answer(&self, dataset_id: String, question: Question) -> laravel::Result<CallToolResult> {
        // Guests get no answer here, so there is no network.
        let person = Person::of(&self.visitor, "");
        self.answered(dataset_id, async |files, version| {
            let questions = laravel::resolve::<Questions>().await?;
            questions.answer(files, version, Some(&person), question).await
        })
        .await
    }

    async fn values(&self, asked: AboutPlace) -> laravel::Result<CallToolResult> {
        let at = MapAt {
            variable: asked.variable,
            step: asked.step,
        };
        self.answered(asked.dataset_id, async |files, version| {
            // The answer to 404 here would say that the dataset does not exist.
            if let Meta::Raster(raster) = Meta::of(version)?
                && raster.map_name(at).is_none()
            {
                return Err(laravel::abort_with(
                    422,
                    "This dataset has no such map. `get_dataset` lists the variables and their times.",
                ));
            }
            questions::values(files, version, asked.place, at).await
        })
        .await
    }

    /// Asks once access is checked and the question counted. Then the owner can see that someone read the data.
    async fn answered(
        &self,
        dataset_id: String,
        ask: impl AsyncFnOnce(Inject<LargeFiles>, &DatasetVersion) -> laravel::Result<Value>,
    ) -> laravel::Result<CallToolResult> {
        let dataset = self.dataset(&One { dataset_id }).await?;
        let version = self.version(&dataset).await?;
        let token = self.visitor.token_id().ok_or_else(|| laravel::abort(401))?;
        questions::count(&format!("token:{token}")).await?;
        let files = laravel::resolve::<LargeFiles>().await?;
        let answer = ask(files, &version).await.map_err(with_place)?;
        AccessLog::opened(&self.visitor, None, &dataset, Some(version.id)).await?;

        Ok(CallToolResult::structured(answer))
    }
}

/// A question can name many columns, so a refusal says which part it means, as the API does.
pub(super) fn with_place(error: laravel::Error) -> laravel::Error {
    let Some(invalid) = error.downcast_ref::<InvalidInput>() else {
        return error;
    };
    let messages = invalid.errors().iter();
    let messages: Vec<_> = messages
        .flat_map(|(field, messages)| messages.iter().map(move |message| format!("{field}: {message}")))
        .collect();

    laravel::abort_with(422, messages.join(" "))
}
