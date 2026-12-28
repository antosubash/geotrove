//! What people say about photos that they can see, and what those who check the collection decide about it.

use std::collections::BTreeSet;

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
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::jobs::{TellAboutReport, TellAboutWaitingReports, TellReporter};
use crate::models::{
    AccessLog, Action, Dataset, Deed, Grant, GrantRole, GroupMember, Image, ImageReport, ImageState, Reason,
    ReportNotice, User, Verdict,
};
use crate::policies::Visitor;
use crate::services::checking;
use crate::services::images::lock_status;
use crate::services::language::Language;
use crate::services::large_files::LargeFiles;
use crate::settings;

/// How many reports the page gets at once.
const LISTED: u64 = 30;

/// How many of their own reports a person gets on one page.
const PER_PAGE: u64 = 20;

/// What someone says about a photo.
pub struct New<'a> {
    pub reason: Reason,
    pub note: Option<&'a str>,
    /// Where someone without an account wants to learn what becomes of it.
    pub email: Option<&'a str>,
    pub language: Language,
    /// Counts the reports of people without an account.
    pub network: String,
}

/// Stores a report. One about something private hides the photo from the same moment on, unless someone has looked at
/// this copy after such a report before, and kept it.
pub async fn report(visitor: &Visitor, image: &Image, new: New<'_>) -> laravel::Result<bool> {
    let New { reason, note, .. } = new;
    let (image_id, user_id) = (image.id, visitor.account().map(|reporter| reporter.id));
    let has_mail_server = feature::value(settings::mail_server).await?.is_some();
    // Whoever has an account finds the outcome on a page.
    let email = new.email.filter(|_| user_id.is_none() && has_mail_server);

    db::transaction(async |_| {
        // Whoever decides, covers or deletes holds these too, so none can overlook this report, and two that are the
        // same come one after the other.
        Dataset::locked_or_404(image.dataset_id, Dataset::visible_to(visitor)).await?;
        lock_status(image.version_id).await?;
        let image = Image::query()
            .filter(Image::id.eq(image_id) & Image::visible_to(visitor))
            .first()
            .await?
            .ok_or_else(|| laravel::abort(404))?;
        let hides = reason.is_urgent() && !was_kept(&image).await?;
        // One from before the photo was covered again may hide nothing, and must not stop one that does.
        let is_same = ImageReport::image_id.eq(image_id)
            & ImageReport::user_id.eq(user_id)
            & ImageReport::reason.eq(reason)
            & ImageReport::hides.eq(hides);
        // Without an account, nobody can tell whether it was the same person.
        if user_id.is_some() && ImageReport::query().filter(is_same & is_open()).exists().await? {
            invalid!(reason => lang::get!("You have reported this already. Someone will look at it."));
        }
        let (limit, sender) = match user_id {
            Some(id) => (
                feature::value(settings::reports_per_day).await?,
                format!("reports:{id}"),
            ),
            None => (
                feature::value(settings::guest_reports_per_day).await?,
                format!("guest-reports:{}", new.network),
            ),
        };
        if let Some(limit) = limit {
            let asked = rate_limit::attempt(&sender, Limit::per_day(limit.get())).await?;
            if asked.is_err() {
                if user_id.is_none() {
                    invalid!(reason => lang::get!("Many photos were reported from your network lately. Try again in a few hours."));
                }
                invalid!(reason => lang::get!("You have reported many photos lately. Try again in a few hours."));
            }
        }
        let is_hidden = Image::query()
            .filter(Image::id.eq(image_id) & Image::is_hidden_by_report())
            .exists()
            .await?;
        let report = create!(ImageReport {
            dataset_id: image.dataset_id,
            image_id: image.id,
            user_id: user_id,
            reason: reason,
            hides: hides,
            note: note.map(str::to_owned),
            email: email.map(str::to_owned),
            language: email.map(|_| new.language.code().to_owned()),
        })
        .await?;
        // Once for each photo. `tell` takes care of the other reports, and of these if no email got through.
        if hides && !is_hidden {
            for checker in checkers_of(image.dataset_id).await? {
                // Whoever reports a photo of their own collection knows.
                if Some(checker) != user_id {
                    TellAboutReport {
                        report_id: report.id,
                        user_id: checker,
                    }
                    .dispatch()
                    .await?;
                }
            }
        }
        Ok(hides)
    })
    .await
}

