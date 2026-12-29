//! Asks the owner of a dataset for access, and does what the owner answers.

use laravel::db::{self, Condition};
use laravel::feature;
use laravel::lang;
use laravel::model::{create, update};
use laravel::pagination::Paginator;
use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::validation::invalid;
use serde::Serialize;
use serde_json::{Value, json};

use crate::jobs::{TellAboutAnswer, TellAboutRequest};
use crate::models::{AccessDecision, AccessRequest, Dataset, Grant, GrantRole};
use crate::policies::Visitor;
use crate::services::{contact, invitations};
use crate::settings;

/// How long someone waits after a refusal before they can ask for the same dataset again.
const DAYS_AFTER_REFUSAL: i64 = 30;

/// How many requests a page lists.
const PER_PAGE: u64 = 20;

/// What someone sends to ask for access.
pub struct New<'a> {
    pub reason: &'a str,
    /// The terms that they have read, word for word.
    pub terms: Option<&'a str>,
    pub accepted: bool,
}

/// Where someone who can only find a dataset stands with it.
#[derive(Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Standing {
    /// They have no account, or have not confirmed its address.
    Guest,
    Open,
    /// The account of the owner is disabled, so nobody would answer.
    Unreachable,
    Waiting {
        id: Uuid,
        created_at: Timestamp,
    },
    Refused {
        decided_at: Timestamp,
        answer: Option<String>,
        again_from: Timestamp,
    },
}

/// The same for the page and for `ask`, so that the page offers only what works.
pub async fn standing(visitor: &Visitor, dataset: &Dataset) -> laravel::Result<Standing> {
    let Some(person) = visitor.account() else {
        return Ok(Standing::Guest);
    };
    let theirs = || AccessRequest::dataset_id.eq(dataset.id) & AccessRequest::user_id.eq(person.id);
    let waiting = AccessRequest::query()
        .filter(theirs() & AccessRequest::waiting())
        .first()
        .await?;
    if let Some(request) = waiting {
        return Ok(Standing::Waiting {
            id: request.id,
            created_at: request.created_at,
        });
    }

    let refused_after = laravel::now().minus(DAYS_AFTER_REFUSAL.days());
    let refused = AccessRequest::query()
        .filter(
            theirs()
                & AccessRequest::decision.eq(AccessDecision::Refused)
                & AccessRequest::decided_at.gt(refused_after),
        )
        .order_by(AccessRequest::decided_at.desc())
        .first()
        .await?;
    if let Some((request, decided_at)) = refused.and_then(|request| request.decided_at.map(|at| (request, at))) {
        return Ok(Standing::Refused {
            decided_at,
            answer: request.answer,
            again_from: decided_at.plus(DAYS_AFTER_REFUSAL.days()),
        });
    }
    if contact::reachable_owner(dataset).await?.is_none() {
        return Ok(Standing::Unreachable);
    }

    Ok(Standing::Open)
}

/// Stores a request and tells the owner.
pub async fn ask(visitor: &Visitor, dataset_id: Uuid, new: New<'_>) -> laravel::Result<()> {
    db::transaction(async |_| {
        // Whoever answers, shares or hides the dataset holds it too.
        let dataset = Dataset::locked_or_404(dataset_id, Dataset::found_by(visitor)).await?;
        let sees = Dataset::id.eq(dataset_id) & Dataset::visible_to(visitor);
        if Dataset::query().filter(sees).exists().await? {
            invalid!(reason => lang::get!("You have access already. Reload the page."));
        }
        match standing(visitor, &dataset).await? {
            Standing::Open => {}
            Standing::Guest => {
                invalid!(reason => lang::get!("Log in with a confirmed email address to ask for access."))
            }
            Standing::Unreachable => invalid!(reason => lang::get!("The owner cannot be reached at the moment.")),
            Standing::Waiting { .. } => {
                invalid!(reason => lang::get!("You have asked already. The owner has not answered yet."))
            }
            Standing::Refused { .. } => {
                invalid!(reason => lang::get!("The owner has refused this lately. You can ask again later."))
            }
        }
        let person = visitor.account().ok_or_else(|| laravel::abort(404))?;

        let has_terms = dataset.terms.is_some();
        if has_terms && !new.accepted {
            invalid!(accepted => lang::get!("Accept the terms to ask for access."));
        }
        if has_terms && new.terms != dataset.terms.as_deref() {
            invalid!(accepted => lang::get!("The owner has changed the terms in the meantime. Read them again."));
        }
        if let Some(limit) = feature::value(settings::access_requests_per_day).await? {
            let sender = format!("access-requests:{}", person.id);
            let asked = rate_limit::attempt(&sender, Limit::per_day(limit.get())).await?;
            if asked.is_err() {
                invalid!(reason => lang::get!("You have asked for many datasets lately. Try again in a few hours."));
            }
        }

        // One that lost its dataset for a while would count as waiting again.
        end_lost(dataset_id).await?;
        let request = create!(AccessRequest {
            dataset_id: dataset_id,
            user_id: person.id,
            reason: new.reason,
            terms: dataset.terms.clone(),
            terms_accepted_at: has_terms.then(laravel::now),
        })
        .await?;

        TellAboutRequest { request_id: request.id }.dispatch().await
    })
    .await?;

    Ok(())
}

