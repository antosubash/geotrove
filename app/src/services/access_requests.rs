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
use crate::models::{AccessDecision, AccessRequest, Dataset, Grant, GrantRole, Invitation, User};
use crate::policies::Visitor;
use crate::services::contact;
use crate::services::invitations::{self, Offer, Reply};
use crate::services::language::Language;
use crate::settings;

/// How long someone waits after a refusal before they can ask for the same dataset again.
const DAYS_AFTER_REFUSAL: i64 = 30;

/// How long the owner has to answer someone without an account, whose name and address go after that.
const DAYS_FOR_GUESTS: i64 = 90;

/// How many requests a page lists.
const PER_PAGE: u64 = 20;

/// What someone sends to ask for access.
pub struct New<'a> {
    pub reason: &'a str,
    /// The terms that they have read, word for word.
    pub terms: Option<&'a str>,
    pub accepted: bool,
    /// Whoever has no account.
    pub guest: Option<Guest<'a>>,
}

pub struct Guest<'a> {
    pub name: &'a str,
    pub email: &'a str,
    pub language: Language,
    /// Counts what comes from it.
    pub network: String,
}

/// Where someone who can only find a dataset stands with it.
#[derive(Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Standing {
    /// They have no account, and can give a name and an address instead.
    Guest,
    /// The same while no email could reach them.
    Login,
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
        return Ok(if feature::value(settings::mail_server).await?.is_none() {
            Standing::Login
        } else if contact::reachable_owner(dataset).await?.is_none() {
            Standing::Unreachable
        } else {
            Standing::Guest
        });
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
            Standing::Open | Standing::Guest => {}
            Standing::Login => {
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
        let user_id = visitor.account().map(|person| person.id);
        let guest = new.guest.filter(|_| user_id.is_none());

        let has_terms = dataset.terms.is_some();
        if has_terms && !new.accepted {
            invalid!(accepted => lang::get!("Accept the terms to ask for access."));
        }
        if has_terms && new.terms != dataset.terms.as_deref() {
            invalid!(accepted => lang::get!("The owner has changed the terms in the meantime. Read them again."));
        }
        let (limit, sender) = match (user_id, &guest) {
            (Some(id), _) => (
                feature::value(settings::access_requests_per_day).await?,
                format!("access-requests:{id}"),
            ),
            (None, Some(guest)) => (
                feature::value(settings::guest_access_requests_per_day).await?,
                format!("guest-access-requests:{}", guest.network),
            ),
            (None, None) => return Err(laravel::abort(422)),
        };
        if let Some(limit) = limit {
            let asked = rate_limit::attempt(&sender, Limit::per_day(limit.get())).await?;
            if asked.is_err() {
                if guest.is_some() {
                    invalid!(reason => lang::get!("Many requests came from your network lately. Try again in a few hours."));
                }
                invalid!(reason => lang::get!("You have asked for many datasets lately. Try again in a few hours."));
            }
        }

        // One that lost its dataset for a while would count as waiting again.
        end_lost(dataset_id).await?;
        // They read the same as after a first request, because the address may be someone else's.
        if let Some(guest) = &guest
            && has_asked(dataset_id, guest.email).await?
        {
            return Ok(());
        }
        let request = create!(AccessRequest {
            dataset_id: dataset_id,
            user_id: user_id,
            name: guest.as_ref().map(|guest| guest.name.to_owned()),
            email: guest.as_ref().map(|guest| guest.email.to_owned()),
            language: guest.as_ref().map(|guest| guest.language.code().to_owned()),
            reason: new.reason,
            terms: dataset.terms.clone(),
            terms_accepted_at: has_terms.then(laravel::now),
        })
        .await?;

        TellAboutRequest { request_id: request.id }.dispatch().await?;

        Ok(())
    })
    .await
}

