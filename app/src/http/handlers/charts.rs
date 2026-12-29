use laravel::auth::Auth;
use laravel::container::Inject;
use laravel::prelude::*;
use laravel::str::Uuid;
use serde_json::Value;

use crate::models::presentation::Chart;
use crate::models::{AccessLog, DatasetVersion, Presentation, User};
use crate::policies::Visitor;
use crate::services::charts::{Asked, Charts};
use crate::services::large_files::LargeFiles;
use crate::services::presentations;

/// The numbers of one chart of what is published, for those who may open its dataset. All others get what a chart gets
/// that does not exist.
pub async fn show(
    auth: Auth<User>,
    Params((id, part)): Params<(Uuid, String)>,
    charts: Inject<Charts>,
    files: Inject<LargeFiles>,
) -> laravel::Result<Json<Value>> {
    let visitor = Visitor::of(&auth).await?;
    let (presentation, chart, version) = found_or_404(&visitor, id, &part).await?;
    let asked = Asked::new(version.clone(), chart.question)?;

    let answer = match asked.known().await? {
        Some(known) => known?,
        None => {
            let answer = charts.answer(files, presentation.author_id, asked).await;
            // Much can change while a reader waits. The same chart can name another version by now.
            let (_, chart, _) = found_or_404(&visitor, id, &part).await?;
            if chart.version_id != version.id {
                return Err(laravel::abort(404));
            }
            answer?
        }
    };
    AccessLog::drawn(&visitor, &version).await?;

    Ok(Json(answer))
}

/// A chart of what is published now, with its version, if this visitor gets it.
async fn found_or_404(
    visitor: &Visitor,
    id: Uuid,
    part: &str,
) -> laravel::Result<(Presentation, Chart, DatasetVersion)> {
    let presentation = Presentation::visible_or_own_or_404(visitor, id).await?;
    let published = presentation.published_content()?.ok_or_else(|| laravel::abort(404))?;
    let content = presentations::shown_to(visitor, published).await?;
    let chart = content.charts().find(|chart| chart.id == part).cloned();
    let chart = chart.ok_or_else(|| laravel::abort(404))?;
    let version = DatasetVersion::query()
        .filter(DatasetVersion::id.eq(chart.version_id))
        .first()
        .await?
        .ok_or_else(|| laravel::abort(404))?;

    Ok((presentation, chart, version))
}