/// Grants or refuses a request. Only the first answer counts.
pub async fn decide(
    visitor: &Visitor,
    request: &AccessRequest,
    decision: AccessDecision,
    expires_at: Option<Timestamp>,
    answer: Option<&str>,
) -> laravel::Result<()> {
    let gone = || laravel::abort(404);
    let dataset_id = request.dataset_id.ok_or_else(gone)?;

    db::transaction(async |_| {
        let person = request.user().first().await?.ok_or_else(gone)?;
        if decision == AccessDecision::Granted {
            // An open invitation would later set its own end date. It goes before the dataset is locked, as when it is
            // accepted.
            invitations::close(dataset_id, &person.email).await?;
        }
        Dataset::locked_or_404(dataset_id, Dataset::managed_by(visitor)).await?;
        // As it is now, and not as the page showed it.
        let still_waits =
            AccessRequest::id.eq(request.id) & AccessRequest::waiting() & AccessRequest::decided_by(visitor);
        let Some(mut request) = AccessRequest::query().filter(still_waits).first().await? else {
            invalid!(decision => lang::get!("This request did not wait any more. Nothing has changed."));
        };
        if decision == AccessDecision::Granted {
            Grant::give(dataset_id, person.id, GrantRole::Viewer, expires_at).await?;
        }
        update!(request {
            decision: Some(decision),
            answer: answer.map(str::to_owned),
            decided_at: laravel::now(),
        })
        .await?;

        TellAboutAnswer { request_id: request.id }.dispatch().await
    })
    .await?;

    Ok(())
}

/// Removes a request that nobody has answered.
pub async fn take_back(request: &AccessRequest) -> laravel::Result<()> {
    let unanswered = AccessRequest::id.eq(request.id) & AccessRequest::decision.is_null();
    if AccessRequest::query().filter(unanswered).delete().await? == 0 {
        return Err(laravel::abort(404));
    }

    Ok(())
}

/// Ends the requests for a dataset that nobody can ask for any more. Call it after every change that can hide one or
/// make it public, and before one that can offer it again, or those that a day has ended would wait again.
pub async fn end_lost(dataset_id: Uuid) -> laravel::Result<()> {
    end_those(AccessRequest::dataset_id.eq(dataset_id) & !AccessRequest::waiting()).await
}

/// The same for all datasets. Nothing runs on the day on which one becomes public, so the clean-up calls this.
pub async fn end_all_lost() -> laravel::Result<()> {
    end_those(!AccessRequest::waiting()).await
}

async fn end_those(lost: Condition) -> laravel::Result<()> {
    let lost = lost & AccessRequest::unanswered();
    update!(AccessRequest::query().filter(lost) {
        ended_at: laravel::now()
    })
    .await?;

    Ok(())
}

/// Ends the request of someone who got access in another way.
pub async fn end_for(dataset_id: Uuid, user_id: u64) -> laravel::Result<()> {
    end_those(AccessRequest::dataset_id.eq(dataset_id) & AccessRequest::user_id.eq(user_id)).await
}

/// Before a dataset is deleted. Those who still wait see that it has ended, and nothing else stays.
pub async fn end_with(dataset_id: Uuid) -> laravel::Result<()> {
    let of_dataset = || AccessRequest::dataset_id.eq(dataset_id);
    AccessRequest::query()
        .filter(of_dataset() & AccessRequest::decision.is_not_null())
        .delete()
        .await?;
    update!(AccessRequest::query().filter(of_dataset() & AccessRequest::ended_at.is_null()) {
        ended_at: laravel::now()
    })
    .await?;

    Ok(())
}

