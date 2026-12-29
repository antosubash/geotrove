//! Finds the groups that someone can give access to, and lets administrators change them.

use laravel::db;
use laravel::lang;
use laravel::model::{create, row, update};
use laravel::str::Uuid;
use laravel::validation::invalid;

use crate::models::{AccessLog, Action, Dataset, Deed, Details, Group, GroupMember, User, Way};
use crate::policies::Visitor;

/// What someone reads who names a group that does not exist, or one that they may not share with.
fn not_offered() -> String {
    lang::get!("There is no group with this name that you can share with.")
}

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
        None => invalid!(group => not_offered()),
    }
}

/// The answer to a form whose group was deleted while its access was being stored. The same if the owner deleted the dataset
/// or the project meanwhile, which they know.
pub fn gone_is_refused<T>(stored: laravel::Result<T>) -> laravel::Result<T> {
    match stored {
        Err(error) if db::is_foreign_key_violation(&error) => invalid!(group => not_offered()),
        stored => stored,
    }
}

/// Lets nobody else change the group, or share something new with it, until the transaction ends. So the record of a change
/// misses no dataset that is shared at the same time.
async fn held_or_404(id: u64) -> laravel::Result<Group> {
    let group = Group::query().filter(Group::id.eq(id)).lock_for_update();

    group.first().await?.ok_or_else(|| laravel::abort(404))
}

/// Writes a change to the log of every dataset that the group can open at this moment, where its owner sees it. For those
/// who joined before that, there is `way_in`.
async fn record(admin: &User, group: &Group, deed: Deed) -> laravel::Result<()> {
    let details = Details {
        by: admin.name_and_address(),
        deed,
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
        Err(error) if db::is_unique_violation(&error) => {
            invalid!(name => lang::get!("There is a group with this name already."))
        }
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
        let deed = Deed::GroupRenamed {
            group: name.clone(),
            before: group.name.clone(),
        };
        update!(group { name: name.clone() }).await?;
        record(admin, &group, deed).await
    })
    .await;

    taken_is_refused(renamed)
}

/// Deletes the group, and with it all access that it was given.
pub async fn delete(admin: &User, id: u64) -> laravel::Result<()> {
    db::transaction(async |_| {
        let group = held_or_404(id).await?;
        let deed = Deed::GroupDeleted {
            group: group.name.clone(),
        };
        // Afterwards the group reaches nothing any more.
        record(admin, &group, deed).await?;
        group.delete().await
    })
    .await?;

    Ok(())
}

/// Lets someone open all that the group can. Administrators cannot do that for themselves: they would see private data
/// without giving a reason.
pub async fn add(admin: &User, id: u64, person: &User) -> laravel::Result<()> {
    if person.id == admin.id {
        invalid!(email => lang::get!("You cannot add yourself. Ask another administrator."));
    }
    db::transaction(async |_| {
        let group = held_or_404(id).await?;
        let membership = GroupMember::group_id.eq(id) & GroupMember::user_id.eq(person.id);
        if GroupMember::query().filter(membership).exists().await? {
            invalid!(email => lang::get!(":name is already in this group.", name = person.name));
        }
        create!(GroupMember {
            group_id: id,
            user_id: person.id,
            added_by: admin.name_and_address(),
        })
        .await?;
        let deed = Deed::MemberAdded {
            group: group.name.clone(),
            person: person.name.clone(),
            email: person.email.clone(),
        };
        record(admin, &group, deed).await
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
        let deed = Deed::MemberRemoved {
            group: group.name.clone(),
            person: person.name.clone(),
            email: person.email.clone(),
        };
        record(admin, &group, deed).await
    })
    .await
}

/// For the log of a dataset that someone opens: the group through which they can, and who added them to it. They may have
/// joined long before the group could open it, when there was no log to write that to.
pub async fn way_in(visitor: &Visitor, dataset_id: Uuid) -> laravel::Result<Option<Details>> {
    let Some(user) = visitor.account() else {
        return Ok(None);
    };
    let memberships = GroupMember::query()
        .with(GroupMember::group)
        .filter(GroupMember::user_id.eq(user.id) & GroupMember::added_by.is_not_null())
        .order_by(GroupMember::id.asc())
        .get()
        .await?;
    if memberships.is_empty() {
        return Ok(None);
    }
    // Not everyone in a group that reviews a dataset does that, or came in that way.
    let reviewed = Dataset::id.eq(dataset_id) & Dataset::reviewed_by(visitor);
    let reviews = Dataset::query().filter(reviewed).exists().await?;
    for membership in memberships {
        // Owners need no group.
        let others = Dataset::id.eq(dataset_id) & Dataset::owner_id.ne(user.id);
        let through_it = if reviews {
            Dataset::reached_by(&membership.group)
        } else {
            Dataset::shared_with(&membership.group)
        };
        let reached = others & through_it;
        if let Some(by) = &membership.added_by
            && Dataset::query().filter(reached).exists().await?
        {
            let group = membership.group.name.clone();
            return Ok(Some(Details {
                by: by.clone(),
                deed: Deed::ThroughGroup { group },
            }));
        }
    }

    Ok(None)
}
