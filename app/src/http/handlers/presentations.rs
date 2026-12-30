use laravel::auth::Auth;
use laravel::container::Inject;
use laravel::db::Condition;
use laravel::inertia::{self, Page, props};
use laravel::lang;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::validation::invalid;
use serde_json::{Value, json};

use crate::http::handlers::shared_links;
use crate::models::{Dataset, Presentation, PresentationKind, Project, User};
use crate::policies::Visitor;
use crate::services::large_files::LargeFiles;
use crate::services::tiles::Tiles;
use crate::services::{
    presentation_checks, presentation_newer, presentation_reach, presentations, projects, publishing, reviews,
    showcase, stac,
};
use crate::settings::Reviewers;
use crate::validation::Storable;

const PER_PAGE: u64 = 20;

#[laravel::input]
#[validate(authenticated)]
pub struct NewPresentation {
    #[validate(required)]
    kind: PresentationKind,
    #[validate(required, max_length(255), Storable)]
    title: String,
    /// A dataset that a map starts with.
    #[validate(label = "dataset")]
    dataset: Option<Uuid>,
}

#[laravel::input]
#[validate(anyone)]
pub struct Setting {
    open: bool,
}

#[laravel::input]
#[validate(anyone)]
pub struct Publishing {
    #[validate(required)]
    project: Uuid,
    /// The one that the author was shown.
    #[validate(required)]
    revision: i32,
    /// The author has seen who gets it, and what they will miss.
    #[serde(default)]
    confirmed: bool,
    /// The author sends it to the reviewers, who get the draft, in case someone has to look at it first.
    #[serde(default)]
    review: bool,
    #[validate(max_length(1000), Storable)]
    review_note: Option<String>,
}

/// What an author types to find a dataset for their map.
#[laravel::query]
pub struct Search {
    #[default]
    q: String,
    /// The collection whose photos the author looks through.
    #[default]
    collection: Option<Uuid>,
}

/// The visitor's own ones, published or not.
pub async fn index(auth: Auth<User>) -> laravel::Result<Page> {
    let visitor = Visitor::of(&auth).await?;
    let list = Presentation::query()
        .filter(Presentation::written_by(&visitor))
        .order_by(Presentation::updated_at.desc())
        .order_by(Presentation::id.desc())
        .paginate(PER_PAGE)
        .await?
        .map(|presentation| {
            json!({
                "id": presentation.id,
                "kind": presentation.kind,
                "title": presentation.draft["title"],
                // The route of the picture asks whether the author may still open the dataset.
                "picture": presentation.draft_content().ok().and_then(|draft| showcase::picture_of(&presentation, &draft)),
                "updated_at": presentation.updated_at,
                "published_at": presentation.published_at,
            })
        });

    Ok(inertia::render(
        "presentations/index",
        props! { "presentations" => list },
    ))
}

pub async fn store(
    auth: Auth<User>,
    user: Authenticated<User>,
    Valid(form): Valid<NewPresentation>,
) -> laravel::Result<Redirect> {
    let presentation = match form.dataset.filter(|_| form.kind == PresentationKind::Map) {
        Some(id) => {
            let visitor = Visitor::of(&auth).await?;
            let dataset = Dataset::seen_or_404(&visitor, id).await?;
            let Some(version) = presentations::addable(&visitor, &dataset).await? else {
                return Err(laravel::abort(404));
            };
            presentations::start_with(&user, form.title, &version).await?
        }
        None => presentations::create(&user, form.kind, form.title).await?,
    };

    Ok(redirect!(edit, presentation.id))
}

/// What is published, as this visitor gets it.
pub async fn show(
    auth: Auth<User>,
    Params(id): Params<Uuid>,
    tiles: Inject<Tiles>,
    files: Inject<LargeFiles>,
) -> laravel::Result<Response> {
    let visitor = Visitor::of(&auth).await?;
    let presentation = Presentation::visible_or_own_or_404(&visitor, id).await?;
    let shown = presentations::shown_to(&visitor, &presentation).await?;
    let (Some(content), Some(project_id)) = (shown, presentation.project_id) else {
        return Ok(redirect!(edit, id).into_response());
    };
    let author = User::find_or_fail(presentation.author_id).await?;
    let sources = presentations::sources(&visitor, &content).await?;
    let maps = presentations::maps(&visitor, &content, &tiles, &files).await?;
    let photos = presentations::photos(&visitor, &content).await?;
    let is_author = has(&presentation, Presentation::written_by(&visitor)).await?;
    let can_take_down = has(&presentation, Presentation::taken_down_by(&visitor)).await?;
    let everyone = Visitor::in_browser(None);
    let for_everyone = has(&presentation, Presentation::visible_to(&everyone)).await?;
    if for_everyone {
        shared_links::name(&content.title, &content.summary);
    }
    let embed = for_everyone.then(|| format!("{}/embed/presentations/{}", stac::home(), presentation.id));

    Ok(inertia::render(
        "presentations/show",
        props! {
            "presentation" => json!({
                "id": presentation.id,
                "kind": presentation.kind,
                "author": author.name,
                "published_at": presentation.published_at,
                // Nothing if the author may not open the project any more.
                "project": projects::named(&visitor, project_id).await?,
            }),
            content,
            sources,
            maps,
            photos,
            is_author,
            can_take_down,
            embed,
            // The author can change that: everyone could see the project, but not this.
            "review" => if is_author { reviews::last_of_presentation(&presentation).await? } else { None },
            "waits_for_everyone" => is_author && publishing::waits_for_everyone(&presentation).await?,
        },
    )
    .into_response())
}

