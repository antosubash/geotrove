use laravel::cache;
use laravel::db;
use laravel::model::{create, model};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::{Dataset, DatasetVersion};
use crate::policies::Visitor;
use crate::services::{groups, usage};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Download,
    Open,
    /// An administrator changed a group that gives access to the dataset.
    GroupChange,
    /// An administrator gave the dataset to a new owner.
    OwnerChange,
    /// An administrator gave a reason and may see the dataset for one hour.
    AdminOpen,
    /// Someone who checks a collection hid one of its photos.
    Withhold,
    /// They ended that.
    ShowAgain,
    /// The owner deleted one for good.
    DeletePhoto,
    /// An administrator looked at one that was reported, and that they could not see otherwise.
    AdminOpenPhoto,
    /// An editor asked the institute's own AI server for a draft of the details.
    Draft,
    /// The same with an AI provider outside the institute.
    DraftOutside,
}

/// What an administrator did, how they let someone in, or what someone decided about a photo. It holds names and no ids,
/// because it must outlast what it names.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, db::Json)]
pub struct Details {
    /// The name and address of whoever did it, as they were then.
    pub by: String,
    #[serde(flatten)]
    pub deed: Deed,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Deed {
    /// With the address, because anyone can choose the name of somebody else.
    MemberAdded {
        group: String,
        person: String,
        email: String,
    },
    MemberRemoved {
        group: String,
        person: String,
        email: String,
    },
    GroupRenamed {
        group: String,
        before: String,
    },
    GroupDeleted {
        group: String,
    },
    OwnerChanged {
        from: String,
        from_email: String,
        to: String,
        to_email: String,
    },
    Opened {
        reason: String,
    },
    /// With the file name of the photo.
    PhotoWithheld {
        photo: String,
    },
    PhotoShownAgain {
        photo: String,
    },
    PhotoDeleted {
        photo: String,
    },
    ReportedPhotoOpened {
        photo: String,
    },
    /// Of an opening or a download: the administrator added this person to a group that can open the dataset.
    ThroughGroup {
        group: String,
    },
}

/// The way in, without the token.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Way {
    Browser,
    Script,
    Assistant,
}

/// Who used a dataset, and when. Rows are only ever added.
#[model]
pub struct AccessLog {
    pub id: u64,
    /// Empty for a guest.
    pub user_id: Option<u64>,
    pub dataset_id: Uuid,
    pub version_id: Option<Uuid>,
    /// Empty when it was the original.
    pub attachment_id: Option<Uuid>,
    /// The photo of a collection that this is about. It may be gone since.
    pub image_id: Option<Uuid>,
    pub action: Action,
    /// Where the download started: above 0 when it continues an earlier one or asks for a piece.
    pub bytes_from: Option<i64>,
    pub through: Way,
    /// The token of a script or an assistant. It may have ended since.
    pub token_id: Option<i64>,
    pub details: Option<Details>,
    /// Set when a search engine asked. Such lines are not counted.
    #[default]
    pub robot: bool,
    pub created_at: Timestamp,
}

impl AccessLog {
    /// Writes that someone opened a dataset or one of its versions: a page, a tile, or details or a picture through a token.
    /// Once an hour for each person, version and way in, and for each guest and dataset. The owner's own visits say
    /// nothing.
    ///
    /// `network` tells guests apart who have no token. It stays out of the log.
    pub async fn opened(
        visitor: &Visitor,
        network: Option<&str>,
        dataset: &Dataset,
        version_id: Option<Uuid>,
    ) -> laravel::Result<()> {
        let Some(user) = visitor.account() else {
            return Self::opened_by_guest(visitor, network, dataset.id, version_id).await;
        };
        if user.id == dataset.owner_id {
            return Ok(());
        }

        // Most reads end here. Only the first of an hour waits for the lock.
        if Self::has_opening(visitor, user.id, dataset.id, version_id).await? {
            return Ok(());
        }

        // Two tabs that open at once would otherwise both find nothing written. All tiles of a map can wait here, so
        // they look again soon.
        let key = format!("open:{}:{}:{:?}", user.id, dataset.id, visitor.through());
        cache::lock(&key, 30.seconds())?
            .between_attempts(20.milliseconds())
            .block(5.seconds())
            .get(async || {
                if !Self::has_opening(visitor, user.id, dataset.id, version_id).await? {
                    Self::write_opening(visitor, dataset.id, version_id).await?;
                }

                Ok(())
            })
            .await
    }

