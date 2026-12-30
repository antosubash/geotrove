use laravel::auth::Auth;
use laravel::inertia::{self, Page, props};
use laravel::lang;
use laravel::model::{create, row};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::validation::{Sometimes, invalid};
use serde_json::{Value, json};

use crate::http::handlers::catalog::{card, picture_of, shown_for};
use crate::http::handlers::shared_links;
use crate::models::grant::named;
use crate::models::{Dataset, DatasetVersion, Presentation, Project, ProjectAccess, ProjectMember, Role, User};
use crate::policies::Visitor;
use crate::services::{accounts, collections, deletions, groups, projects, showcase};
use crate::validation::Storable;

/// Datasets on one page of a project.
const PER_PAGE: u64 = 20;
/// Maps, stories and dashboards on one page of a project, besides the leading one.
const PRESENTATIONS: u64 = 10;

#[laravel::input]
#[validate(authenticated)]
pub struct NewProject {
    #[validate(required, max_length(255), Storable)]
    name: String,
}

/// Only what is sent changes, so that a page from before the project was closed cannot open it again with a new name.
#[laravel::input]
#[validate(anyone)]
pub struct Changes {
    #[validate(required, max_length(255), Storable)]
    name: Sometimes<String>,
    #[validate(required)]
    access: Sometimes<ProjectAccess>,
    #[validate(max_length(10_000), Storable)]
    about: Sometimes<Option<String>>,
    leading: Sometimes<Option<Uuid>>,
}

#[laravel::input]
#[validate(anyone)]
pub struct NewMember {
    #[transform(lowercase)]
    #[validate(required_without(group), prohibits(group), email, max_length(255))]
    email: Option<String>,
    /// The name of a group, instead of the address of a person.
    #[validate(max_length(255), Storable)]
    group: Option<String>,
    #[validate(required)]
    role: Role,
    /// The moment access ends. A form that asks for a date must send the end of that day where the owner is.
    expires_at: Option<Timestamp>,
}

/// The projects someone belongs to. Public ones of others are not listed here.
pub async fn index(user: Authenticated<User>, auth: Auth<User>) -> laravel::Result<Page> {
    let visitor = Visitor::of(&auth).await?;
    let found = Project::query()
        // Only the newest one that this visitor may open, for the picture.
        .with(Project::datasets.query(|datasets| {
            datasets
                .filter(Dataset::visible_to(&visitor) & Dataset::versions.exists_where(DatasetVersion::shown()))
                .order_by(Dataset::created_at.desc())
                .order_by(Dataset::id.desc())
                .limit(1)
        }))
        .filter(Project::belonging_to(&visitor))
        .order_by(Project::name.asc())
        .order_by(Project::id.asc())
        .get()
        .await?;
    let newest: Vec<Dataset> = found
        .iter()
        .flat_map(|project| project.datasets.iter().cloned())
        .collect();
    let shown = shown_for(&visitor, &newest).await?;
    let projects: Vec<_> = found
        .iter()
        .map(|project| {
            let of_it = newest.iter().find(|dataset| dataset.project_id == Some(project.id));
            json!({
                "picture": of_it.and_then(|dataset| shown.get(&dataset.id)).and_then(picture_of),
                "id": project.id,
                "name": project.name,
                "access": project.access,
                "is_owner": project.owner_id == user.id,
            })
        })
        .collect();

    Ok(inertia::render("projects/index", props! { projects }))
}

/// Creates a project, which starts private to its owner.
pub async fn store(user: Authenticated<User>, Valid(form): Valid<NewProject>) -> laravel::Result<Redirect> {
    let project = create!(Project {
        name: form.name,
        owner_id: user.id,
        access: ProjectAccess::Private,
    })
    .await?;

    Ok(redirect!(show, project.id))
}

pub async fn show(auth: Auth<User>, Params(id): Params<Uuid>) -> laravel::Result<Page> {
    let project = Project::visible_or_404(&auth, id).await?;
    let visitor = Visitor::of(&auth).await?;
    let is_owner = Project::query()
        .filter(Project::id.eq(id) & Project::managed_by(&visitor))
        .exists()
        .await?;
    let owner = User::find_or_fail(project.owner_id).await?;

    // Without those that the visitor may not see, also in the count. Not even the owner learns about them.
    let datasets = Dataset::query()
        .with(Dataset::owner)
        .filter(Dataset::project_id.eq(id) & Dataset::visible_to(&visitor))
        .order_by(Dataset::created_at.desc())
        .order_by(Dataset::id.desc())
        .paginate(PER_PAGE)
        .await?;
    let shown = shown_for(&visitor, datasets.items()).await?;
    let datasets = datasets.map(|dataset| card(&dataset, &shown, true));
    // The leading one counts only while it is published here, and only for who may see it.
    let here = Presentation::project_id.eq(id) & Presentation::visible_to(&visitor);
    let leading = match project.leading_presentation_id {
        Some(leading) => {
            let found = Presentation::query().filter(Presentation::id.eq(leading) & here);
            found.first().await?
        }
        None => None,
    };
    let mut others = Presentation::query().filter(Presentation::project_id.eq(id) & Presentation::visible_to(&visitor));
    if let Some(leading) = &leading {
        others = others.filter(Presentation::id.ne(leading.id));
    }
    let others = others
        .order_by(Presentation::published_at.desc())
        .order_by(Presentation::id.desc())
        .paginate(PRESENTATIONS)
        .page_name("shown")
        .await?;
    let mut cards = showcase::cards(&visitor, others.items()).await?.into_iter();
    let presentations = others.map(|_| cards.next().unwrap_or_default());
    // What the owner can choose from. They see all that is published here.
    let choices = if is_owner {
        showcase::choices(&visitor, id).await?
    } else {
        Vec::new()
    };
    let everyone = Visitor::in_browser(None);
    if Project::query()
        .filter(Project::id.eq(id) & Project::visible_to(&everyone))
        .exists()
        .await?
    {
        let about = project.about.as_deref().unwrap_or_default();
        shared_links::name(&project.name, &shared_links::plain(about));
    }
    let leading = showcase::cards(&visitor, leading.as_slice()).await?.pop();

    // Only the owner learns who else is in it.
    let (members, groups) = if is_owner {
        (members_of(id).await?, groups::offered(&visitor).await?)
    } else {
        (Vec::new(), Vec::new())
    };
    // What ends if they delete the project.
    let published = if is_owner {
        Presentation::query()
            .filter(Presentation::project_id.eq(id))
            .count()
            .await?
    } else {
        0
    };

    Ok(inertia::render(
        "projects/show",
        props! {
            "project" => json!({
                "id": project.id,
                "name": project.name,
                "access": project.access,
                "owner": owner.name,
                "about": project.about.unwrap_or_default(),
            }),
            is_owner,
            "photos_address" => collections::public_address(project.id).await?,
            datasets,
            leading,
            presentations,
            choices,
            "waiting" => showcase::waiting(&visitor, id).await?,
            members,
            groups,
            published,
        },
    ))
}

