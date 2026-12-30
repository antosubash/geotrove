//! How far the owner of a dataset opens it to its project and to everyone.

use std::collections::BTreeSet;

use laravel::db::{self, Condition};
use laravel::lang;
use laravel::model::update;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::validation::{Sometimes, invalid};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::models::{
    AgreedAccess, Dataset, DatasetKind, DatasetVersion, Image, ImageState, Kind, Meta, Project, ProjectAccess, Status,
};
use crate::policies::Visitor;
use crate::services::access_requests;
use crate::services::imports;
use crate::services::reviews::{self, Wanted};
use crate::services::sizes::readable_size;
use crate::validation::Storable;

#[laravel::input]
#[validate(anyone)]
pub struct Wish {
    /// The project that the dataset should be in, or empty for none. Left out, it stays where it is, also in a project
    /// that its owner cannot open any more.
    project: Sometimes<Option<Uuid>>,
    /// Empty or left out, the dataset is held back.
    agreed_access: Option<AgreedAccess>,
    /// The moment from which everyone may see it. Empty or left out, there is none, also if there was one before.
    public_from: Option<Timestamp>,
    /// Whether everyone may find it and ask for access. Left out, they may not. A public dataset needs no asking.
    #[serde(default)]
    on_request: bool,
    /// What people have to accept who ask for access. Left out, it stays as it is.
    #[validate(max_length(5000), Storable)]
    terms: Sometimes<Option<String>>,
    /// Opening it to all staff or to everyone, now or on a date, needs these two: the versions that the owner was shown,
    /// and that they agree to open them.
    #[serde(default)]
    versions: BTreeSet<Uuid>,
    #[serde(default)]
    confirmed: bool,
    /// While someone has to review what goes to everyone: the owner sends it to them. It is done once they approve.
    #[serde(default)]
    review: bool,
    /// What the reviewers should know.
    #[validate(max_length(1000), Storable)]
    review_note: Option<String>,
}

/// What the owner of a dataset lets others do, as it waits for a review.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Agreement {
    pub project_id: Option<Uuid>,
    agreed_access: Option<AgreedAccess>,
    public_from: Option<Timestamp>,
    on_request: bool,
    terms: Option<String>,
    /// Those that the owner was shown.
    versions: BTreeSet<Uuid>,
}

impl Agreement {
    /// What the owner wants, for whoever decides about it, and for the owner. The name of the project is left out,
    /// because not everyone who decides may open it.
    pub async fn shown(&self) -> laravel::Result<Value> {
        let project = match self.project_id {
            Some(id) => Project::find(id).await?,
            None => None,
        };

        Ok(json!({
            "kind": "open",
            "is_public": self.agreed_access == Some(AgreedAccess::Public),
            "public_from": self.public_from,
            "on_request": self.on_request,
            // Everyone reads them who can ask.
            "terms": self.terms.as_ref().filter(|_| self.on_request),
            "waits_for_project": project.is_some_and(|project| project.access != ProjectAccess::Public),
        }))
    }

    fn into_wish(self) -> Wish {
        Wish {
            project: Sometimes::Present(self.project_id),
            agreed_access: self.agreed_access,
            public_from: self.public_from,
            on_request: self.on_request,
            terms: Sometimes::Present(self.terms),
            versions: self.versions,
            confirmed: true,
            review: false,
            review_note: None,
        }
    }
}

impl Wish {
    /// Opens the dataset as far as it can, in the project where it is now.
    pub fn for_everyone(dataset: &Dataset, opening: &Opening, confirmed: bool) -> Self {
        Self {
            project: Sometimes::Present(dataset.project_id),
            agreed_access: Some(AgreedAccess::Public),
            public_from: None,
            on_request: false,
            terms: Sometimes::Missing,
            versions: opening.versions.iter().map(|version| version.id).collect(),
            confirmed,
            review: false,
            review_note: None,
        }
    }
}

