//! Finds the groups that someone can give access to.

use laravel::db;
use laravel::validation::invalid;

use crate::models::Group;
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
