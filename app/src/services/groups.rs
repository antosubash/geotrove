//! Finds the groups that someone can give access to, and lets administrators change them.

use laravel::db;
use laravel::model::{create, row, update};
use laravel::validation::invalid;
use serde_json::{Value, json};

use crate::models::{AccessLog, Action, Change, Dataset, Details, Grant, Group, GroupMember, ProjectMember, User, Way};
use crate::policies::Visitor;

/// What someone reads who names a group that does not exist, or one that they may not share with.
const NOT_OFFERED: &str = "There is no group with this name that you can share with.";

/// The names of the groups that this visitor can choose.
pub async fn offered(visitor: &Visitor) -> laravel::Result<Vec<String>> {
    let groups = Group::query()
        .filter(Group::offered_to(visitor))
        .order_by(Group::name.asc())
        .get()
        .await?;

    Ok(groups.into_iter().map(|group| group.name).collect())
}

/// The group that a form names. One that the visitor may not share with answers like one that does not exist.
pub async fn chosen(visitor: &Visitor, name: Option<&str>) -> laravel::Result<Group> {
    let group = Group::query()
        .filter(Group::name.eq(name.unwrap_or_default()) & Group::offered_to(visitor))
        .first()
        .await?;

    match group {
        Some(group) => Ok(group),
        None => invalid!(group => NOT_OFFERED),
    }
}

/// The answer to a form whose group was deleted while its access was being stored. The same if the owner deleted the dataset
/// or the project meanwhile, which they know.
pub fn gone_is_refused<T>(stored: laravel::Result<T>) -> laravel::Result<T> {
    match stored {
        Err(error) if db::is_foreign_key_violation(&error) => invalid!(group => NOT_OFFERED),
        stored => stored,
    }
}

const NAME_TAKEN: &str = "There is a group with this name already.";

/// Lets nobody else change the group, or share something new with it, until the transaction ends. So the record of a change
/// misses no dataset that is shared at the same time.
async fn held_or_404(id: u64) -> laravel::Result<Group> {
    let group = Group::query().filter(Group::id.eq(id)).lock_for_update();

    group.first().await?.ok_or_else(|| laravel::abort(404))
}

/// Writes a change to the log of every dataset that the group can open at this moment, where its owner sees it. Who
/// joined before that is in `reaching`.
async fn record(admin: &User, group: &Group, change: Change) -> laravel::Result<()> {
    let details = Details {
        by: admin.name.clone(),
        change,
    };
    let datasets = Dataset::query()
        .filter(Dataset::reached_by(group))
        .pluck(Dataset::id)
        .await?;
    // PostgreSQL takes only so many values in one statement.
    for some in datasets.chunks(1000) {
        let lines = some.iter().map(|dataset_id| {
            row!(AccessLog {
                user_id: admin.id,
                dataset_id: *dataset_id,
                action: Action::GroupChange,
                through: Way::Browser,
                details: details.clone(),
            })
        });
        AccessLog::insert(lines).await?;
    }
    tracing::info!(
        group.id = group.id,
        by = admin.id,
        datasets = datasets.len(),
        "group changed"
    );

    Ok(())
}

