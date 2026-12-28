use laravel::auth::Auth;
use laravel::http::{Method, Next, Response, middleware};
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
            "This system requires two-step sign-in. Log in with a browser and set it up, then this works again.",
        ));
    }

    // A page asks for HTML. The pictures and tiles of a page that is still open do not.
    let is_page = request.method() == Method::GET && request.acceptable_types().iter().any(|kind| kind == "text/html");
    if is_page {
        // Not the framework's own place for this: asking for the password again would overwrite it.
        request.session()?.put(
            two_step::WANTED_PAGE,
            request.uri().path_and_query().map(ToString::to_string),
        );
    }

    Ok(redirect!(two_step::show).into_response())
}
