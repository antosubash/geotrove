//! Who runs the platform. Being an administrator gives no right to any dataset.

use laravel::auth::policy;

use super::Visitor;
use super::visitor::Through;

pub struct AdminPolicy;

#[policy]
impl AdminPolicy {
    /// Open the administration screens and use them.
    pub fn administer(visitor: &Visitor) -> bool {
        // A new way in has to decide here whether it may be used for administration.
        match visitor.through() {
            Through::Browser => visitor.account().is_some_and(|user| user.is_admin),
        }
    }
}
