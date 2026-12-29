//! Emails about what happens to people's data. Each person can turn them off.
//!
//! They name datasets, and an email that waits in the queue is already written. So jobs wait instead, and look at the
//! moment of sending whether the person still has access and still wants to know.

use laravel::prelude::*;
use laravel::str::Uuid;

use crate::http::handlers::{access_requests, account, datasets};
use crate::jobs::TellReporter;
use crate::mail::{
    AccessAnsweredEmail, AccessRequestedEmail, Contact, DatasetSharedEmail, FileFailedEmail, FileReadyEmail,
    PhotoReportedEmail, ReportOutcomeEmail, ReportsWaitEmail, lines_of,
};
use crate::models::{
    AccessDecision, AccessRequest, Dataset, DatasetKind, DatasetVersion, Grant, ImageReport, Status, User, ZenodoImport,
};
use crate::policies::Visitor;
use crate::services::institute_brand;
use crate::services::language;
use crate::services::reasons;
use crate::services::reports;

/// Someone who can be told, as the access rules see them. Nobody else gets such an email.
async fn reader(user_id: u64) -> laravel::Result<Option<(User, Visitor)>> {
    let visitor = Visitor::in_browser(User::find(user_id).await?);
    let user = visitor.account().filter(|user| user.wants_emails).cloned();

    Ok(user.map(|user| (user, visitor)))
}

pub async fn share(dataset_id: Uuid, user_id: u64) -> laravel::Result<()> {
    let Some((person, visitor)) = reader(user_id).await? else {
        return Ok(());
    };
    let dataset = Dataset::query()
        .with(Dataset::owner)
        .filter(Dataset::id.eq(dataset_id) & Dataset::visible_to(&visitor))
        .first()
        .await?;
    // A public dataset stays visible when it is no longer shared with them.
    let grant = Grant::query()
        .filter(Grant::dataset_id.eq(dataset_id) & Grant::user_id.eq(user_id) & Grant::active())
        .first()
        .await?;
    let (Some(dataset), Some(grant)) = (dataset, grant) else {
        return Ok(());
    };

    institute_brand::show_in_emails().await?;
    laravel::mail::to(&person)
        .locale(language::of_reader(Some(&person)).await?)
        .send(DatasetSharedEmail {
            app: laravel::config().app.name.clone(),
            of_collection: dataset.kind == DatasetKind::Images,
            owner: Contact::from(&*dataset.owner),
            title: dataset.title.clone(),
            allows: grant.role.allows(),
            url: route!(datasets::show, dataset.id)?,
            account_url: route!(account::show)?,
        })
        .await?;

    Ok(())
}

/// To the owner, unless the request has been answered or has ended while this waited.
pub async fn access_request(request_id: Uuid) -> laravel::Result<()> {
    let Some(dataset) = asked_for(request_id).await? else {
        return Ok(());
    };
    let Some((owner, visitor)) = reader(dataset.owner_id).await? else {
        return Ok(());
    };
    let waits = AccessRequest::id.eq(request_id) & AccessRequest::waiting() & AccessRequest::decided_by(&visitor);
    let request = AccessRequest::query()
        .with(AccessRequest::user)
        .filter(waits)
        .first()
        .await?;
    let Some(request) = request else {
        return Ok(());
    };
    let person = match (request.user.as_ref(), request.name, request.email) {
        (Some(person), ..) => Contact::from(person),
        (None, Some(name), Some(email)) => Contact { name, email },
        _ => return Ok(()),
    };

    institute_brand::show_in_emails().await?;
    laravel::mail::to(&owner)
        .locale(language::of_reader(Some(&owner)).await?)
        .send(AccessRequestedEmail {
            app: laravel::config().app.name.clone(),
            of_collection: dataset.kind == DatasetKind::Images,
            person,
            is_guest: request.user_id.is_none(),
            title: dataset.title.clone(),
            url: route!(access_requests::index)? + "?view=waiting",
            account_url: route!(account::show)?,
        })
        .await?;

    Ok(())
}

/// To whoever asked. It names the dataset only while they can find it, or open it if that is what it says.
pub async fn access_answer(request_id: Uuid) -> laravel::Result<()> {
    let request = AccessRequest::query()
        .filter(AccessRequest::id.eq(request_id))
        .first()
        .await?;
    let Some(request) = request else {
        return Ok(());
    };
    let Some(user_id) = request.user_id else {
        return refusal_to_guest(request).await;
    };
    let (Some((person, visitor)), Some(decision)) = (reader(user_id).await?, request.decision) else {
        return Ok(());
    };
    let granted = decision == AccessDecision::Granted;
    // The access may have been taken away again while this waited.
    let still_true = if granted {
        Dataset::visible_to(&visitor)
    } else {
        Dataset::found_by(&visitor)
    };
    let dataset = match request.dataset_id {
        Some(id) => Dataset::query().filter(Dataset::id.eq(id) & still_true).first().await?,
        None => None,
    };

    institute_brand::show_in_emails().await?;
    laravel::mail::to(&person)
        .locale(language::of_reader(Some(&person)).await?)
        .send(AccessAnsweredEmail {
            app: laravel::config().app.name.clone(),
            granted,
            lines: lines_of(request.answer.as_deref()),
            url: Some(match &dataset {
                Some(dataset) => route!(datasets::show, dataset.id)?,
                None => route!(access_requests::index)? + "?view=sent",
            }),
            title: dataset.map(|dataset| dataset.title),
            account_url: Some(route!(account::show)?),
        })
        .await?;

    Ok(())
}