async fn has(presentation: &Presentation, condition: Condition) -> laravel::Result<bool> {
    Presentation::query()
        .filter(Presentation::id.eq(presentation.id) & condition)
        .exists()
        .await
}

/// The draft, for its author. A dataset that they may not open any more is missing in `sources` and `tables`.
pub async fn edit(
    auth: Auth<User>,
    Params(id): Params<Uuid>,
    Query(search): Query<Search>,
    tiles: Inject<Tiles>,
    files: Inject<LargeFiles>,
) -> laravel::Result<Page> {
    let visitor = Visitor::of(&auth).await?;
    let presentation = Presentation::drafted_or_404(&visitor, id).await?;
    let content = presentation.draft_content()?;
    // The page asks for these again while the author works, each only when it needs it.
    let sources = {
        let (visitor, content) = (visitor.clone(), content.clone());
        inertia::lazy(async move || presentations::sources(&visitor, &content).await)
    };
    let tables = {
        let (visitor, content) = (visitor.clone(), content.clone());
        inertia::lazy(async move || presentations::tables(&visitor, &content).await)
    };
    let newer = {
        let (visitor, content) = (visitor.clone(), content.clone());
        let (tiles, files) = (tiles.clone(), files.clone());
        inertia::lazy(async move || presentation_newer::offers(&visitor, &content, &tiles, &files).await)
    };
    let maps = {
        let (visitor, content) = (visitor.clone(), content.clone());
        inertia::lazy(async move || presentations::maps(&visitor, &content, &tiles, &files).await)
    };
    let review = {
        let presentation = presentation.clone();
        inertia::lazy(async move || reviews::last_of_presentation(&presentation).await)
    };
    let photos = {
        let (visitor, content) = (visitor.clone(), content.clone());
        inertia::lazy(async move || presentations::photos(&visitor, &content).await)
    };
    let collections = {
        let (visitor, words) = (visitor.clone(), search.q.clone());
        inertia::optional(async move || presentations::collections(&visitor, &words).await)
    };
    let photo_choices = {
        let visitor = visitor.clone();
        inertia::optional(async move || match search.collection {
            Some(collection) => presentations::photo_choices(&visitor, collection).await,
            None => Ok(Value::Null),
        })
    };
    let table_choices = {
        let (visitor, words) = (visitor.clone(), search.q.clone());
        inertia::optional(async move || presentations::table_choices(&visitor, &words).await)
    };
    let choices = inertia::optional(async move || presentations::choices(&visitor, &search.q).await);

    Ok(inertia::render(
        "presentations/edit",
        props! {
            "presentation" => json!({
                "id": presentation.id,
                "kind": presentation.kind,
                "revision": presentation.revision,
                "published_at": presentation.published_at,
                "open_to_assistants": presentation.open_to_assistants,
            }),
            content,
            sources => sources,
            tables => tables,
            maps => maps,
            newer => newer,
            choices => choices,
            review => review,
            photos => photos,
            collections => collections,
            photo_choices => photo_choices,
            table_choices => table_choices,
        },
    ))
}

/// Saves the draft. The answer holds it as it is stored, with the ids that its new parts have got.
pub async fn draft(
    auth: Auth<User>,
    Params(id): Params<Uuid>,
    tiles: Inject<Tiles>,
    files: Inject<LargeFiles>,
    request: Request,
) -> laravel::Result<Json<Value>> {
    // Check access before the content, or a wrong one would answer something other than 404.
    let visitor = Visitor::of(&auth).await?;
    let presentation = Presentation::drafted_or_404(&visitor, id).await?;
    let change = presentation_checks::read(request.content().or_abort(400)?)?;
    let saved = presentations::save(&visitor, &presentation, change, &tiles, &files).await?;

    Ok(Json(json!({ "revision": saved.revision, "content": saved.draft })))
}

