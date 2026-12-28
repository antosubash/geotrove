use laravel::auth::Auth;
use laravel::http::{Method, Next, Response, middleware};
use laravel::lang;
use laravel::prelude::*;

use crate::http::handlers::two_step;
use crate::models::User;
use crate::services::accounts;

/// While the setting `require_two_step` is on, a person whose password alone signs them in goes no further than the
/// pages that change that. Their tokens wait too, or a token made earlier would be a way around it.
///
/// It answers before anything is looked up, so it says nothing about a dataset.
#[middleware]
pub async fn require_two_step(auth: Auth<User>, request: Request, next: Next) -> laravel::Result<Response> {
    let must_set_up = match auth.user().await? {
        Some(user) => accounts::must_set_up_two_step(&user).await?,
        None => false,
    };
    if !must_set_up {
        return Ok(next.run(request).await);
    }

    if auth.token().await?.is_some() || request.expects_json() {
        return Err(laravel::abort_with(
            403,
            lang::get!(
                "This system requires two-step sign-in. Log in with a browser and set it up, then this works again."
            ),
        ));
    }

    // A page asks for HTML. The pictures and tiles of a page that is still open do not.
    let is_page = request.method() == Method::GET && request.acceptable_types().iter().any(|kind| kind == "text/html");
    if is_page {
        let session = request.session()?;
        // A page that asks for news by itself, such as while a file converts, does not take the place of another.
        let is_partial = request.header("x-inertia-partial-data").is_some();
        if !(is_partial && session.has(two_step::WANTED_PAGE)) {
            // Not the framework's own place for this: asking for the password again would overwrite it. It is the full
            // address, because a path such as `//example.org` alone would lead to another site.
            session.put(two_step::WANTED_PAGE, request.full_url());
        }
    }

    Ok(redirect!(two_step::show).into_response())
}
