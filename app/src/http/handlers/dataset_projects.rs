use laravel::auth::Auth;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::str::Uuid;
use serde_json::json;

use crate::models::{Dataset, Project, ProjectAccess, User};
use crate::policies::Visitor;
use crate::services::openness::{self, Wish};
use crate::services::projects;
use crate::services::proposals;
use crate::services::reviews;
use crate::settings::Reviewers;

/// The page where an owner chooses a project and who may see the dataset.
pub async fn edit(auth: Auth<User>, Params(id): Params<Uuid>) -> laravel::Result<Page> {
    let dataset = Dataset::managed_or_404(&auth, id).await?;
    let visitor = Visitor::of(&auth).await?;

    // Those that they may put it into.
    let projects = Project::query()
        .filter(Project::contributed_by(&visitor))
        .order_by(Project::name.asc())
        .order_by(Project::id.asc())
        .get()
        .await?;
    let may_open_further = dataset
        .project_id
        .is_none_or(|current| projects.iter().any(|project| project.id == current));
    let projects: Vec<_> = projects
        .iter()
        .map(|project| json!({ "id": project.id, "name": project.name, "access": project.access }))
        .collect();
    // Also if the owner of the dataset may not open it any more.
    let is_in_public_project = proposals::project_access(&dataset).await? == Some(ProjectAccess::Public);
    let current = match dataset.project_id {
        Some(project_id) => projects::named(&visitor, project_id).await?,
        None => None,
    };
    let (agreed_access, public_from) = dataset.agreed_now();
    let opening = openness::opening(&dataset).await?;

    Ok(inertia::render(
        "datasets/project",
        props! {
            "dataset" => json!({
                "id": dataset.id,
                "title": dataset.title,
                "agreed_access": agreed_access,
                "public_from": public_from,
                "on_request": dataset.is_on_request(),
                "terms": dataset.terms,
                "is_in_project": dataset.project_id.is_some(),
                "is_in_public_project": is_in_public_project,
                "is_reviewed": dataset.reviewed_at.is_some(),
            }),
            // Nothing if the owner of the dataset may not open the project any more.
            "project" => current,
            projects,
            may_open_further,
            opening,
            // The group that looks at what goes to everyone, if there is one.
            "reviewers" => reviews::reviewers().await?.as_ref().map(Reviewers::group),
            "review" => reviews::last(&dataset, None).await?,
        },
    ))
}

pub async fn update(auth: Auth<User>, Params(id): Params<Uuid>, request: Request) -> laravel::Result<Redirect> {
    // Check access before the form, or a wrong form would answer something other than 404.
    Dataset::managed_or_404(&auth, id).await?;
    let wish = request.validate::<Wish>().await?;
    let message = openness::change(&Visitor::of(&auth).await?, id, wish).await?;

    Ok(redirect!(edit, id).with("status", message))
}
