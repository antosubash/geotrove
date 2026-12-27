//! The tools that answer questions about the values in a dataset.

use geotrove_tables::{RowsAsked, SummaryAsked};
use laravel::container::Inject;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::CallToolResult;
use rmcp::schemars::{self, JsonSchema};
use rmcp::{ErrorData, tool, tool_router};
use serde::{Deserialize, Serialize};

use super::Geotrove;
use super::tools::finish;
use crate::models::{AccessLog, Dataset, DatasetVersion};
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
            a text of more than 200 characters is cut off and ends in “…”. Shapes are not given. To count or add up, \
            use `summarise_rows` instead of reading many rows. Not for rasters or photos.",
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn read_rows(&self, Parameters(asked): Parameters<AboutRows>) -> Result<CallToolResult, ErrorData> {
        finish(self.rows(asked).await)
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
        finish(self.summary(asked).await)
    }
}

impl Geotrove {
    async fn rows(&self, asked: AboutRows) -> laravel::Result<CallToolResult> {
        let (dataset, version, questions, files) = self.asked(&asked.dataset_id).await?;
        let answer = questions.rows(files, &version, asked.question).await?;

        self.answered(&dataset, &version, answer).await
    }

    async fn summary(&self, asked: AboutSummary) -> laravel::Result<CallToolResult> {
        let (dataset, version, questions, files) = self.asked(&asked.dataset_id).await?;
        let answer = questions.summary(files, &version, asked.question).await?;

        self.answered(&dataset, &version, answer).await
    }

    /// The version that the question is about, and what answers it.
    async fn asked(
        &self,
        id: &str,
    ) -> laravel::Result<(Dataset, DatasetVersion, Inject<Questions>, Inject<LargeFiles>)> {
        let dataset = self.dataset(id).await?;
        let version = self.version(&dataset).await?;
        let token = self.visitor.token_id().ok_or_else(|| laravel::abort(401))?;
        questions::count(&format!("token:{token}")).await?;

        Ok((dataset, version, laravel::resolve().await?, laravel::resolve().await?))
    }

    async fn answered(
        &self,
        dataset: &Dataset,
        version: &DatasetVersion,
        answer: impl Serialize,
    ) -> laravel::Result<CallToolResult> {
        AccessLog::opened(&self.visitor, None, dataset, Some(version.id)).await?;

        Ok(CallToolResult::structured(serde_json::to_value(answer)?))
    }
}
