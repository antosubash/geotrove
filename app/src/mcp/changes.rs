//! The tools that change something. Each asks for the right to write before it looks anything up, because the
//! address `/mcp` lets in every token that may read.

use laravel::axum::body::Body;
use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use laravel::str::Uuid;
use laravel::validation::{ValidatesRequest, invalid};
use rmcp::ErrorData;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::CallToolResult;
use rmcp::schemars::{self, JsonSchema};
use rmcp::{tool, tool_router};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::Geotrove;
use super::tools::{One, finish};
use crate::http::handlers::datasets::NewDataset;
use crate::models::Dataset;
use crate::services::details::{self, Details};
use crate::services::versions;

/// The same for a dataset that is hidden, for one that someone else decides about, and for one that does not exist.
const NOT_CHANGEABLE: &str = "There is no dataset with this id that you may change. You can change a dataset if the \
person you work for owns it and has let AI assistants read it, and nobody else can find or open it, now or from a day \
that is already set. They can change their other datasets in Geotrove.";

const READ_ONLY: &str = "This token may only read. The person you work for can create one for an AI assistant that may \
make changes.";

const UNCONFIRMED: &str = "The person you work for has to confirm their email address in Geotrove first.";

/// How many datasets one token may create in an hour.
const NEW_PER_HOUR: u32 = 30;

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct New {
    /// What people find the dataset by, up to 255 characters.
    title: String,
    /// What others may do with the data, such as `CC BY 4.0`. Ask the person if you do not know.
    licence: String,
    description: Option<String>,
}

/// What is left out stays as it is.
#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Edit {
    /// The `id` of a dataset, as `find_datasets` gives it.
    #[serde(skip_serializing)]
    dataset_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    title: Option<String>,
    /// An empty text removes it.
    #[serde(skip_serializing_if = "Option::is_none")]
    description: Option<String>,
    /// A collection of photos takes only certain licences, and an error names them.
    #[serde(skip_serializing_if = "Option::is_none")]
    licence: Option<String>,
    /// All keywords, also those that stay. An empty list removes them.
    #[serde(skip_serializing_if = "Option::is_none")]
    keywords: Option<Vec<String>>,
    /// All authors, also those that stay. An empty list removes them.
    #[serde(skip_serializing_if = "Option::is_none")]
    authors: Option<Vec<String>>,
    /// The first day that the data is about, such as 2024-05-31. An empty text removes it.
    #[serde(skip_serializing_if = "Option::is_none")]
    covers_from: Option<String>,
    /// The last day that the data is about. An empty text removes it.
    #[serde(skip_serializing_if = "Option::is_none")]
    covers_to: Option<String>,
    /// Where the data comes from, as a web address. An empty text removes it.
    #[serde(skip_serializing_if = "Option::is_none")]
    source_url: Option<String>,
    /// The DOI of the source. An empty text removes it.
    #[serde(skip_serializing_if = "Option::is_none")]
    source_doi: Option<String>,
}

#[tool_router(router = changing, vis = "pub(super)")]
impl Geotrove {
    #[tool(
        title = "Create a dataset",
        description = "Creates an empty dataset for the person you work for. Only they can open it. You cannot read it \
            either until they turn on “AI assistants may read this” on its `page`. Use `prepare_upload` next, to add \
            the file. It cannot create a collection of photos.",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    async fn create_dataset(&self, Parameters(new): Parameters<New>) -> Result<CallToolResult, ErrorData> {
        finish(self.created(new).await, NOT_CHANGEABLE)
    }

    #[tool(
        title = "Prepare an upload",
        description = "Says how to add a file to a dataset. This changes nothing, and no file goes through this server. \
            Give `page` to the person you work for, who can upload the file there. If you can run commands, `command` \
            uploads it with the `geotrove` program. Put the path of the file in place of FILE, and what has changed since the last version in place \
            of NOTE. A file that needs a note is shown to others only once someone releases it.",
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn prepare_upload(&self, Parameters(asked): Parameters<One>) -> Result<CallToolResult, ErrorData> {
        finish(self.prepared(&asked).await, NOT_CHANGEABLE)
    }

    #[tool(
        title = "Edit a dataset",
        description = "Changes the details that you give. Those that you leave out, or give as null, stay as they are. Works at once, and only for a \
            dataset that nobody but its owner can find or open, now or from a day that is already set.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn edit_dataset(&self, Parameters(edit): Parameters<Edit>) -> Result<CallToolResult, ErrorData> {
        finish(self.edited(edit).await, NOT_CHANGEABLE)
    }
}

impl Geotrove {
    fn may_write(&self) -> laravel::Result<()> {
        if !self.may_write {
            return Err(laravel::abort_with(403, READ_ONLY));
        }
        if self.visitor.account().is_none() {
            return Err(laravel::abort_with(403, UNCONFIRMED));
        }

        Ok(())
    }

    async fn created(&self, new: New) -> laravel::Result<CallToolResult> {
        self.may_write()?;
        let form = checked::<NewDataset>(&new).await?;
        let token = self.visitor.token_id().ok_or_else(|| laravel::abort(401))?;
        rate_limit::attempt(&format!("mcp-new:{token}"), Limit::per_hour(NEW_PER_HOUR)).await??;
        let dataset = form.save(&self.visitor).await?;

        Ok(CallToolResult::structured(json!({
            "id": dataset.id,
            "page": page(dataset.id),
        })))
    }

    async fn prepared(&self, asked: &One) -> laravel::Result<CallToolResult> {
        self.may_write()?;
        let dataset = Dataset::filled_or_404(&self.visitor, asked.id()?).await?;
        let note = if versions::needs_note(&dataset).await? {
            " --note \"NOTE\""
        } else {
            ""
        };

        Ok(CallToolResult::structured(json!({
            "page": page(dataset.id),
            "command": format!("geotrove upload FILE --dataset {}{note}", dataset.id),
        })))
    }

    async fn edited(&self, edit: Edit) -> laravel::Result<CallToolResult> {
        self.may_write()?;
        let asked = One {
            dataset_id: edit.dataset_id.clone(),
        };
        // Check access before the details, or wrong ones would answer something else than for a missing dataset.
        let mut dataset = Dataset::edited_or_404(&self.visitor, asked.id()?).await?;
        if serde_json::to_value(&edit)? == json!({}) {
            invalid!(title => "Give at least one detail to change.");
        }
        let form = checked::<Details>(&edit).await?;
        details::save(&self.visitor, &mut dataset, form).await?;

        self.details(asked).await
    }
}

fn page(dataset: Uuid) -> String {
    laravel::url::to(&format!("/datasets/{dataset}"))
}

/// Checks what an assistant sent as the form of the page checks it. Laravel's rules read a request, so this makes one.
async fn checked<T: DeserializeOwned + ValidatesRequest + Send>(sent: &impl Serialize) -> laravel::Result<T> {
    let body = Body::from(serde_json::to_vec(sent)?);
    let request = laravel::axum::http::Request::post("/")
        .header("content-type", "application/json")
        .header("accept", "application/json")
        .body(body)?;
    let mut request = Request::from_http(request);
    request.load_input().await?;
    // Laravel does this with every form, in a middleware that cannot be called here. Lists stay as they are.
    request.transform_input(|input| {
        for value in input.values_mut() {
            if let Some(text) = value.as_str() {
                let text = text.trim();
                *value = if text.is_empty() { Value::Null } else { text.into() };
            }
        }
    });

    Ok(request.validate::<T>().await?)
}
