use geotrove_tables::{Filter, SummaryAsked, Test};
use laravel::auth::Auth;
use laravel::container::Inject;
use laravel::lang;
use laravel::prelude::*;
use laravel::str::Uuid;
use serde_json::Value;

use crate::http::handlers::embed;
use crate::models::{AccessLog, DatasetVersion, Presentation, Review, User};
use crate::policies::Visitor;
use crate::services::charts::{Asked, Charts};
use crate::services::large_files::LargeFiles;
use crate::services::{presentations, reviews};

/// The numbers of one chart of what is published, for those who may open its dataset. All others get what a chart gets
/// that does not exist.
pub async fn show(
    auth: Auth<User>,
    Params((id, part)): Params<(Uuid, String)>,
    charts: Inject<Charts>,
    files: Inject<LargeFiles>,
    request: Request,
) -> laravel::Result<Json<Value>> {
    let visitor = Visitor::of(&auth).await?;

    answered(&visitor, &Place::Published(id), &part, chosen(&request), charts, files).await
}

/// The same in a frame on another website, where everyone is a guest.
pub async fn framed(
    Params((id, part)): Params<(Uuid, String)>,
    charts: Inject<Charts>,
    files: Inject<LargeFiles>,
    request: Request,
) -> laravel::Result<Json<Value>> {
    embed::set_language(&request).await?;
    let guest = Visitor::in_browser(None);

    answered(&guest, &Place::Published(id), &part, chosen(&request), charts, files).await
}

/// The same for the draft that this person reviews. They get what a guest would.
pub async fn of_review(
    auth: Auth<User>,
    Params((id, part)): Params<(Uuid, String)>,
    charts: Inject<Charts>,
    files: Inject<LargeFiles>,
    request: Request,
) -> laravel::Result<Json<Value>> {
    let visitor = Visitor::of(&auth).await?;

    answered(&visitor, &Place::Review(id), &part, chosen(&request), charts, files).await
}

/// The value in the address that the reader chose. Read as it is written, because Laravel trims what it reads, and a
/// value matches only with its spaces.
fn chosen(request: &Request) -> Option<String> {
    let mut pairs = form_urlencoded::parse(request.uri().query()?.as_bytes());

    pairs
        .find(|(name, _)| name == "choice")
        .map(|(_, value)| value.into_owned())
}

/// Where someone reads a chart.
enum Place {
    Published(Uuid),
    Review(Uuid),
}

async fn answered(
    visitor: &Visitor,
    place: &Place,
    part: &str,
    choice: Option<String>,
    charts: Inject<Charts>,
    files: Inject<LargeFiles>,
) -> laravel::Result<Json<Value>> {
    let choice = choice.as_deref();
    let (presentation, question, version) = found_or_404(visitor, place, part, choice).await?;
    let asked = Asked::new(version.clone(), question)?;

    let answer = match asked.known().await? {
        Some(known) => known?,
        None => {
            let answer = charts.answer(files, presentation.author_id, asked).await;
            // Much can change while a reader waits. The same chart can name another version by now.
            let (_, _, now) = found_or_404(visitor, place, part, choice).await?;
            if now.id != version.id {
                return Err(laravel::abort(404));
            }
            answer?
        }
    };
    AccessLog::drawn(visitor, &version).await?;

    Ok(Json(answer))
}

/// The question of a chart of the content that this visitor reads there now, with its version, if they get it. A value
/// that they chose narrows it, if the list that they get holds that value.
async fn found_or_404(
    visitor: &Visitor,
    place: &Place,
    part: &str,
    choice: Option<&str>,
) -> laravel::Result<(Presentation, SummaryAsked, DatasetVersion)> {
    let (presentation, content) = match place {
        Place::Published(id) => {
            let presentation = Presentation::visible_or_own_or_404(visitor, *id).await?;
            let content = presentations::shown_to(visitor, &presentation).await?;
            (presentation, content.ok_or_else(|| laravel::abort(404))?)
        }
        Place::Review(id) => {
            let review = Review::waiting_or_404(visitor, *id).await?;
            let (presentation, content, _) = reviews::draft_in(&review).await?;
            (presentation, content)
        }
    };
    let chart = content.charts().find(|chart| chart.id == part).cloned();
    let chart = chart.ok_or_else(|| laravel::abort(404))?;
    let mut question = chart.question;
    if let Some(value) = choice {
        // The same answer for a value that is not in the list and for a reader without a list.
        let list = content.choice.filter(|list| list.values.iter().any(|one| one == value));
        let Some(list) = list else {
            return Err(laravel::abort_with(422, lang::get!("This value cannot be chosen.")));
        };
        if let Some(column) = list.column_of(chart.version_id, question.layer) {
            question.filters.push(Filter {
                column: column.to_owned(),
                is: Test::Equal,
                value: Value::from(value),
            });
        }
    }
    let version = DatasetVersion::query()
        .filter(DatasetVersion::id.eq(chart.version_id))
        .first()
        .await?
        .ok_or_else(|| laravel::abort(404))?;

    Ok((presentation, question, version))
}
