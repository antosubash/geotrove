//! Gives a dataset to a new owner.

use laravel::db;
use laravel::lang;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::validation::invalid;

use crate::http::handlers::datasets;
use crate::mail::{Contact, DatasetMovedEmail, DatasetReceivedEmail};
use crate::models::{
    AccessLog, Action, Dataset, DatasetKind, Deed, Details, Grant, Invitation, Project, Proposal, User, Way,
};
use crate::services::access_requests;
use crate::services::fair_queue;
use crate::services::institute_brand;
use crate::services::language;
use crate::services::reviews;

/// Whoever could open the dataset before still can, except the old owner. Both owners get an email, and the new one sees the
/// change in the log.
pub async fn hand_over(admin: &User, dataset_id: Uuid, next: &User) -> laravel::Result<()> {
    // Administrators would otherwise see private data without giving a reason.
    if next.id == admin.id {
        invalid!(email => lang::get!("You cannot take a dataset yourself. Ask another administrator."));
    }

    db::transaction(async |_| {
        // Before the dataset, as when it is deleted: someone who accepts one right now holds it until they have access.
        let invitations = Invitation::dataset_id.eq(dataset_id) & Invitation::unanswered();
        Invitation::query().filter(invitations).delete().await?;
        let mut dataset = match Dataset::locked_or_404(dataset_id, Dataset::owner_id.ne(next.id)).await {
            Err(error) if error.status() == 404 => invalid!(dataset => not_moved()),
            found => found?,
        };
        let old = User::find_or_fail(dataset.owner_id).await?;

        // Nobody but an owner decides that private data becomes public, and this one has not. So nothing is kept that opens
        // more later: on a day, or once someone, perhaps the old owner, opens the project further.
        let (agreed, date) = dataset.agreed_now();
        let was_on_request = dataset.is_on_request();
        let project = match dataset.project_id {
            Some(id) => Project::find(id).await?,
            None => None,
        };
        let kept = project.map_or(agreed, |project| agreed.min(project.access.at_most()));
        update!(dataset {
            owner_id: next.id,
            agreed_access: kept,
            public_from: None::<Timestamp>,
            on_request: false,
        })
        .await?;
        access_requests::end_lost(dataset_id).await?;
        fair_queue::send_for_after_commit([old.id, next.id]).await?;
        reviews::end(dataset_id).await?;
        // An owner needs no grant, and one that is left would outlast the next move.
        Grant::query()
            .filter(Grant::dataset_id.eq(dataset_id) & Grant::user_id.is_in([Some(old.id), Some(next.id)]))
            .delete()
            .await?;

        // The old owner's assistants proposed these to the old owner.
        Proposal::query()
            .filter(Proposal::dataset_id.eq(dataset_id))
            .delete()
            .await?;

        let details = Details {
            by: admin.name_and_address(),
            deed: Deed::OwnerChanged {
                from: old.name.clone(),
                from_email: old.email.clone(),
                to: next.name.clone(),
                to_email: next.email.clone(),
            },
        };
        create!(AccessLog {
            user_id: admin.id,
            dataset_id: dataset_id,
            action: Action::OwnerChange,
            through: Way::Browser,
            details: details,
        })
        .await?;

        let app = laravel::config().app.name.clone();
        // Also to someone whose account is disabled, or nobody would hear of it.
        institute_brand::show_in_emails().await?;
        laravel::mail::to(&old.email)
            .locale(language::of_reader(Some(&old)).await?)
            .queue(DatasetMovedEmail {
                app: app.clone(),
                of_collection: dataset.kind == DatasetKind::Images,
                title: dataset.title.clone(),
                admin: Contact::from(admin),
                owner: Contact::from(next),
            })
            .await?;
        institute_brand::show_in_emails().await?;
        laravel::mail::to(&next.email)
            .locale(language::of_reader(Some(next)).await?)
            .queue(DatasetReceivedEmail {
                app,
                of_collection: dataset.kind == DatasetKind::Images,
                title: dataset.title.clone(),
                admin: Contact::from(admin),
                date_ended: date.is_some(),
                narrowed: kept != agreed,
                was_on_request,
                url: route!(datasets::show, dataset_id)?,
            })
            .await
    })
    .await?;
    tracing::info!(dataset.id = %dataset_id, by = admin.id, to = next.id, "dataset moved to a new owner");

    Ok(())
}

/// The same for a dataset that does not exist as for one that this person owns already: nothing is written down when
/// nothing moves, so the answer must not tell an administrator who owns it.
fn not_moved() -> String {
    lang::get!("There is no dataset at this address that can go to this person.")
}