/// What everyone would get if the dataset were public, and all staff if it were open to them.
#[derive(Serialize)]
pub struct Opening {
    /// Why it cannot be opened that far now.
    pub blocked: Option<String>,
    /// Why it can be opened to staff, but not to everyone.
    pub blocked_for_everyone: Option<String>,
    /// Why the list cannot say what is in every file. Nobody else may be let in then either.
    #[serde(skip)]
    pub unlisted: Option<String>,
    pub versions: Vec<OpenVersion>,
    /// For a collection, which has no files to list.
    pub photos: Option<OpenPhotos>,
}

/// How many photos of a collection others would get.
#[derive(Serialize)]
pub struct OpenPhotos {
    /// All staff and the members of its project.
    named: u64,
    /// Everyone, which depends on the licence.
    everyone: u64,
    /// The same two, of those that nobody has checked yet. They open as soon as someone has.
    unchecked: u64,
    unchecked_for_everyone: u64,
}

#[derive(Serialize)]
pub struct OpenVersion {
    id: Uuid,
    number: i32,
    name: String,
    size: String,
    change_note: Option<String>,
    /// An AI assistant sent at least a part of the file.
    from_assistant: bool,
    /// Others get it only once its owner makes it available again, which then asks nothing.
    withdrawn: bool,
    /// It is not known what is in the file.
    pub unread: bool,
    /// Whether others also get a map of it.
    has_map: bool,
    /// Of a vector file, with every column. Empty for a raster.
    layers: Vec<OpenLayer>,
    /// Of a NetCDF file, also those that no map shows.
    variables: Vec<String>,
    attachments: Vec<OpenAttachment>,
}

#[derive(Serialize)]
struct OpenLayer {
    name: String,
    columns: Vec<String>,
}

#[derive(Serialize)]
struct OpenAttachment {
    name: String,
    size: String,
}

/// Lists every file that would open, also of older versions: whoever sees a dataset can download them all. A version
/// that waits for its release does not open: releasing it is a step of its own.
pub async fn opening(dataset: &Dataset) -> laravel::Result<Opening> {
    if dataset.kind == DatasetKind::Images {
        return opening_of_photos(dataset).await;
    }
    let all = DatasetVersion::query()
        .filter(DatasetVersion::dataset_id.eq(dataset.id) & DatasetVersion::status.ne(Status::Failed))
        .order_by(DatasetVersion::number.desc())
        .get()
        .await?;
    let (released, others): (Vec<_>, Vec<_>) = all.iter().partition(|version| version.released_at.is_some());
    // The first file opens by itself once it is ready, and nobody would have seen what is in it.
    let is_expecting = released.is_empty() && others.iter().any(|version| version.status != Status::Ready);
    let is_withdrawn = released.first().is_some_and(|newest| newest.withdrawn_at.is_some());

    let mut versions = Vec::new();
    for version in released {
        versions.push(contents(version).await?);
    }
    let unread = versions.iter().any(|version| version.unread);

    let unlisted = if is_expecting {
        Some(lang::get!(
            "A file is still on its way. Wait until it is ready, so that you can see what is in it first."
        ))
    } else if unread {
        Some(unread_reason())
    } else {
        None
    };
    let blocked = if unlisted.is_some() {
        unlisted.clone()
    } else if is_withdrawn {
        Some(lang::get!(
            "You have withdrawn the file. Make it available again first."
        ))
    } else if versions.is_empty() && !others.is_empty() {
        Some(lang::get!("The file waits for its release. Release it first."))
    } else if versions.is_empty() {
        Some(lang::get!("There is no file yet that others could see."))
    } else {
        None
    };

    Ok(Opening {
        blocked,
        blocked_for_everyone: None,
        unlisted,
        versions,
        photos: None,
    })
}

