//! Who runs the platform. Being an administrator gives no right to any dataset.

use laravel::auth::policy;

use super::Visitor;
use super::visitor::Through;

pub struct AdminPolicy;

#[policy]
impl AdminPolicy {
    /// Open the administration screens and use them.
    pub fn administer(visitor: &Visitor) -> bool {
        // No token can open them: the person has to be there.
        match visitor.through() {
            Through::Browser => visitor.account().is_some_and(|user| user.is_admin),
            Through::Script(_) | Through::Assistant(_) => false,
        }
    }
}