/// How many requests wait for this person's answer.
pub async fn count_waiting(visitor: &Visitor) -> laravel::Result<u64> {
    // Every page asks for this. Few people offer a dataset, so nearly everyone is done here, and nobody has to wait
    // while the database looks through the requests of others.
    let offered = Dataset::query()
        .filter(Dataset::managed_by(visitor) & Dataset::on_offer())
        .pluck(Dataset::id)
        .await?;
    if offered.is_empty() {
        return Ok(0);
    }

    AccessRequest::query()
        .filter(
            AccessRequest::dataset_id.is_in(offered) & AccessRequest::waiting() & AccessRequest::decided_by(visitor),
        )
        .count()
        .await
}

/// Whether this person has sent requests, and none waits for their answer.
pub async fn has_only_sent(visitor: &Visitor) -> laravel::Result<bool> {
    let has_sent = AccessRequest::query().filter(AccessRequest::sent_by(visitor)).exists();

    Ok(count_waiting(visitor).await? == 0 && has_sent.await?)
}

/// The requests that wait for this person's answer, the oldest first.
pub async fn waiting_for(visitor: &Visitor) -> laravel::Result<Paginator<Value>> {
    let waiting = AccessRequest::query()
        .with((AccessRequest::dataset, AccessRequest::user))
        .filter(AccessRequest::waiting() & AccessRequest::decided_by(visitor))
        .order_by(AccessRequest::created_at.asc())
        .order_by(AccessRequest::id.asc())
        .paginate(PER_PAGE)
        .await?;

    Ok(waiting.map(for_owner))
}

/// What was answered about the datasets of this person, the newest first.
pub async fn answered_by(visitor: &Visitor) -> laravel::Result<Paginator<Value>> {
    let answered = AccessRequest::query()
        .with((AccessRequest::dataset, AccessRequest::user))
        .filter(AccessRequest::decision.is_not_null() & AccessRequest::decided_by(visitor))
        .order_by(AccessRequest::decided_at.desc())
        .order_by(AccessRequest::id.desc())
        .paginate(PER_PAGE)
        .await?;

    Ok(answered.map(for_owner))
}

fn for_owner(request: AccessRequest) -> Value {
    let person = request.user.as_ref();
    let is_staff = Visitor::in_browser(person.cloned()).is_staff();

    json!({
        "id": request.id,
        "name": person.map(|person| &person.name),
        "email": person.map(|person| &person.email),
        "is_staff": is_staff,
        "reason": request.reason,
        "terms": request.terms,
        "terms_accepted_at": request.terms_accepted_at,
        "created_at": request.created_at,
        "decision": request.decision,
        "answer": request.answer,
        "decided_at": request.decided_at,
        "dataset": request.dataset.as_ref().map(named),
    })
}

/// What this person has asked for and what became of it, the newest first. A dataset that they cannot find any more is
/// not named.
pub async fn sent_by(visitor: &Visitor) -> laravel::Result<Paginator<Value>> {
    let sent = AccessRequest::query()
        .filter(AccessRequest::sent_by(visitor))
        .order_by(AccessRequest::created_at.desc())
        .order_by(AccessRequest::id.desc())
        .paginate(PER_PAGE)
        .await?;
    let ids: Vec<Uuid> = sent.items().iter().map(|request| request.id).collect();
    let waiting = AccessRequest::query()
        .filter(AccessRequest::id.is_in(ids) & AccessRequest::waiting())
        .pluck(AccessRequest::id)
        .await?;
    let asked: Vec<Uuid> = sent.items().iter().filter_map(|request| request.dataset_id).collect();
    let found = Dataset::query()
        .filter(Dataset::id.is_in(asked) & Dataset::found_by(visitor))
        .get()
        .await?;

    Ok(sent.map(|request| {
        let state = match request.decision {
            Some(AccessDecision::Granted) => "granted",
            Some(AccessDecision::Refused) => "refused",
            None if waiting.contains(&request.id) => "waiting",
            None => "ended",
        };
        let dataset = found.iter().find(|dataset| Some(dataset.id) == request.dataset_id);
        json!({
            "id": request.id,
            "state": state,
            "reason": request.reason,
            "terms": request.terms,
            "created_at": request.created_at,
            "answer": request.answer,
            "decided_at": request.decided_at,
            "dataset": dataset.map(named),
        })
    }))
}

fn named(dataset: &Dataset) -> Value {
    json!({ "id": dataset.id, "title": dataset.title })
}
