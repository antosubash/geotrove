//! Opens private data to an administrator for one hour, in front of its owner.

use laravel::db;
use laravel::lang;
use laravel::model::create;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::validation::invalid;

use crate::http::handlers::access_logs;
use crate::mail::{Contact, DatasetOpenedEmail};
use crate::models::{AccessLog, Action, AdminOpening, Dataset, Deed, Details, User, Way};
use crate::services::institute_brand;
use crate::services::language;

const HOURS: i64 = 1;

/// The owner sees the reason in the log and gets it by email. The opening and that line are stored at once, so nobody gets in
/// without it.
pub async fn open(admin: &User, dataset_id: Uuid, reason: &str) -> laravel::Result<()> {
    db::transaction(async |_| {
        let dataset = match Dataset::locked_or_404(dataset_id, Dataset::openable_by(admin)).await {
            Err(error) if error.status() == 404 => invalid!(opening => not_opened()),
            found => found?,
        };
        let owner = User::find_or_fail(dataset.owner_id).await?;

        create!(AdminOpening {
            user_id: admin.id,
            dataset_id: dataset_id,
            reason: reason,
            expires_at: laravel::now().plus(HOURS.hours()),
        })
        .await?;
        let details = Details {
            by: admin.name_and_address(),
            deed: Deed::Opened {
                reason: reason.to_owned(),
            },
        };
        create!(AccessLog {
            user_id: admin.id,
            dataset_id: dataset_id,
            action: Action::AdminOpen,
            through: Way::Browser,
            details: details,
        })
        .await?;

        // The log alone would not do: whoever gets the dataset next sees it instead of this owner.
        institute_brand::show_in_emails().await?;
        laravel::mail::to(&owner.email)
            .locale(language::of_reader(Some(&owner)).await?)
            .queue(DatasetOpenedEmail {
                app: laravel::config().app.name.clone(),
                title: dataset.title.clone(),
                admin: Contact::from(admin),
                reason: reason.to_owned(),
                url: route!(access_logs::index, dataset_id)?,
            })
            .await
    })
    .await?;
    tracing::info!(dataset.id = %dataset_id, by = admin.id, "dataset opened by an administrator");

    Ok(())
}

/// The same for whatever cannot be opened: nothing is written down then, so the answer must not tell anything either.
fn not_opened() -> String {
    lang::get!("There is no dataset at this address that you can open.")
}
