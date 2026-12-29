//! Maps, stories and dashboards for programs. Saving a draft is the page's handler.

use laravel::auth::Auth;
use laravel::container::Inject;
use laravel::http::{Created, NoContent};
use laravel::pagination::Paginator;
use laravel::prelude::*;
use laravel::str::Uuid;
use serde_json::{Value, json};

use crate::http::handlers::presentations::publish_as_asked;
use crate::models::{Presentation, User};
use crate::policies::Visitor;
use crate::services::large_files::LargeFiles;
use crate::services::tiles::Tiles;
use crate::services::{presentation_checks, presentations, projects, publishing};

const PER_PAGE: u64 = 50;

/// What is published for the visitor, and their own drafts.
pub async fn index(auth: Auth<User>) -> laravel::Result<Json<Paginator<Value>>> {
    let visitor = Visitor::of(&auth).await?;
    let list = Presentation::query()
        .filter(Presentation::visible_to(&visitor) | Presentation::written_by(&visitor))
        .order_by(Presentation::updated_at.desc())
        .order_by(Presentation::id.desc())
        .paginate(PER_PAGE)
        .await?;

    Ok(Json(list.map(|presentation| {
        // Without a publication it is listed only for its author, so the draft's title is theirs to see.
        let content = presentation.published.as_ref().unwrap_or(&presentation.draft);

        json!({
            "id": presentation.id,
            "kind": presentation.kind,
            "title": content["title"],
            "published_at": presentation.published_at,
        })
    })))
}

/// What is published, as this visitor gets it. Its author gets no content while nothing is published.
pub async fn show(auth: Auth<User>, Params(id): Params<Uuid>) -> laravel::Result<Json<Value>> {
    let visitor = Visitor::of(&auth).await?;
    let presentation = Presentation::visible_or_own_or_404(&visitor, id).await?;
    let content = presentations::shown_to(&visitor, &presentation).await?;
    let author = User::find_or_fail(presentation.author_id).await?;
    let (project, sources, photos) = match (&content, presentation.project_id) {
        (Some(content), Some(project_id)) => (
            projects::named(&visitor, project_id).await?,
            presentations::sources(&visitor, content).await?,
            presentations::photos(&visitor, content).await?,
        ),
        _ => Default::default(),
    };

    Ok(Json(json!({
        "id": presentation.id,
        "kind": presentation.kind,
        "author": author.name,
        "published_at": presentation.published_at,
        "project": project,
        "content": content,
        "sources": sources,
        "photos": photos,
    })))
}

/// The draft, with the revision that a change of it has to name.
pub async fn draft(auth: Auth<User>, Params(id): Params<Uuid>) -> laravel::Result<Json<Value>> {
    let visitor = Visitor::of(&auth).await?;
    let presentation = Presentation::drafted_or_404(&visitor, id).await?;

    Ok(Json(json!({
        "id": presentation.id,
        "kind": presentation.kind,
        "revision": presentation.revision,
        "published_at": presentation.published_at,
        "content": presentation.draft_content()?,
    })))
}

pub async fn store(
    auth: Auth<User>,
    user: Authenticated<User>,
    tiles: Inject<Tiles>,
    files: Inject<LargeFiles>,
    request: Request,
) -> laravel::Result<Created<Value>> {
    let visitor = Visitor::of(&auth).await?;
    let new = presentation_checks::read_new(request.content().or_abort(400)?)?;
    let made = presentations::create_from(&visitor, &user, new, &tiles, &files).await?;

    Ok(Created(
        json!({ "id": made.id, "revision": made.revision, "content": made.draft }),
    ))
}

/// Answers whether it is published, or waits for a reviewer.
pub async fn publish(auth: Auth<User>, Params(id): Params<Uuid>, request: Request) -> laravel::Result<Json<Value>> {
    // Check access before the form, or a wrong form would answer something other than 404.
    let visitor = Visitor::of(&auth).await?;
    Presentation::writable_or_404(&visitor, id).await?;
    let published = publish_as_asked(&visitor, id, request).await?;

    Ok(Json(json!({ "published": published })))
}

pub async fn take_down(auth: Auth<User>, Params(id): Params<Uuid>) -> laravel::Result<NoContent> {
    let visitor = Visitor::of(&auth).await?;
    Presentation::matching_or_404(id, Presentation::taken_down_by(&visitor)).await?;
    publishing::take_down(&visitor, id).await?;

    Ok(NoContent)
}

pub async fn destroy(auth: Auth<User>, Params(id): Params<Uuid>) -> laravel::Result<NoContent> {
    let visitor = Visitor::of(&auth).await?;
    Presentation::writable_or_404(&visitor, id).await?;
    presentations::delete(&visitor, id).await?;

    Ok(NoContent)
}
