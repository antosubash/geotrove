use laravel::cache;
use laravel::model::{create, model};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Download,
    Open,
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
    pub action: Action,
    /// Where the download started: above 0 when it continues an earlier one or asks for a piece.
    pub bytes_from: Option<i64>,
    pub through: Way,
    /// The token of a script or an assistant. It may have ended since.
    pub token_id: Option<i64>,
    pub created_at: Timestamp,
}

impl AccessLog {
    /// Writes that a guest opened the page of a dataset, unless that was written for their network in the last hour.
    /// The network itself stays out of the log.
    pub async fn opened_by_guest(network: &str, dataset_id: Uuid, version_id: Option<Uuid>) -> laravel::Result<()> {
        let key = format!("open:{network}:{dataset_id}");
        if cache::add(&key, true, 1.hours()).await?
            && let Err(error) = Self::write_opening(None, dataset_id, version_id).await
        {
            // The next visit tries again.
            cache::forget(&key).await?;
            return Err(error);
        }

        Ok(())
    }

    /// Writes that someone opened the page of a dataset, unless that was written in the last hour.
    pub async fn opened(user_id: u64, dataset_id: Uuid, version_id: Option<Uuid>) -> laravel::Result<()> {
        // Two tabs that open at once would otherwise both find nothing written.
        cache::lock(&format!("open:{user_id}:{dataset_id}"), 30.seconds())?
            .block(5.seconds())
            .get(async || {
                let written = Self::query()
                    .filter(
                        AccessLog::dataset_id.eq(dataset_id)
                            & AccessLog::user_id.eq(user_id)
                            & AccessLog::action.eq(Action::Open)
                            & AccessLog::created_at.gt(laravel::now().minus(1.hours())),
                    )
                    .exists()
                    .await?;
                if !written {
                    Self::write_opening(Some(user_id), dataset_id, version_id).await?;
                }

                Ok(())
            })
            .await
    }

    async fn write_opening(user_id: Option<u64>, dataset_id: Uuid, version_id: Option<Uuid>) -> laravel::Result<()> {
        create!(AccessLog {
            user_id: user_id,
            dataset_id: dataset_id,
            version_id: version_id,
            action: Action::Open,
            // Only the page writes this, and only a browser gets the page.
            through: Way::Browser,
        })
        .await?;

        Ok(())
    }
}