/// Only for the browser: no assistant may open a draft to itself.
pub async fn assistants(auth: Auth<User>, Params(id): Params<Uuid>, request: Request) -> laravel::Result<Redirect> {
    let visitor = Visitor::of(&auth).await?;
    Presentation::writable_or_404(&visitor, id).await?;
    let form = request.validate::<Setting>().await?;
    presentations::open_to_assistants(&visitor, id, form.open).await?;

    Ok(Redirect::back())
}

/// The page where an author chooses a project and reads who then gets what.
pub async fn confirm(auth: Auth<User>, Params(id): Params<Uuid>) -> laravel::Result<Page> {
    let visitor = Visitor::of(&auth).await?;
    let presentation = Presentation::writable_or_404(&visitor, id).await?;
    let content = presentation.draft_content()?;
    let used = presentation_reach::used_in(&visitor, &content).await?;
    let projects: Vec<_> = Project::query()
        .filter(Project::contributed_by(&visitor))
        .order_by(Project::name.asc())
        .order_by(Project::id.asc())
        .get()
        .await?
        .iter()
        .map(|project| {
            let missing: Vec<_> = (0..used.len())
                .filter(|index| !used[*index].reaches(project, presentation.author_id))
                .collect();
            json!({
                "id": project.id,
                "name": project.name,
                "access": project.access,
                // The places in `used` of what not all who see the project can open.
                "missing": missing,
            })
        })
        .collect();
    let current = match presentation.project_id {
        Some(project_id) => projects::named(&visitor, project_id).await?,
        None => None,
    };

    Ok(inertia::render(
        "presentations/publish",
        props! {
            "presentation" => json!({
                "id": presentation.id,
                "kind": presentation.kind,
                "title": content.title,
                "revision": presentation.revision,
                "published_at": presentation.published_at,
            }),
            // To look for characters that nobody sees, which a program could have written.
            "draft" => &content,
            // Where it is published now, if the author may still open that.
            "project" => current,
            projects,
            used,
            "reviewers" => reviews::reviewers().await?.as_ref().map(Reviewers::group),
            "review" => reviews::last_of_presentation(&presentation).await?,
        },
    ))
}

pub async fn publish(auth: Auth<User>, Params(id): Params<Uuid>, request: Request) -> laravel::Result<Redirect> {
    let visitor = Visitor::of(&auth).await?;
    Presentation::writable_or_404(&visitor, id).await?;
    let is_published = publish_as_asked(&visitor, id, request).await?;

    Ok(if is_published {
        redirect!(show, id).with("status", lang::get!("Published."))
    } else {
        redirect!(edit, id).with(
            "status",
            lang::get!("Sent for review. Everyone gets it once someone has approved it."),
        )
    })
}

/// Publishes what the form names, or sends it to the reviewers. Returns whether it is published. The caller has checked
/// that the visitor may write it.
pub(super) async fn publish_as_asked(visitor: &Visitor, id: Uuid, request: Request) -> laravel::Result<bool> {
    let form = request.validate::<Publishing>().await?;
    if !form.confirmed {
        invalid!(confirmed => lang::get!("Confirm that these people may see it."));
    }
    if form.review {
        publishing::send(visitor, id, form.project, form.revision, form.review_note.as_deref()).await
    } else {
        publishing::publish(visitor, id, form.project, form.revision).await?;
        Ok(true)
    }
}

/// For its author, who keeps the draft, and for the owner of the project, who sees nothing of it afterwards.
pub async fn take_down(auth: Auth<User>, Params(id): Params<Uuid>) -> laravel::Result<Redirect> {
    let visitor = Visitor::of(&auth).await?;
    let presentation = Presentation::matching_or_404(id, Presentation::taken_down_by(&visitor)).await?;
    let is_author = has(&presentation, Presentation::written_by(&visitor)).await?;
    publishing::take_down(&visitor, id).await?;

    let next = match presentation.project_id {
        Some(project_id) if !is_author => redirect!(super::projects::show, project_id),
        _ => redirect!(edit, id),
    };

    Ok(next.with(
        "status",
        lang::get!("Taken down. Only its author has it now, as a draft."),
    ))
}

pub async fn destroy(auth: Auth<User>, Params(id): Params<Uuid>) -> laravel::Result<Redirect> {
    let visitor = Visitor::of(&auth).await?;
    let presentation = Presentation::writable_or_404(&visitor, id).await?;
    presentations::delete(&visitor, id).await?;

    Ok(redirect!(index).with(
        "status",
        lang::get!("“:name” has been deleted.", name = presentation.draft_content()?.title),
    ))
}
