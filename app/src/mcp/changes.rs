//! The tools that change something. Each asks for the right to write before it looks anything up, because the
//! address `/mcp` lets in every token that may read.

use laravel::auth::Authorizable;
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
use serde_json::{Map, Value, json};

use super::Geotrove;
use super::tools::{One, finish};
use crate::http::handlers::datasets::NewDataset;
use crate::http::handlers::grants::NewGrant;
use crate::models::{Dataset, DatasetKind, DatasetVersion};
use crate::policies::{DatasetPolicy, SeenBy};
use crate::services::details::{self, Details, Settled};
use crate::services::proposals::{self, Change, State};
use crate::services::{openness, versions};

/// The same for a dataset that is hidden, for one that someone else decides about, and for one that does not exist.
const NOT_CHANGEABLE: &str = "There is no dataset with this id that you may change. You can change a dataset if the \
person you work for owns it and has let AI assistants read it. They can change their other datasets in Geotrove.";

/// Also for a version of a dataset that the assistant may not change.
const NO_VERSION: &str = "There is no version with this id that you may release. The person you work for has to own the \
dataset and to let AI assistants read it.";

/// The page of a proposal lists files, and cannot say which photos would open.
fn no_photos(dataset: &Dataset) -> laravel::Result<()> {
    if dataset.kind == DatasetKind::Images {
        return Err(laravel::abort_with(
            409,
            "Only its owner can open a collection of photos to others or change its licence, on its page.",
        ));
    }

    Ok(())
}

/// Says no more, because an assistant is not told about a file that waits for its release.
const NOTHING_TO_OPEN: &str = "This dataset has no file that could be made public now. A file may still be converting, wait \
for its release or be withdrawn. The person you work for sees that on its page.";

const NO_PROPOSAL: &str = "There is no proposal with this id that you made. If it was to delete a dataset, this may mean \
that the dataset is gone.";

/// So that an assistant does not say that something is done.
const NEXT: &str = "Nothing has changed yet. Ask the person you work for to open `page` and to decide there. They have \
one day.";

const READ_ONLY: &str = "This token may only read. The person you work for can create one for an AI assistant that may \
make changes.";

const UNCONFIRMED: &str = "The person you work for has to confirm their email address in Geotrove first.";

/// How many datasets one token may create, and changes it may propose, in an hour.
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
    /// Only the owner can change the licence of a collection of photos, on its page.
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

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Share {
    /// The `id` of a dataset, as `find_datasets` gives it.
    #[serde(skip_serializing)]
    dataset_id: String,
    /// The email address of one person.
    email: String,
    /// When their access ends, such as 2027-01-31T23:59:59Z. Without it, access has no end.
    #[serde(skip_serializing_if = "Option::is_none")]
    expires_at: Option<String>,
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct StopSharing {
    /// The `id` of a dataset, as `find_datasets` gives it.
    #[serde(skip_serializing)]
    dataset_id: String,
    /// The email address of one person.
    email: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Uploaded {
    /// The id of a version, as `geotrove upload` prints it.
    version_id: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Made {
    /// The `proposal_id` that a tool gave you.
    proposal_id: String,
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
            uploads it with the `geotrove` program. It is missing if others could see the file before the person you \
            work for releases it: then only the person can upload. Put the path of the file in place of FILE, and what \
            has changed since the last version in place of NOTE. A file that needs a note is shown to others only once \
            it is released, for which there is `release_version`.",
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn prepare_upload(&self, Parameters(asked): Parameters<One>) -> Result<CallToolResult, ErrorData> {
        finish(self.prepared(&asked).await, NOT_CHANGEABLE)
    }

    #[tool(
        title = "Edit a dataset",
        description = "Changes the details that you give. Those that you leave out, or give as null, stay as they are. Works \
            at once if nobody but the person you work for can find or open the dataset, now or from a day that is already \
            set, and then gives the new details. Otherwise it only proposes the change, and gives a `proposal_id`.",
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

    #[tool(
        title = "Propose to share a dataset",
        description = "Proposes to let one person see a dataset, or to change when their access ends. Someone \
            who may edit it can then only see it. Someone without an account is invited by email. Nothing happens until \
            the person you work for confirms it.",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn share_dataset(&self, Parameters(share): Parameters<Share>) -> Result<CallToolResult, ErrorData> {
        finish(self.shared(share).await, NOT_CHANGEABLE)
    }

    #[tool(
        title = "Propose to stop sharing a dataset",
        description = "Proposes that one person can no longer open a dataset, or accept an invitation to it. You are not \
            told whether they can now. Nothing happens until the person you work for confirms it.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn stop_sharing_dataset(
        &self,
        Parameters(stop): Parameters<StopSharing>,
    ) -> Result<CallToolResult, ErrorData> {
        finish(self.not_shared(stop).await, NOT_CHANGEABLE)
    }

    #[tool(
        title = "Release a version",
        description = "Shows a file that was uploaded to everyone who can open its dataset. A corrected file needs \
            this, and so does a first one that you uploaded if others could open the dataset before it was ready. It \
            works at once if nobody but the person you work for can find or open the dataset, now or from a day that is \
            already set, and then gives the version. Otherwise it only proposes it, and gives a `proposal_id`.",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn release_version(&self, Parameters(asked): Parameters<Uploaded>) -> Result<CallToolResult, ErrorData> {
        finish(self.released(&asked).await, NO_VERSION)
    }

    #[tool(
        title = "Propose to make a dataset public",
        description = "Proposes to let everyone find, open and download a dataset, also people without an account. \
            Nothing happens until the person you work for confirms it. Its details and all released files open with \
            it, so check first that they hold nothing private. To open it to fewer people or on a later day, the person \
            uses its page.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn publish_dataset(&self, Parameters(asked): Parameters<One>) -> Result<CallToolResult, ErrorData> {
        finish(self.published(&asked).await, NOT_CHANGEABLE)
    }

    #[tool(
        title = "Propose to delete a dataset",
        description = "Proposes to delete a dataset with all its files, for good. Nothing happens until the person you \
            work for confirms it.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn delete_dataset(&self, Parameters(asked): Parameters<One>) -> Result<CallToolResult, ErrorData> {
        finish(self.deleted(&asked).await, NOT_CHANGEABLE)
    }

    #[tool(
        title = "Look up a proposal",
        description = "Says what became of a change that you proposed: `waiting`, `confirmed`, `declined` or `expired`.",
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn check_proposal(&self, Parameters(made): Parameters<Made>) -> Result<CallToolResult, ErrorData> {
        finish(self.checked_proposal(&made).await, NO_PROPOSAL)
    }
}

