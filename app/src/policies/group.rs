//! Which groups someone may give access to.

use laravel::db::Condition;
use laravel::model::Relation;

use super::{Through, Visitor};
use crate::models::{Group, GroupMember, User};

impl Group {
    /// The groups that someone is in at this moment.
    pub fn with_member(user: &User) -> Condition {
        Group::members.exists_where(GroupMember::user_id.eq(user.id))
    }

    /// The groups whose names this visitor learns and that they may share with: all of them for staff, and for others
    /// their own.
    pub fn offered_to(visitor: &Visitor) -> Condition {
        let nothing = Group::id.is_in(Vec::<u64>::new());

        match (visitor.account(), visitor.through()) {
            (Some(_), Through::Browser | Through::Script(_)) if visitor.is_staff() => !nothing,
            (Some(user), Through::Browser | Through::Script(_)) => Self::with_member(user),
            // Who gets access is for a person to decide.
            _ => nothing,
        }
    }
}