    /// Writes that an editor asked for a draft of the details by AI. The owner's own requests say nothing.
    pub async fn drafted(
        visitor: &Visitor,
        dataset: &Dataset,
        version_id: Option<Uuid>,
        action: Action,
    ) -> laravel::Result<()> {
        let Some(user) = visitor.account().filter(|user| user.id != dataset.owner_id) else {
            return Ok(());
        };
        create!(AccessLog {
            user_id: user.id,
            dataset_id: dataset.id,
            version_id: version_id,
            action: action,
            through: visitor.through().way(),
            token_id: visitor.token_id(),
            details: groups::way_in(visitor, dataset.id).await?,
        })
        .await?;

        Ok(())
    }

    /// `opened` for the tiles of a map, which come in great numbers. Tiles of guests are not written: they only show public
    /// data, and their visits to the page are counted.
    pub async fn drawn(visitor: &Visitor, version: &DatasetVersion) -> laravel::Result<()> {
        Self::seen(visitor, version.dataset_id, Some(version.id)).await
    }

    /// `drawn` for the photos of a collection, which are opened as a whole, whatever archive they came in.
    pub async fn shown_photo(visitor: &Visitor, dataset_id: Uuid) -> laravel::Result<()> {
        Self::seen(visitor, dataset_id, None).await
    }

    async fn seen(visitor: &Visitor, dataset_id: Uuid, version_id: Option<Uuid>) -> laravel::Result<()> {
        let Some(user) = visitor.account() else {
            return Ok(());
        };
        // First, so that the owner of a map costs one query for each tile.
        let others = Dataset::id.eq(dataset_id) & Dataset::owner_id.ne(user.id);
        match Dataset::query().filter(others).first().await? {
            Some(dataset) => Self::opened(visitor, None, &dataset, version_id).await,
            None => Ok(()),
        }
    }

    /// Whether this person came the same way in the last hour, to this version if there is one.
    async fn has_opening(
        visitor: &Visitor,
        user_id: u64,
        dataset_id: Uuid,
        version_id: Option<Uuid>,
    ) -> laravel::Result<bool> {
        let any_version = AccessLog::dataset_id.eq(dataset_id);
        let version = match version_id {
            Some(id) => any_version & AccessLog::version_id.eq(id),
            None => any_version,
        };
        let token = match visitor.token_id() {
            Some(id) => AccessLog::token_id.eq(id),
            None => AccessLog::token_id.is_null(),
        };

        Self::query()
            .filter(
                version
                    & AccessLog::user_id.eq(user_id)
                    & AccessLog::action.eq(Action::Open)
                    & AccessLog::through.eq(visitor.through().way())
                    & token
                    & AccessLog::created_at.gt(laravel::now().minus(1.hours())),
            )
            .exists()
            .await
    }

    async fn opened_by_guest(
        visitor: &Visitor,
        network: Option<&str>,
        dataset_id: Uuid,
        version_id: Option<Uuid>,
    ) -> laravel::Result<()> {
        let guest = match visitor.token_id() {
            Some(_) => format!("{:?}", visitor.through()),
            None => network.unwrap_or_default().to_owned(),
        };
        // A search engine must not take the place of a person on the same network, who counts.
        let key = format!("open:{guest}:{dataset_id}:{}", usage::by_robot());
        if cache::add(&key, true, 1.hours()).await?
            && let Err(error) = Self::write_opening(visitor, dataset_id, version_id).await
        {
            // The next visit tries again.
            cache::forget(&key).await?;
            return Err(error);
        }

        Ok(())
    }

    async fn write_opening(visitor: &Visitor, dataset_id: Uuid, version_id: Option<Uuid>) -> laravel::Result<()> {
        create!(AccessLog {
            user_id: visitor.account().map(|user| user.id),
            dataset_id: dataset_id,
            version_id: version_id,
            action: Action::Open,
            through: visitor.through().way(),
            token_id: visitor.token_id(),
            details: groups::way_in(visitor, dataset_id).await?,
            robot: usage::by_robot(),
        })
        .await?;

        Ok(())
    }
}