impl Geotrove {
    pub(super) fn may_write(&self) -> laravel::Result<()> {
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
        let form = checked::<NewDataset>(cleaned(&new)?).await?;
        self.count().await?;
        let dataset = form.save(&self.visitor).await?;

        Ok(CallToolResult::structured(json!({
            "id": dataset.id,
            "page": page(dataset.id),
        })))
    }

    async fn prepared(&self, asked: &One) -> laravel::Result<CallToolResult> {
        self.may_write()?;
        let id = asked.id()?;
        let dataset = match Dataset::filled_or_404(&self.visitor, id).await {
            Ok(dataset) => dataset,
            Err(error) if error.status() == 404 => {
                // Someone else may edit this one, and would see the file at once.
                Dataset::proposable_or_404(&self.visitor, id).await?;
                return Ok(CallToolResult::structured(json!({ "page": page(id) })));
            }
            Err(error) => return Err(error),
        };
        let command = format!("geotrove upload FILE --dataset {id}");
        let answer = if versions::needs_note(&dataset).await? {
            json!({ "page": page(id), "command": format!("{command} --note \"NOTE\"") })
        } else if dataset.is_open_to_others().await? {
            // An agent that runs commands could use the person's own login, and a first file from a person does not
            // wait for a release. So only the page.
            json!({ "page": page(id) })
        } else {
            json!({ "page": page(id), "command": command })
        };

        Ok(CallToolResult::structured(answer))
    }

    async fn edited(&self, edit: Edit) -> laravel::Result<CallToolResult> {
        self.may_write()?;
        let asked = One {
            dataset_id: edit.dataset_id.clone(),
        };
        // Check access before the details, or wrong ones would answer something else than for a missing dataset.
        let mut dataset = self.proposable(&asked.dataset_id).await?;
        let details = cleaned(&edit)?;
        if details == json!({}) {
            invalid!(title => "Give at least one detail to change.");
        }
        let form = checked::<Details>(details.clone()).await?;
        let new = Settled::after(&dataset, &form);
        if new.changes_licence_of_photos(&dataset) {
            no_photos(&dataset)?;
        }
        if self.visitor.can(DatasetPolicy::edit, &dataset).await? {
            details::save(&self.visitor, &mut dataset, form).await?;
            return self.details(asked).await;
        }
        new.check(&dataset, &form)?;
        if new == Settled::of(&dataset) {
            invalid!(title => "The dataset has these details already.");
        }

        self.propose(&dataset, &Change::Edit { details }).await
    }

    async fn shared(&self, share: Share) -> laravel::Result<CallToolResult> {
        self.may_write()?;
        let dataset = self.proposable(&share.dataset_id).await?;
        let form = checked::<NewGrant>(cleaned(&share)?).await?;
        let owner = self.visitor.account().ok_or_else(|| laravel::abort(404))?;
        form.check(owner, dataset.kind)?;
        no_photos(&dataset)?;
        let change = Change::Share {
            email: named(form.email)?,
            expires_at: form.expires_at,
        };

        self.propose(&dataset, &change).await
    }