/// Whether a request from this address waits, or was refused lately.
async fn has_asked(dataset_id: Uuid, email: &str) -> laravel::Result<bool> {
    let refused_after = laravel::now().minus(DAYS_AFTER_REFUSAL.days());
    let refused = AccessRequest::decision.eq(AccessDecision::Refused) & AccessRequest::decided_at.gt(refused_after);
    let theirs =
        AccessRequest::dataset_id.eq(dataset_id) & AccessRequest::user_id.is_null() & AccessRequest::email.eq(email);

    AccessRequest::query()
        .filter(theirs & (AccessRequest::unanswered() | refused))
        .exists()
        .await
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
        // Nobody with an account, and no address any more, means that it was answered long ago.
        let person = request.user().first().await?;
        let email = person.as_ref().map(|person| &person.email).or(request.email.as_ref());
        // The invitation before the dataset, as when it is accepted.
        if let Some(email) = email {
            invitations::hold(dataset_id, email).await?;
        }
        let dataset = Dataset::locked_or_404(dataset_id, Dataset::managed_by(visitor)).await?;
        // As it is now, and not as the page showed it.
        let still_waits =
            AccessRequest::id.eq(request.id) & AccessRequest::waiting() & AccessRequest::decided_by(visitor);
        let Some(mut request) = AccessRequest::query().filter(still_waits).first().await? else {
            invalid!(decision => lang::get!("This request did not wait any more. Nothing has changed."));
        };
        match (decision, &person, email) {
            (AccessDecision::Granted, Some(person), _) => {
                // An open one would later set its own end date.
                invitations::close(dataset_id, &person.email).await?;
                Grant::give(dataset_id, person.id, GrantRole::Viewer, expires_at).await?;
            }
            // Only whoever reads that mailbox gets in.
            (AccessDecision::Granted, None, Some(email)) => {
                let (role, access_until) = with_what_they_have(dataset_id, email, expires_at).await?;
                let offer = Offer {
                    dataset: &dataset,
                    owner: visitor.account().ok_or_else(gone)?,
                    role,
                    access_until,
                };
                let reply = Reply {
                    text: answer,
                    language: request.language.as_deref(),
                };
                // On the heap, because one transaction in another needs more stack than a debug build has.
                Box::pin(invitations::answer_with(email, offer, reply)).await?;
            }
            (AccessDecision::Granted, None, None) => return Err(gone()),
            (AccessDecision::Refused, ..) => {}
        }
        update!(request {
            decision: Some(decision),
            answer: answer.map(str::to_owned),
            decided_at: laravel::now(),
        })
        .await?;
        if let (AccessDecision::Granted, Some(person)) = (decision, &person) {
            // They may have asked without their account too.
            end_for(dataset_id, person).await?;
        }

        TellAboutAnswer { request_id: request.id }.dispatch().await
    })
    .await?;

    Ok(())
}

/// What to offer an address, whose reader may have access or an invitation already. The owner does not learn that from the
/// request, so the answer takes nothing away: editors keep what they have, and viewers the later end date.
/// One grant cannot hold both, so an editor whose access ends sooner than the owner grants now keeps the sooner date.
async fn with_what_they_have(
    dataset_id: Uuid,
    email: &str,
    until: Option<Timestamp>,
) -> laravel::Result<(GrantRole, Option<Timestamp>)> {
    let grants = Grant::query()
        .filter(Grant::dataset_id.eq(dataset_id) & Grant::active() & Grant::user.exists_where(User::email.eq(email)))
        .get()
        .await?;
    let lasts = Invitation::access_until.is_null() | Invitation::access_until.gt(laravel::now());
    let invitations = Invitation::query()
        .filter(Invitation::dataset_id.eq(dataset_id) & Invitation::email.eq(email) & Invitation::open() & lasts)
        .get()
        .await?;
    let has = grants.iter().map(|grant| (grant.role, grant.expires_at)).chain(
        invitations
            .iter()
            .map(|invitation| (invitation.role, invitation.access_until)),
    );

    Ok(
        has.fold((GrantRole::Viewer, until), |best, other| match (best.0, other.0) {
            (GrantRole::Editor, GrantRole::Viewer) => best,
            (GrantRole::Viewer, GrantRole::Editor) => other,
            // Without an end date, it lasts the longest.
            _ => (best.0, best.1.zip(other.1).map(|(one, two)| one.max(two))),
        }),
    )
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

/// The same for all datasets, because nothing runs on the day on which one becomes public. It also ends what nobody has
/// answered to someone without an account.
pub async fn end_old() -> laravel::Result<()> {
    let too_old = laravel::now().minus(DAYS_FOR_GUESTS.days());
    let of_guests = AccessRequest::user_id.is_null() & AccessRequest::created_at.lt(too_old);

    end_those(!AccessRequest::waiting() | of_guests).await
}

/// Removes the names and addresses of people without an account from what was decided before this moment, but not while
/// a refused address still has to wait.
pub async fn forget_guests(before: Timestamp) -> laravel::Result<()> {
    let before = before.min(laravel::now().minus(DAYS_AFTER_REFUSAL.days()).into());
    let decided = AccessRequest::user_id.is_null() & AccessRequest::decided_at.lt(before);
    update!(AccessRequest::query().filter(decided & AccessRequest::email.is_not_null()) {
        name: None::<String>,
        email: None::<String>,
        language: None::<String>,
    })
    .await?;

    Ok(())
}

async fn end_those(lost: Condition) -> laravel::Result<()> {
    let lost = lost & AccessRequest::unanswered();
    update!(AccessRequest::query().filter(lost) {
        ended_at: laravel::now()
    })
    .await?;

    Ok(())
}

/// Ends the requests of someone who got access in another way, also one that came without the account.
pub async fn end_for(dataset_id: Uuid, person: &User) -> laravel::Result<()> {
    end_those(AccessRequest::dataset_id.eq(dataset_id) & AccessRequest::user_id.eq(person.id)).await?;
    end_for_guest(dataset_id, &person.email).await
}

/// Ends the request that came from this address without an account.
pub async fn end_for_guest(dataset_id: Uuid, email: &str) -> laravel::Result<()> {
    let theirs = AccessRequest::user_id.is_null() & AccessRequest::email.eq(email);

    end_those(AccessRequest::dataset_id.eq(dataset_id) & theirs).await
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
        "name": person.map(|person| &person.name).or(request.name.as_ref()),
        "email": person.map(|person| &person.email).or(request.email.as_ref()),
        // Nobody has confirmed what they gave.
        "is_guest": request.user_id.is_none(),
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
