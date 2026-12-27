use laravel::auth::{Auth, Authorizable};
use laravel::http::{Next, Request, Response, middleware};

use crate::models::User;
use crate::policies::{AdminPolicy, Visitor};

/// Everyone else gets the answer of a page that does not exist.
#[middleware]
pub async fn administrators_only(auth: Auth<User>, request: Request, next: Next) -> laravel::Result<Response> {
    if !Visitor::of(&auth).await?.can(AdminPolicy::administer, ()).await? {
        return Err(laravel::abort(404));
    }

    Ok(next.run(request).await)
}
