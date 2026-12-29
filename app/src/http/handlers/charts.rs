use laravel::auth::Auth;
use laravel::container::Inject;
use laravel::prelude::*;
use laravel::str::Uuid;
use serde_json::Value;

use crate::models::presentation::Chart;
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
) -> laravel::Result<Json<Value>> {
    let visitor = Visitor::of(&auth).await?;

    answered(&visitor, &Place::Published(id), &part, charts, files).await
}

/// The same for the draft that this person reviews. They get what a guest would.
pub async fn of_review(
    auth: Auth<User>,
    Params((id, part)): Params<(Uuid, String)>,
    charts: Inject<Charts>,
    files: Inject<LargeFiles>,
) -> laravel::Result<Json<Value>> {
    let visitor = Visitor::of(&auth).await?;

    answered(&visitor, &Place::Review(id), &part, charts, files).await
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
    charts: Inject<Charts>,
    files: Inject<LargeFiles>,
) -> laravel::Result<Json<Value>> {
    let (presentation, chart, version) = found_or_404(visitor, place, part).await?;
    let asked = Asked::new(version.clone(), chart.question)?;

    let answer = match asked.known().await? {
        Some(known) => known?,
        None => {
            let answer = charts.answer(files, presentation.author_id, asked).await;
            // Much can change while a reader waits. The same chart can name another version by now.
            let (_, chart, _) = found_or_404(visitor, place, part).await?;
            if chart.version_id != version.id {
                return Err(laravel::abort(404));
            }
            answer?
        }
    };
    AccessLog::drawn(visitor, &version).await?;

    Ok(Json(answer))
}

/// A chart of the content that this visitor reads there now, with its version, if they get it.
async fn found_or_404(
    visitor: &Visitor,
    place: &Place,
    part: &str,
) -> laravel::Result<(Presentation, Chart, DatasetVersion)> {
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
    let version = DatasetVersion::query()
        .filter(DatasetVersion::id.eq(chart.version_id))
        .first()
        .await?
        .ok_or_else(|| laravel::abort(404))?;

    Ok((presentation, chart, version))
}