/// To an address that nobody has confirmed, so it repeats nothing that came with the request. Whoever is granted access
/// gets an invitation instead.
async fn refusal_to_guest(request: AccessRequest) -> laravel::Result<()> {
    let (Some(email), Some(AccessDecision::Refused)) = (request.email, request.decision) else {
        return Ok(());
    };
    let found = Dataset::found_by(&Visitor::in_browser(None));
    let dataset = match request.dataset_id {
        Some(id) => Dataset::query().filter(Dataset::id.eq(id) & found).first().await?,
        None => None,
    };
    let language = match request.language {
        Some(language) => language,
        None => language::of_reader(None).await?.to_owned(),
    };

    institute_brand::show_in_emails().await?;
    laravel::mail::to(&email)
        .locale(&language)
        .send(AccessAnsweredEmail {
            app: laravel::config().app.name.clone(),
            granted: false,
            lines: lines_of(request.answer.as_deref()),
            url: None,
            title: dataset.map(|dataset| dataset.title),
            account_url: None,
        })
        .await?;

    Ok(())
}

async fn asked_for(request_id: Uuid) -> laravel::Result<Option<Dataset>> {
    Dataset::query()
        .filter(Dataset::access_requests.exists_where(AccessRequest::id.eq(request_id)))
        .first()
        .await
}

pub async fn file(version_id: Uuid) -> laravel::Result<()> {
    let Some(version) = DatasetVersion::find(version_id).await? else {
        return Ok(());
    };
    let Some(dataset) = Dataset::find(version.dataset_id).await? else {
        return Ok(());
    };
    let Some((owner, _)) = reader(dataset.owner_id).await? else {
        return Ok(());
    };

    let app = laravel::config().app.name.clone();
    let url = route!(datasets::show, dataset.id)?;
    let account_url = route!(account::show)?;
    institute_brand::show_in_emails().await?;
    let reader = language::of_reader(Some(&owner)).await?;
    let email = laravel::mail::to(&owner).locale(reader);
    match version.status {
        Status::Ready => {
            email
                .send(FileReadyEmail {
                    app,
                    of_collection: dataset.kind == DatasetKind::Images,
                    file: version.original_name,
                    title: dataset.title,
                    waits_for_release: version.released_at.is_none() && version.withdrawn_at.is_none(),
                    url,
                    account_url,
                })
                .await?;
        }
        Status::Failed => {
            email
                .send(FileFailedEmail {
                    app,
                    of_collection: dataset.kind == DatasetKind::Images,
                    file: version.original_name,
                    title: dataset.title,
                    // The row stays when an import fails, so it tells that from a failed conversion.
                    is_import: ZenodoImport::find(version.id).await?.is_some(),
                    reason: version
                        .failure_reason
                        .map(|reason| language::in_language_of(reader, || reasons::in_readers_language(&reason))),
                    url,
                    account_url,
                })
                .await?;
        }
        _ => {}
    }

    Ok(())
}

/// Not if someone has decided in the meantime, or if this person no longer checks the collection.
pub async fn report(report_id: Uuid, user_id: u64) -> laravel::Result<()> {
    let Some((person, visitor)) = reader(user_id).await? else {
        return Ok(());
    };
    let waits = ImageReport::id.eq(report_id) & reports::waiting_for(&visitor);
    let Some(report) = ImageReport::query()
        .with(ImageReport::dataset)
        .filter(waits)
        .first()
        .await?
    else {
        return Ok(());
    };

    institute_brand::show_in_emails().await?;
    laravel::mail::to(&person)
        .locale(language::of_reader(Some(&person)).await?)
        .send(PhotoReportedEmail {
            app: laravel::config().app.name.clone(),
            title: report.dataset.title.clone(),
            url: route!(crate::http::handlers::reports::index)?,
            account_url: route!(account::show)?,
        })
        .await?;

    reports::mark_told(&person, &[report_id]).await
}

/// What became of a report by someone without an account.
pub async fn outcome(told: TellReporter) -> laravel::Result<()> {
    let is_public = Dataset::id.eq(told.dataset_id) & Dataset::visible_to(&Visitor::in_browser(None));
    let dataset = Dataset::query().filter(is_public).first().await?;

    institute_brand::show_in_emails().await?;
    laravel::mail::to(told.email.as_str())
        .locale(told.language.code())
        .send(ReportOutcomeEmail {
            title: dataset.map(|dataset| dataset.title),
            verdict: told.verdict,
        })
        .await?;

    Ok(())
}

/// Counts all that wait for this person, also those that they have been told about.
pub async fn waiting_reports(user_id: u64) -> laravel::Result<()> {
    let Some((person, visitor)) = reader(user_id).await? else {
        return Ok(());
    };
    let news = reports::news_for(&visitor, &person).await?;
    if news.is_empty() {
        return Ok(());
    }
    let waiting = reports::count_waiting(&visitor, None).await?;

    institute_brand::show_in_emails().await?;
    laravel::mail::to(&person)
        .locale(language::of_reader(Some(&person)).await?)
        .send(ReportsWaitEmail {
            app: laravel::config().app.name.clone(),
            waiting,
            url: route!(crate::http::handlers::reports::index)?,
            account_url: route!(account::show)?,
        })
        .await?;

    reports::mark_told(&person, &news).await
}