async fn opening_of_photos(dataset: &Dataset) -> laravel::Result<Opening> {
    let count = async |photos: Condition| {
        Image::query()
            .filter(Image::dataset_id.eq(dataset.id) & photos)
            .count()
            .await
    };
    let unchecked = || Image::state.is_in([ImageState::Waiting, ImageState::Cleaned]) & Image::opens_once_checked();
    let photos = OpenPhotos {
        named: count(Image::open_to_named()).await?,
        everyone: count(Image::open_to_everyone()).await?,
        unchecked: count(unchecked()).await?,
        unchecked_for_everyone: count(unchecked() & Image::has_open_licence()).await?,
    };

    Ok(Opening {
        blocked: (photos.named == 0)
            .then(|| lang::get!("No photo is checked and open to others yet. Check some, stop withholding them, or decide the reports about them first.")),
        blocked_for_everyone: (photos.everyone == 0).then(|| lang::get!("The licence of these photos does not let everyone use them. Choose another one with the details of the collection.")),
        unlisted: None,
        versions: Vec::new(),
        photos: Some(photos),
    })
}

/// What others get with a version, for the person who decides whether they do.
pub async fn contents(version: &DatasetVersion) -> laravel::Result<OpenVersion> {
    let mut unread = false;
    let mut variables = Vec::new();
    let layers = match Meta::of(version) {
        Ok(Meta::Vector(vector)) => vector
            .layers
            .into_iter()
            .map(|layer| OpenLayer {
                name: layer.name,
                columns: layer.source.columns.into_iter().map(|column| column.name).collect(),
            })
            .collect(),
        Ok(Meta::Table(table)) => table
            .layers
            .into_iter()
            .map(|layer| OpenLayer {
                name: layer.name,
                columns: layer.source.columns.into_iter().map(|column| column.name).collect(),
            })
            .collect(),
        Ok(Meta::Raster(raster)) => {
            if let Some(series) = raster.series {
                for name in series
                    .variables
                    .into_iter()
                    .map(|variable| variable.name)
                    .chain(series.left_out)
                {
                    // Once, however many levels it has.
                    if !variables.contains(&name) {
                        variables.push(name);
                    }
                }
            }
            Vec::new()
        }
        Err(error) => {
            laravel::report(error);
            unread = true;
            Vec::new()
        }
    };
    let attachments = imports::attachments_of(version.id)
        .await?
        .into_iter()
        .map(|attachment| OpenAttachment {
            size: readable_size(attachment.size_bytes.unsigned_abs()),
            name: attachment.name,
        })
        .collect();

    Ok(OpenVersion {
        id: version.id,
        number: version.number,
        name: version.original_name.clone(),
        size: readable_size(version.size_bytes.unsigned_abs()),
        change_note: version.change_note.clone(),
        from_assistant: version.needs_release,
        withdrawn: version.withdrawn_at.is_some(),
        unread,
        has_map: matches!(version.kind, Kind::Raster | Kind::Vector),
        layers,
        variables,
        attachments,
    })
}

/// Why its owner cannot make the dataset public now, whatever its files hold. `change` checks the project
/// again.
pub async fn unopenable(owner: &Visitor, dataset: &Dataset) -> laravel::Result<Option<String>> {
    if dataset.agreed_now().0 == Some(AgreedAccess::Public) {
        return Ok(Some(lang::get!("You have agreed to make it public already.")));
    }
    let Some(project_id) = dataset.project_id else {
        return Ok(None);
    };
    let may_open = Project::query()
        .filter(Project::id.eq(project_id) & Project::contributed_by(owner))
        .exists()
        .await?;

    Ok((!may_open).then(|| {
        lang::get!("It is in a project where you may not put datasets now. Take it out of the project first.")
    }))
}

/// Nobody gets a file before its owner could see what is in it.
pub fn unread_reason() -> String {
    lang::get!("It is not known what is in the file, so it cannot be shown to you first.")
}