/// Who may check a collection: its owner, and the people and groups that it is shared with to edit. Whether that still
/// holds is for the access rules, when the email is sent.
async fn checkers_of(dataset_id: Uuid) -> laravel::Result<BTreeSet<u64>> {
    let edits = Grant::dataset_id.eq(dataset_id) & Grant::role.eq(GrantRole::Editor) & Grant::active();
    let grants = Grant::query().filter(edits).get().await?;
    let groups: Vec<u64> = grants.iter().filter_map(|grant| grant.group_id).collect();
    let members = GroupMember::query().filter(GroupMember::group_id.is_in(groups));

    let mut checkers: BTreeSet<u64> = grants.iter().filter_map(|grant| grant.user_id).collect();
    checkers.extend(members.pluck(GroupMember::user_id).await?);
    checkers.extend(Dataset::find(dataset_id).await?.map(|dataset| dataset.owner_id));

    Ok(checkers)
}

/// Sends one email to each person for whom reports wait that they were not told about. The answer says how many people were
/// asked for: each job looks itself whether there is news. Whatever could not be sent comes up again a day later.
pub async fn tell() -> laravel::Result<usize> {
    let datasets: Vec<Uuid> = ImageReport::query()
        .filter(is_open() & ImageReport::image_id.is_not_null())
        .pluck(ImageReport::dataset_id)
        .await?;

    let mut people = BTreeSet::new();
    for dataset_id in datasets.into_iter().collect::<BTreeSet<_>>() {
        people.extend(checkers_of(dataset_id).await?);
    }
    for user_id in &people {
        TellAboutWaitingReports { user_id: *user_id }.dispatch().await?;
    }

    Ok(people.len())
}

/// The reports that wait for this person and are news to them. What they reported themselves is none.
pub async fn news_for(visitor: &Visitor, person: &User) -> laravel::Result<Vec<Uuid>> {
    // The email about a hidden photo may still be on its way.
    let is_late = ImageReport::hides.eq(false) | ImageReport::created_at.lt(laravel::now().minus(10.minutes()));
    let is_own = ImageReport::user_id.is_not_null() & ImageReport::user_id.eq(person.id);
    let is_known = ImageReport::notices.exists_where(ReportNotice::user_id.eq(person.id));

    ImageReport::query()
        .filter(waiting_for(visitor) & is_late & !is_own & !is_known)
        .pluck(ImageReport::id)
        .await
}

/// Notes that this person got an email about these reports. Without a mail server it only went to a log.
pub async fn mark_told(person: &User, reports: &[Uuid]) -> laravel::Result<()> {
    if feature::value(settings::mail_server).await?.is_none() {
        return Ok(());
    }
    let user_id = i64::try_from(person.id)?;
    let now: Timestamp = laravel::now().into();
    for report_id in reports {
        // It may have been deleted since, with its collection, or another job was faster.
        db::query!(
            "INSERT INTO report_notices (report_id, user_id, created_at)
             SELECT id, {user_id}, {now} FROM image_reports WHERE id = {report_id}
             ON CONFLICT DO NOTHING"
        )
        .insert()
        .await?;
    }

    Ok(())
}

/// Whether someone has kept the copy that is shown now after such a report. A newer copy shows something else.
async fn was_kept(image: &Image) -> laravel::Result<bool> {
    let Some(run) = image.current_run_id else {
        return Ok(false);
    };

    ImageReport::query()
        .filter(
            ImageReport::image_id.eq(image.id)
                & ImageReport::reason.is_in([Reason::Private, Reason::Offensive])
                & ImageReport::kept_run_id.eq(run),
        )
        .exists()
        .await
}

/// Nobody has decided yet.
pub fn is_open() -> Condition {
    ImageReport::decision.is_null()
}

/// The reports that wait for this person.
pub fn waiting_for(visitor: &Visitor) -> Condition {
    ImageReport::checked_by(visitor) & is_open() & ImageReport::image_id.is_not_null()
}

pub async fn count_waiting(visitor: &Visitor, dataset: Option<&Dataset>) -> laravel::Result<u64> {
    let mut reports = waiting_for(visitor);
    if let Some(dataset) = dataset {
        reports &= ImageReport::dataset_id.eq(dataset.id);
    }

    ImageReport::query().filter(reports).count().await
}

/// Those that hide a photo, then those about rights, the oldest first. Only the first ones.
async fn in_order(reports: Condition) -> laravel::Result<Vec<ImageReport>> {
    ImageReport::query()
        .with(ImageReport::dataset)
        .with(ImageReport::image)
        .filter(reports)
        .order_by(ImageReport::hides.desc())
        .order_by(db::raw!("reason = 'rights'").desc())
        .order_by(ImageReport::created_at.asc())
        .order_by(ImageReport::id.asc())
        .limit(LISTED)
        .get()
        .await
}