/// People tell groups apart by their names, so spaces that a page would not show do not count.
fn tidy(name: &str) -> String {
    name.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn taken_is_refused<T>(stored: laravel::Result<T>) -> laravel::Result<T> {
    match stored {
        Err(error) if db::is_unique_violation(&error) => invalid!(name => NAME_TAKEN),
        stored => stored,
    }
}

pub async fn create(name: &str) -> laravel::Result<Group> {
    taken_is_refused(create!(Group { name: tidy(name) }).await)
}

pub async fn rename(admin: &User, id: u64, name: &str) -> laravel::Result<()> {
    let name = tidy(name);
    let renamed = db::transaction(async |_| {
        let mut group = held_or_404(id).await?;
        if group.name == name {
            return Ok(());
        }
        let change = Change::GroupRenamed {
            group: name.clone(),
            before: group.name.clone(),
        };
        update!(group { name: name.clone() }).await?;
        record(admin, &group, change).await
    })
    .await;

    taken_is_refused(renamed)
}

/// Deletes the group, and with it all access that it was given.
pub async fn delete(admin: &User, id: u64) -> laravel::Result<()> {
    db::transaction(async |_| {
        let group = held_or_404(id).await?;
        let change = Change::GroupDeleted {
            group: group.name.clone(),
        };
        // Afterwards the group reaches nothing any more.
        record(admin, &group, change).await?;
        group.delete().await
    })
    .await?;

    Ok(())
}

/// Lets someone open all that the group can. Administrators cannot do that for themselves: they would see private data
/// without giving a reason.
pub async fn add(admin: &User, id: u64, person: &User) -> laravel::Result<()> {
    if person.id == admin.id {
        invalid!(email => "You cannot add yourself. Ask another administrator.");
    }
    db::transaction(async |_| {
        let group = held_or_404(id).await?;
        let membership = GroupMember::group_id.eq(id) & GroupMember::user_id.eq(person.id);
        if GroupMember::query().filter(membership).exists().await? {
            invalid!(email => format!("{} is already in this group.", person.name));
        }
        create!(GroupMember {
            group_id: id,
            user_id: person.id,
            added_by: admin.name.clone(),
        })
        .await?;
        let change = Change::MemberAdded {
            group: group.name.clone(),
            person: person.name.clone(),
            email: person.email.clone(),
        };
        record(admin, &group, change).await
    })
    .await
}

pub async fn remove(admin: &User, id: u64, person: &User) -> laravel::Result<()> {
    db::transaction(async |_| {
        let group = held_or_404(id).await?;
        let removed = GroupMember::query()
            .filter(GroupMember::group_id.eq(id) & GroupMember::user_id.eq(person.id))
            .delete()
            .await?;
        if removed == 0 {
            return Err(laravel::abort(404));
        }
        let change = Change::MemberRemoved {
            group: group.name.clone(),
            person: person.name.clone(),
            email: person.email.clone(),
        };
        record(admin, &group, change).await
    })
    .await
}

/// The groups that can open a dataset at this moment, with everyone in them and who added them. For the owner of the
/// dataset: someone may have joined long before the group could open it, when no log was there to write that to.
pub async fn reaching(dataset: &Dataset) -> laravel::Result<Vec<Value>> {
    let shared = Grant::dataset_id.eq(dataset.id) & Grant::group_id.is_not_null();
    let mut ids: Vec<_> = Grant::query().filter(shared).pluck(Grant::group_id).await?;
    if let Some(project_id) = dataset.project_id {
        let members = ProjectMember::project_id.eq(project_id) & ProjectMember::group_id.is_not_null();
        ids.extend(
            ProjectMember::query()
                .filter(members)
                .pluck(ProjectMember::group_id)
                .await?,
        );
    }
    let candidates = Group::query()
        .filter(Group::id.is_in(ids.into_iter().flatten().collect::<Vec<_>>()))
        .order_by(Group::name.asc())
        .get()
        .await?;

    let mut groups = Vec::new();
    for group in candidates {
        let reached = Dataset::id.eq(dataset.id) & Dataset::reached_by(&group);
        if !Dataset::query().filter(reached).exists().await? {
            continue;
        }
        let members: Vec<_> = GroupMember::query()
            .with(GroupMember::user)
            .filter(GroupMember::group_id.eq(group.id))
            .order_by(GroupMember::id.asc())
            .get()
            .await?
            .iter()
            .map(|member| {
                json!({
                    "name": member.user.name,
                    "email": member.user.email,
                    "added_by": member.added_by,
                    "added_at": member.created_at,
                })
            })
            .collect();
        groups.push(json!({ "name": group.name, "members": members }));
    }

    Ok(groups)
}