async fn members_of(project_id: Uuid) -> laravel::Result<Vec<Value>> {
    let members = ProjectMember::query()
        .with((ProjectMember::user, ProjectMember::group))
        .filter(ProjectMember::project_id.eq(project_id))
        .order_by(ProjectMember::id.asc())
        .get()
        .await?;

    Ok(members
        .iter()
        .map(|member| {
            let (name, email) = named(member.user.as_ref(), member.group.as_ref());
            json!({
                "id": member.id,
                "name": name,
                "email": email,
                "role": member.role,
                "expires_at": member.expires_at,
            })
        })
        .collect())
}

pub async fn update(auth: Auth<User>, Params(id): Params<Uuid>, request: Request) -> laravel::Result<Redirect> {
    // Check access before the form, or a wrong form would answer something other than 404.
    let project = Project::managed_or_404(&auth, id).await?;
    let form = request.validate::<Changes>().await?;
    // A save of the text alone must not write back a name or an access that has changed meanwhile.
    if form.name.present().is_some() || form.access.present().is_some() {
        let name = form.name.present().cloned().unwrap_or_else(|| project.name.clone());
        let access = form.access.present().copied().unwrap_or(project.access);
        projects::change(&project, name, access).await?;
    }
    let visitor = Visitor::of(&auth).await?;
    showcase::present(
        &visitor,
        &project,
        form.about.present().cloned(),
        form.leading.present().copied(),
    )
    .await?;

    Ok(redirect!(show, id).with("status", lang::get!("Saved.")))
}

pub async fn destroy(auth: Auth<User>, Params(id): Params<Uuid>) -> laravel::Result<Redirect> {
    let project = Project::managed_or_404(&auth, id).await?;
    projects::delete(&project).await?;

    Ok(redirect!(index).with("status", lang::get!("“:name” has been deleted.", name = project.name)))
}

/// Adds someone or a group, or changes their role and end date.
pub async fn add_member(auth: Auth<User>, Params(id): Params<Uuid>, request: Request) -> laravel::Result<Redirect> {
    let project = Project::managed_or_404(&auth, id).await?;
    let form = request.validate::<NewMember>().await?;
    if form.expires_at.is_some_and(|end| end <= laravel::now().into()) {
        invalid!(expires_at => lang::get!("Choose a date in the future."));
    }
    let Some(email) = &form.email else {
        // The rules of the form ask for one of the two.
        let group = groups::chosen(&Visitor::of(&auth).await?, form.group.as_deref()).await?;
        let added = ProjectMember::upsert(
            [row!(ProjectMember {
                project_id: id,
                group_id: group.id,
                role: form.role,
                expires_at: form.expires_at,
            })],
            (ProjectMember::project_id, ProjectMember::group_id),
            (ProjectMember::role, ProjectMember::expires_at),
        )
        .await;
        groups::gone_is_refused(added)?;

        return Ok(Redirect::back().with("status", lang::get!(":name is now in this project.", name = group.name)));
    };
    let Some(person) = accounts::confirmed(email).await? else {
        invalid!(email => lang::get!("Nobody has confirmed an account with this address yet."));
    };
    if person.id == project.owner_id {
        invalid!(email => lang::get!("You own this project, so you already have access."));
    }

    // One statement, so that doing it twice at once does not fail.
    let added = ProjectMember::upsert(
        [row!(ProjectMember {
            project_id: id,
            user_id: person.id,
            role: form.role,
            expires_at: form.expires_at,
        })],
        (ProjectMember::project_id, ProjectMember::user_id),
        (ProjectMember::role, ProjectMember::expires_at),
    )
    .await;
    deletions::gone_is_404(added)?;

    Ok(Redirect::back().with(
        "status",
        lang::get!(":name is now a member of this project.", name = person.name),
    ))
}

/// Their own datasets stay in the project, as they agreed to.
pub async fn remove_member(auth: Auth<User>, Params((id, member)): Params<(Uuid, i64)>) -> laravel::Result<Redirect> {
    Project::managed_or_404(&auth, id).await?;
    // The database counts up to what fits an i64, so take one and refuse the rest as not found.
    let member = u64::try_from(member).map_err(|_| laravel::abort(404))?;
    let removed = ProjectMember::query()
        .filter(ProjectMember::id.eq(member) & ProjectMember::project_id.eq(id))
        .delete()
        .await?;
    if removed == 0 {
        return Err(laravel::abort(404));
    }

    Ok(Redirect::back().with("status", lang::get!("The member has been removed.")))
}