/// The first reports that wait for this person.
pub async fn list(visitor: &Visitor, dataset_id: Option<Uuid>) -> laravel::Result<Vec<Value>> {
    let mut reports = waiting_for(visitor);
    if let Some(id) = dataset_id {
        reports &= ImageReport::dataset_id.eq(id);
    }
    let reports = in_order(reports).await?;

    Ok(reports
        .iter()
        .filter_map(|report| {
            // Not one that was deleted a moment ago.
            let image = report.image.as_ref()?;
            let is_owner = visitor.account().is_some_and(|user| user.id == report.dataset.owner_id);
            Some(json!({
                "id": report.id,
                "reason": report.reason,
                "hides": report.hides,
                "note": report.note,
                "created_at": report.created_at,
                "dataset": { "id": report.dataset.id, "title": report.dataset.title },
                "is_owner": is_owner,
                "photo": {
                    "id": image.id,
                    // Which can say who or what is on it.
                    "name": is_owner.then_some(&image.name),
                    "run": image.current_run_id,
                    "taken_at": image.taken_at,
                    "state": image.state,
                    "withheld": image.withheld_at.is_some(),
                },
            }))
        })
        .collect())
}

/// The first reports of all collections, for administrators, and how many there are. They see who owns the collection, but
/// neither its title nor the name of the file.
pub async fn overseen(visitor: &Visitor) -> laravel::Result<(u64, Vec<Value>)> {
    let waiting = ImageReport::query()
        .filter(ImageReport::overseen_by(visitor))
        .count()
        .await?;
    let reports = in_order(ImageReport::overseen_by(visitor)).await?;
    let owners: Vec<u64> = reports.iter().map(|report| report.dataset.owner_id).collect();
    let owners = User::query().filter(User::id.is_in(owners)).get().await?;

    let listed = reports
        .iter()
        .filter_map(|report| {
            let image = report.image.as_ref()?;
            let owner = owners.iter().find(|owner| owner.id == report.dataset.owner_id)?;
            Some(json!({
                "id": report.id,
                "reason": report.reason,
                "hides": report.hides,
                "note": report.note,
                "created_at": report.created_at,
                "owner": owner.name,
                "email": owner.email,
                "run": image.current_run_id,
                "withheld": image.withheld_at.is_some(),
            }))
        })
        .collect();

    Ok((waiting, listed))
}

/// Lets an administrator look at a reported photo. Its owner reads that in the access log, unless this person sees the
/// photo anyway.
pub async fn open(visitor: &Visitor, report: &ImageReport) -> laravel::Result<Image> {
    let gone = || laravel::abort(404);
    let admin = visitor.account().ok_or_else(gone)?;
    // The state again, because a new copy that nobody has checked may have come since.
    let image = Image::query()
        .filter(Image::id.eq(report.image_id.ok_or_else(gone)?) & Image::state.eq(ImageState::Checked))
        .first()
        .await?
        .ok_or_else(gone)?;
    let seen_anyway = Image::id.eq(image.id) & Image::visible_to(visitor);
    if Image::query().filter(seen_anyway).exists().await? {
        AccessLog::shown_photo(visitor, image.dataset_id).await?;
    } else {
        let photo = image.name.clone();
        let deed = Deed::ReportedPhotoOpened { photo };
        checking::record(visitor, admin, &image, Action::AdminOpenPhoto, deed).await?;
    }

    Ok(image)
}

/// The reports that this person has sent, the newest first. A collection is named only while they may see it.
pub async fn sent_by(visitor: &Visitor) -> laravel::Result<Paginator<Value>> {
    let sender = visitor.account().ok_or_else(|| laravel::abort(404))?;
    let sent = ImageReport::query()
        .filter(ImageReport::user_id.eq(sender.id))
        .order_by(ImageReport::created_at.desc())
        .order_by(ImageReport::id.desc())
        .paginate(PER_PAGE)
        .await?;
    let asked: Vec<Uuid> = sent.items().iter().map(|report| report.dataset_id).collect();
    let visible = Dataset::query()
        .filter(Dataset::id.is_in(asked) & Dataset::visible_to(visitor))
        .get()
        .await?;

    Ok(sent.map(|report| {
        let dataset = visible.iter().find(|dataset| dataset.id == report.dataset_id);
        json!({
            "id": report.id,
            "reason": report.reason,
            "hides": report.hides,
            "note": report.note,
            "created_at": report.created_at,
            "decision": report.decision,
            "decided_at": report.decided_at,
            "dataset": dataset.map(|dataset| json!({ "id": dataset.id, "title": dataset.title })),
        })
    }))
}

