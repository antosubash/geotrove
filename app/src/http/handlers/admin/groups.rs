//! Groups of people. An administrator learns how many datasets a group can open, and never which.

use laravel::inertia::{self, Page, props};
use laravel::lang;
use laravel::prelude::*;
use laravel::validation::invalid;
use serde_json::json;

use super::PER_PAGE;
use crate::models::{Dataset, Group, GroupMember, User};
use crate::services::{accounts, groups};
use crate::validation::Storable;

#[laravel::input]
// `administrators_only` has already checked who asks.
#[validate(authenticated)]
pub struct Name {
    #[validate(required, max_length(255), Storable)]
    name: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct NewMember {
    #[transform(lowercase)]
    #[validate(required, email, max_length(255), Storable)]
    email: String,
}

pub async fn index() -> laravel::Result<Page> {
    let groups = Group::query()
        .with_count(Group::members)
        .order_by(Group::name.asc())
        .paginate(PER_PAGE)
        .await?
        .map(|group| json!({ "id": group.id, "name": group.name, "members": group.members.count() }));

    Ok(inertia::render("admin/groups/index", props! { groups }))
}

pub async fn store(Valid(form): Valid<Name>) -> laravel::Result<Redirect> {
    let group = groups::create(&form.name).await?;

    Ok(redirect!(show, group.id).with(
        "status",
        lang::get!("The group “:name” is there. Add people to it.", name = group.name),
    ))
}

pub async fn show(admin: Authenticated<User>, Params(id): Params<i64>) -> laravel::Result<Page> {
    let group = group_or_404(id).await?;
    let members = GroupMember::query()
        .with(GroupMember::user)
        .filter(GroupMember::group_id.eq(group.id))
        .order_by(GroupMember::id.asc())
        .paginate(PER_PAGE)
        .await?
        .map(|member| {
            json!({
                "id": member.user.id,
                "name": member.user.name,
                "email": member.user.email,
                "is_self": member.user.id == admin.id,
                "is_disabled": member.user.disabled_at.is_some(),
            })
        });
    let reaches = Dataset::query().filter(Dataset::reached_by(&group)).count().await?;

    Ok(inertia::render(
        "admin/groups/show",
        props! {
            "group" => json!({ "id": group.id, "name": group.name }),
            members,
            reaches,
        },
    ))
}

pub async fn update(
    admin: Authenticated<User>,
    Params(id): Params<i64>,
    Valid(form): Valid<Name>,
) -> laravel::Result<Redirect> {
    let group = group_or_404(id).await?;
    groups::rename(&admin, group.id, &form.name).await?;

    Ok(Redirect::back().with("status", lang::get!("Saved.")))
}

pub async fn destroy(admin: Authenticated<User>, Params(id): Params<i64>) -> laravel::Result<Redirect> {
    let group = group_or_404(id).await?;
    groups::delete(&admin, group.id).await?;

    Ok(redirect!(index).with(
        "status",
        lang::get!("The group “:name” has been deleted.", name = group.name),
    ))
}

pub async fn add_member(
    admin: Authenticated<User>,
    Params(id): Params<i64>,
    Valid(form): Valid<NewMember>,
) -> laravel::Result<Redirect> {
    let group = group_or_404(id).await?;
    let Some(person) = accounts::confirmed(&form.email).await? else {
        invalid!(email => lang::get!("Nobody has confirmed an account with this address yet."));
    };
    groups::add(&admin, group.id, &person).await?;

    Ok(Redirect::back().with("status", lang::get!(":name is now in this group.", name = person.name)))
}

pub async fn remove_member(
    admin: Authenticated<User>,
    Params((id, person)): Params<(i64, i64)>,
) -> laravel::Result<Redirect> {
    let group = group_or_404(id).await?;
    let person = accounts::found_or_404(person).await?;
    groups::remove(&admin, group.id, &person).await?;

    Ok(Redirect::back().with(
        "status",
        lang::get!(":name is no longer in this group.", name = person.name),
    ))
}

/// The database counts up to what fits an i64, so the rest is not found either.
async fn group_or_404(id: i64) -> laravel::Result<Group> {
    let id = u64::try_from(id).map_err(|_| laravel::abort(404))?;

    Group::find(id).await?.ok_or_else(|| laravel::abort(404))
}
