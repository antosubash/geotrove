//! The tools that answer questions about the values in a dataset.

use geotrove_tables::{Question, RowsAsked, SummaryAsked};
use laravel::validation::InvalidInput;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::CallToolResult;
use rmcp::schemars::{self, JsonSchema};
use rmcp::{ErrorData, tool, tool_router};
use serde::Deserialize;

use super::Geotrove;
use super::tools::{NOT_FOUND, One, finish};
use crate::models::AccessLog;
use crate::services::large_files::LargeFiles;
use crate::services::questions::{self, Questions};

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

#[tool_router(router = question_router, vis = "pub(super)")]
impl Geotrove {
    #[tool(
        title = "Read rows",
        description = "Gives rows of a vector dataset, at most 100, with filters and in the order you ask for. \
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
        description = "Counts the rows of a vector dataset and calculates sums, means, lowest and highest values, for \
            all rows that fit the filters or for groups of them. `fitting` is how many rows fit, and `group_count` how \
            many groups there are, also those that are not given. Each group has the `values` of the columns in \
            `group_by`, its number of `rows`, and its `summaries` in the order you asked for them. Not for rasters or \
            photos.",
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn summarise_rows(&self, Parameters(asked): Parameters<AboutSummary>) -> Result<CallToolResult, ErrorData> {
        finish(self.summary(asked).await, NOT_FOUND)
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
        let dataset = self.dataset(&One { dataset_id }).await?;
        let version = self.version(&dataset).await?;
        let token = self.visitor.token_id().ok_or_else(|| laravel::abort(401))?;
        questions::count(&format!("token:{token}")).await?;
        let files = laravel::resolve::<LargeFiles>().await?;
        let answer = laravel::resolve::<Questions>()
            .await?
            .answer(files, &version, question)
            .await
            .map_err(with_place)?;
        AccessLog::opened(&self.visitor, None, &dataset, Some(version.id)).await?;

        Ok(CallToolResult::structured(answer))
    }
}

/// A question can name many columns, so a refusal says which part it means, as the API does.
fn with_place(error: laravel::Error) -> laravel::Error {
    let Some(invalid) = error.downcast_ref::<InvalidInput>() else {
        return error;
    };
    let messages = invalid.errors().iter();
    let messages: Vec<_> = messages
        .flat_map(|(field, messages)| messages.iter().map(move |message| format!("{field}: {message}")))
        .collect();

    laravel::abort_with(422, messages.join(" "))
}