/// What the form can ask for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Choice {
    Keep,
    Withhold,
    Corrected,
    Delete,
}

/// Ends a report, and does with the photo what was decided. A photo that is withheld stays so whatever is decided here.
/// `run` names the copy that the person has looked at. If the photo was covered again since, they have to look at the
/// new one before others may see it.
pub async fn decide(
    visitor: &Visitor,
    report: &ImageReport,
    choice: Choice,
    run: Option<Uuid>,
    files: &LargeFiles,
) -> laravel::Result<()> {
    let decider = visitor.account().ok_or_else(|| laravel::abort(404))?;
    let image = match report.image_id {
        Some(id) if report.decision.is_none() => Image::find(id).await?.ok_or_else(is_decided)?,
        _ => return Err(is_decided()),
    };
    let verdict = match choice {
        Choice::Keep => Verdict::Keep,
        Choice::Withhold => Verdict::Withhold,
        Choice::Corrected => Verdict::Corrected,
        Choice::Delete => {
            let owned = Dataset::id.eq(report.dataset_id) & Dataset::managed_by(visitor);
            if !Dataset::query().filter(owned).exists().await? {
                invalid!(decision => lang::get!("Only the owner can delete a photo. Withhold it instead."));
            }
            // This ends all open reports about it.
            return Box::pin(checking::delete(visitor, &image, files)).await;
        }
    };

    db::transaction(async |_| {
        Dataset::locked_or_404(report.dataset_id, Dataset::judged_by(visitor)).await?;
        if verdict == Verdict::Withhold {
            // On the heap, because one transaction in another needs more stack than a debug build has.
            Box::pin(checking::withhold(visitor, &image, true, Dataset::judged_by(visitor))).await?;
        } else {
            lock_status(image.version_id).await?;
            let now = Image::find(image.id).await?.ok_or_else(is_decided)?;
            if now.current_run_id != run {
                return Err(is_decided());
            }
        }
        let still_open = ImageReport::query().filter(ImageReport::id.eq(report.id) & is_open());
        let ending = still_open.clone().get().await?;
        let ended = update!(still_open {
            email: None::<String>,
            language: None::<String>,
            decision: verdict,
            kept_run_id: run.filter(|_| verdict == Verdict::Keep),
            decided_by: decider.id,
            decided_at: laravel::now(),
        })
        .await?;
        if ended == 0 {
            return Err(is_decided());
        }
        Box::pin(tell_reporters(ending, verdict)).await
    })
    .await
}

fn is_decided() -> laravel::Error {
    laravel::abort_with(
        409,
        lang::get!("Someone else has decided about this report or covered the photo again. Reload the page."),
    )
}

/// Ends the reports about a photo that is being deleted. The rows stay, without the photo.
pub async fn close_for_deleted(image: &Image, decider_id: u64) -> laravel::Result<()> {
    let still_open = ImageReport::query().filter(ImageReport::image_id.eq(image.id) & is_open());
    let ending = still_open.clone().get().await?;
    update!(still_open {
        email: None::<String>,
        language: None::<String>,
        decision: Verdict::Deleted,
        decided_by: decider_id,
        decided_at: laravel::now(),
    })
    .await?;

    tell_reporters(ending, Verdict::Deleted).await
}

/// Sends an email about these reports, as they were before they ended, to whoever left an address with them. Laravel sends
/// the jobs after the commit, so if the queue fails just then, nobody is told. That is better than keeping the addresses.
async fn tell_reporters(ended: Vec<ImageReport>, verdict: Verdict) -> laravel::Result<()> {
    for report in ended {
        let Some(email) = report.email else { continue };
        TellReporter {
            email,
            language: report
                .language
                .as_deref()
                .and_then(Language::from_code)
                .unwrap_or(Language::En),
            dataset_id: report.dataset_id,
            verdict,
        }
        .dispatch()
        .await?;
    }

    Ok(())
}

/// What the form for a report needs to know. Those who check the photos get none, because they have other ways.
pub async fn form(visitor: &Visitor, can_edit: bool) -> laravel::Result<Option<Value>> {
    if can_edit {
        return Ok(None);
    }
    let as_guest = visitor.account().is_none();
    let contact = feature::value(settings::help_contact).await?;

    Ok(Some(json!({
        "as_guest": as_guest,
        // Without a mail server, nobody would get an answer.
        "asks_email": as_guest && feature::value(settings::mail_server).await?.is_some(),
        "contact": contact.as_ref().map(settings::HelpContact::text),
    })))
}