    async fn not_shared(&self, stop: StopSharing) -> laravel::Result<CallToolResult> {
        self.may_write()?;
        let dataset = self.proposable(&stop.dataset_id).await?;
        // Whether that person has access is not said here. The page tells the owner.
        let form = checked::<NewGrant>(cleaned(&stop)?).await?;
        let change = Change::StopSharing {
            email: named(form.email)?,
        };

        self.propose(&dataset, &change).await
    }

    async fn released(&self, asked: &Uploaded) -> laravel::Result<CallToolResult> {
        self.may_write()?;
        let id = asked.version_id.parse().map_err(|_| laravel::abort(404))?;
        let version = DatasetVersion::proposable_or_404(&self.visitor, id).await?;
        if let Some(reason) = versions::unreleasable(&version) {
            return Err(laravel::abort_with(409, reason));
        }
        if version.released_at.is_some() {
            return Ok(CallToolResult::structured(version.described()));
        }
        let dataset = self.proposable(&version.dataset_id.to_string()).await?;
        if self.visitor.can(DatasetPolicy::edit, &dataset).await? {
            let released = versions::release(&self.visitor, &version).await?;
            return Ok(CallToolResult::structured(released.described()));
        }

        self.propose(&dataset, &Change::Release { version_id: version.id })
            .await
    }

    async fn published(&self, asked: &One) -> laravel::Result<CallToolResult> {
        self.may_write()?;
        let dataset = self.proposable(&asked.dataset_id).await?;
        if dataset.seen_by().await? == SeenBy::Everyone {
            return Ok(CallToolResult::structured(
                json!({ "public": true, "page": page(dataset.id) }),
            ));
        }
        no_photos(&dataset)?;
        // What else could be in the way, such as its project, only the page tells the owner.
        if openness::opening(&dataset).await?.blocked.is_some() {
            return Err(laravel::abort_with(409, NOTHING_TO_OPEN));
        }

        self.propose(&dataset, &Change::Publish).await
    }

    async fn deleted(&self, asked: &One) -> laravel::Result<CallToolResult> {
        self.may_write()?;
        let dataset = self.proposable(&asked.dataset_id).await?;

        self.propose(&dataset, &Change::Delete).await
    }

    async fn checked_proposal(&self, made: &Made) -> laravel::Result<CallToolResult> {
        let id: Uuid = made.proposal_id.parse().map_err(|_| laravel::abort(404))?;
        let state = proposals::state(&self.visitor, id).await?;

        Ok(CallToolResult::structured(json!({ "state": state })))
    }

    async fn proposable(&self, dataset_id: &str) -> laravel::Result<Dataset> {
        let id = dataset_id.parse().map_err(|_| laravel::abort(404))?;

        Dataset::proposable_or_404(&self.visitor, id).await
    }

    async fn propose(&self, dataset: &Dataset, change: &Change) -> laravel::Result<CallToolResult> {
        self.count().await?;
        let proposal = proposals::propose(&self.visitor, dataset, change).await?;

        Ok(CallToolResult::structured(json!({
            "proposal_id": proposal.id,
            "state": State::Waiting,
            "page": laravel::url::to(&format!("/proposals/{}", proposal.id)),
            "next": NEXT,
        })))
    }

    pub(super) async fn count(&self) -> laravel::Result<()> {
        let token = self.visitor.token_id().ok_or_else(|| laravel::abort(401))?;
        rate_limit::attempt(&format!("mcp-new:{token}"), Limit::per_hour(NEW_PER_HOUR)).await??;

        Ok(())
    }
}

/// The rules of the form ask for an address or a group, and an assistant can only give an address.
fn named(email: Option<String>) -> laravel::Result<String> {
    email.ok_or_else(|| laravel::abort(422))
}

fn page(dataset: Uuid) -> String {
    laravel::url::to(&format!("/datasets/{dataset}"))
}

/// What an assistant sent, trimmed as Laravel does it with every form, in a middleware that cannot be called here. An
/// empty text becomes `null`. Lists stay as they are.
fn cleaned(sent: &impl Serialize) -> laravel::Result<Value> {
    let mut sent = serde_json::to_value(sent)?;
    for value in sent.as_object_mut().into_iter().flat_map(Map::values_mut) {
        if let Some(text) = value.as_str() {
            let text = text.trim();
            *value = if text.is_empty() { Value::Null } else { text.into() };
        }
    }

    Ok(sent)
}

/// Checks it as the form of the page checks it. Laravel's rules read a request, so this makes one.
async fn checked<T: DeserializeOwned + ValidatesRequest + Send>(sent: Value) -> laravel::Result<T> {
    let request = laravel::axum::http::Request::post("/")
        .header("content-type", "application/json")
        .header("accept", "application/json")
        .body(Body::from(sent.to_string()))?;
    let mut request = Request::from_http(request);
    request.load_input().await?;

    Ok(request.validate::<T>().await?)
}