/// Whether a dataset that moves gets into a project that everyone can open, from one that they cannot.
async fn enters_public(dataset: &Dataset, project: Option<&Project>) -> laravel::Result<bool> {
    let (Some(old), Some(_)) = (
        dataset.project_id,
        project.filter(|project| project.access == ProjectAccess::Public),
    ) else {
        return Ok(false);
    };
    let old = Project::find(old).await?;

    Ok(old.is_none_or(|old| old.access != ProjectAccess::Public))
}

/// Does what the owner asks for, or refuses it. Returns what to tell them.
///
/// Opening a dataset further, or putting it into a project, needs the right to put datasets there. Without it the answer
/// is the usual 404, which comes before every other reason, so that nobody learns whether a project exists.
pub async fn change(visitor: &Visitor, dataset_id: Uuid, wish: Wish) -> laravel::Result<String> {
    change_as(visitor, dataset_id, wish, false).await
}

/// `change` for what the owner has sent and someone has approved.
pub async fn open_reviewed(owner: &Visitor, dataset_id: Uuid, agreement: Agreement) -> laravel::Result<()> {
    change_as(owner, dataset_id, agreement.into_wish(), true).await?;

    Ok(())
}

async fn change_as(visitor: &Visitor, dataset_id: Uuid, wish: Wish, is_reviewed: bool) -> laravel::Result<String> {
    db::transaction(async |_| {
        // The project before the dataset, as when a project is deleted, or two requests could wait for each other.
        let project = match wish.project.present().copied().flatten() {
            Some(id) => {
                Project::query()
                    .filter(Project::id.eq(id) & Project::contributed_by(visitor))
                    .lock_for_update()
                    .first()
                    .await?
            }
            None => None,
        };
        // As it is now, and not as the page showed it.
        let mut dataset = Dataset::query()
            .filter(Dataset::id.eq(dataset_id) & Dataset::managed_by(visitor))
            .lock_for_update()
            .first()
            .await?
            .ok_or_else(|| laravel::abort(404))?;

        let project_id = wish.project.present().copied().unwrap_or(dataset.project_id);
        let agreed = wish.agreed_access;
        // A dataset that is public already needs no date.
        let public_from = wish.public_from.filter(|_| agreed != Some(AgreedAccess::Public));
        let (agreed_before, public_before) = dataset.agreed_now();
        let moves = project_id != dataset.project_id;
        // Whoever closes a dataset further may have forgotten the date, so it counts as a new one then.
        let sets_date = public_from.is_some() && (public_from != public_before || moves || agreed < agreed_before);
        let opens = moves && agreed.is_some() || agreed > agreed_before || sets_date;
        let on_request = wish.on_request && agreed != Some(AgreedAccess::Public);
        let offers = on_request && (moves || !dataset.is_on_request());
        let is_for_everyone = agreed == Some(AgreedAccess::Public) || public_from.is_some() || on_request;
        // It stays as it is, but nobody has reviewed it yet.
        let is_sent_again = wish.review && is_for_everyone && dataset.reviewed_at.is_none();

        if (moves || opens || offers) && !wish.project.is_missing() && project_id.is_some() && project.is_none() {
            return Err(laravel::abort(404));
        }
        if (opens || offers) && wish.project.is_missing() {
            invalid!(project => match dataset.kind {
                DatasetKind::Data => lang::get!("Choose a project, or none, to open the dataset further."),
                DatasetKind::Images => lang::get!("Choose a project, or none, to open the collection further."),
            });
        }
        if project_id.is_none() && moves && (agreed.is_some() || public_from.is_some()) {
            // What was agreed for the project must not carry over: without one it could open to everyone.
            invalid!(agreed_access => lang::get!("A dataset that leaves its project is held back first. Open it again afterwards."));
        }
        if project_id.is_none() && moves && on_request {
            invalid!(on_request => lang::get!("A dataset that leaves its project is held back first. Open it again afterwards."));
        }
        if project_id.is_none() && agreed == Some(AgreedAccess::Shared) {
            invalid!(agreed_access => lang::get!("Choose the project whose members should see it."));
        }
        // The day may come while someone reviews.
        if sets_date && !is_reviewed && public_from <= Some(laravel::now().into()) {
            invalid!(public_from => lang::get!("Choose a date in the future."));
        }
        let to_everyone = agreed == Some(AgreedAccess::Public) || public_from.is_some();
        if sets_date || opens && agreed >= Some(AgreedAccess::Internal) || is_sent_again && to_everyone {
            let opening = opening(&dataset).await?;
            let blocked = opening
                .blocked
                .or(opening.blocked_for_everyone.filter(|_| to_everyone));
            if let Some(reason) = blocked {
                if sets_date {
                    invalid!(public_from => reason);
                }
                invalid!(agreed_access => reason);
            }
            if !wish.confirmed {
                invalid!(confirmed => if to_everyone {
                    lang::get!("Confirm that everyone may see what is listed.")
                } else {
                    lang::get!("Confirm that all staff may see what is listed.")
                });
            }
            if wish.versions != opening.versions.iter().map(|version| version.id).collect() {
                invalid!(confirmed => lang::get!("The files have changed in the meantime. Look at the list again."));
            }
        }

        // Nobody asks for a file that is not there. The page lists what everyone learns.
        if (offers || is_sent_again && on_request) && let Some(reason) = opening(&dataset).await?.blocked {
            invalid!(on_request => reason);
        }

        let terms = match wish.terms.present() {
            Some(terms) => terms.clone(),
            None => dataset.terms.clone(),
        };
        // An earlier day opens more, and a later one less.
        let is_sooner = public_from.is_some_and(|day| public_before.is_none_or(|before| day < before));
        let opens_to_everyone = agreed_before != Some(AgreedAccess::Public)
            && (agreed == Some(AgreedAccess::Public) || is_sooner || on_request && !dataset.is_on_request());
        if !is_reviewed
            && let Some(reviewers) = reviews::reviewers().await?
            && (opens_to_everyone
                || is_sent_again
                || is_for_everyone
                    && dataset.reviewed_at.is_none()
                    && enters_public(&dataset, project.as_ref().filter(|_| moves)).await?)
        {
            let owner = visitor.account().filter(|_| wish.review);
            let Some(owner) = owner else {
                invalid!(review => reviews::needed(&reviewers));
            };
            let agreement = Agreement {
                project_id,
                agreed_access: agreed,
                public_from,
                on_request,
                terms,
                versions: wish.versions.clone(),
            };
            reviews::send(owner, &dataset, &Wanted::Open(agreement), wish.review_note.as_deref()).await?;
            return Ok(lang::get!("Sent to “:group” for a review. Nothing has changed yet.", group = reviewers.group()));
        }
        let reviewed_at = if is_reviewed {
            Some(laravel::now().into())
        } else {
            dataset.reviewed_at.filter(|_| !opens_to_everyone)
        };

        // One that a day has ended must not wait again.
        access_requests::end_lost(dataset_id).await?;
        // What waits was to replace something else.
        let was_waiting = reviews::end(dataset_id).await?;
        update!(dataset {
            project_id: project_id,
            agreed_access: agreed,
            public_from: public_from,
            on_request: on_request,
            terms: terms,
            reviewed_at: reviewed_at,
        })
        .await?;
        access_requests::end_lost(dataset_id).await?;

        Ok(match dataset.kind {
            _ if was_waiting => lang::get!("Saved. The dataset does not wait for a review any more."),
            _ if !moves || project_id.is_some() => lang::get!("Saved."),
            DatasetKind::Data => lang::get!("The dataset has left its project and is held back. Only you and the people you share it with can see it."),
            DatasetKind::Images => lang::get!("The collection has left its project and is held back. Only you and the people you share it with can see it."),
        })
    })
    .await
}
