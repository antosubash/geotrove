//! Finds the groups that someone can give access to.

use crate::models::{Group, User};
use crate::policies::Visitor;

/// What someone reads who names a group that does not exist, or one that they may not share with.
pub const NOT_OFFERED: &str = "There is no group with this name that you can share with.";

/// The names of the groups that this person can choose.
pub async fn offered(person: &User) -> laravel::Result<Vec<String>> {
    let groups = Group::query()
        .filter(Group::offered_to(&Visitor::in_browser(Some(person.clone()))))
        .order_by(Group::name.asc())
        .get()
        .await?;

    Ok(groups.into_iter().map(|group| group.name).collect())
}

/// The group with this name. One that the person may not share with answers like one that does not exist.
pub async fn named(name: &str, person: &User) -> laravel::Result<Option<Group>> {
    Group::query()
        .filter(Group::name.eq(name) & Group::offered_to(&Visitor::in_browser(Some(person.clone()))))
        .first()
        .await
}
