//! Names and deletes projects.

use std::collections::BTreeMap;

use laravel::db;
use laravel::model::update;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::validation::invalid;
use serde_json::{Value, json};

use crate::http::handlers::datasets;
use crate::mail::HeldBackEmail;
use crate::models::{AgreedAccess, Dataset, Project, ProjectAccess, User};
use crate::policies::Visitor;
use crate::services::access_requests;
use crate::services::institute_brand;
use crate::services::language;
use crate::services::presentations;
use crate::services::reviews;

/// A project as pages name it, if the visitor may open it.
pub async fn named(visitor: &Visitor, id: Uuid) -> laravel::Result<Option<Value>> {
    let project = Project::query()
        .filter(Project::id.eq(id) & Project::visible_to(visitor))
        .first()
        .await?;

    Ok(project.map(|project| json!({ "id": project.id, "name": project.name, "access": project.access })))
}

/// Renames a project or opens it as far as `access` says. Nobody can ask any more for a dataset that this hides.
pub async fn change(project: &Project, name: String, access: ProjectAccess) -> laravel::Result<()> {
    let mut project = project.clone();
    db::transaction(async |_| {
        // From here on no dataset is put into the project.
        let held = Project::query().filter(Project::id.eq(project.id)).lock_for_update();
        project = held.first().await?.ok_or_else(|| laravel::abort(404))?;
        if let Some(reason) = reviews::blocks_project(&project, access).await? {
            invalid!(access => reason);
        }
        presentations::hold_back_unreviewed(&project, access).await?;
        if access != ProjectAccess::Public {
            reviews::end_publishing_in(project.id).await?;
        }
        update!(project {
            name: name.clone(),
            access: access,
        })
        .await?;
        let hidden = Dataset::project_id.eq(project.id) & Dataset::on_request.eq(true);
        for id in Dataset::query().filter(hidden).pluck(Dataset::id).await? {
            access_requests::end_lost(id).await?;
        }

        Ok(())
    })
    .await
}

/// Deletes a project and keeps its datasets, which are then held back. What their owners agreed to was meant for this
/// project: without one it would count alone, and could open a dataset to everyone. What is published in the project is
/// taken down, and its authors keep their drafts.
pub async fn delete(project: &Project) -> laravel::Result<()> {
    db::transaction(async |_| {
        // Whoever puts a dataset into the project right now waits here, and then finds no project.
        let Some(project) = Project::query()
            .filter(Project::id.eq(project.id))
            .lock_for_update()
            .first()
            .await?
        else {
            return Ok(());
        };
        let datasets = Dataset::query()
            .with(Dataset::owner)
            .filter(Dataset::project_id.eq(project.id))
            .order_by(Dataset::title.asc())
            // Or one that its owner takes out right now would be named in the email.
            .lock_for_update()
            .get()
            .await?;
        update!(Dataset::query().filter(Dataset::project_id.eq(project.id)) {
            project_id: None,
            agreed_access: None::<AgreedAccess>,
            public_from: None::<Timestamp>,
            on_request: false,
        })
        .await?;
        for dataset in &datasets {
            access_requests::end_lost(dataset.id).await?;
            reviews::end(dataset.id).await?;
        }
        reviews::end_for_project(project.id).await?;
        presentations::end_in_project(project.id).await?;

        institute_brand::show_in_emails().await?;
        // One email for each owner. Whoever deletes the project knows already.
        let mut titles: BTreeMap<&str, (&User, Vec<String>)> = BTreeMap::new();
        for dataset in &datasets {
            if dataset.owner_id != project.owner_id && dataset.owner.disabled_at.is_none() {
                titles
                    .entry(&dataset.owner.email)
                    .or_insert_with(|| (&dataset.owner, Vec::new()))
                    .1
                    .push(dataset.title.clone());
            }
        }
        for (email, (owner, titles)) in titles {
            laravel::mail::to(email)
                .locale(language::of_reader(Some(owner)).await?)
                .queue(HeldBackEmail {
                    app: laravel::config().app.name.clone(),
                    titles,
                    url: route!(datasets::index)?,
                })
                .await?;
        }

        project.delete().await?;

        Ok(())
    })
    .await
}
