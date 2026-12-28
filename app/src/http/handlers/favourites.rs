use laravel::auth::Auth;
use laravel::prelude::*;
use laravel::str::Uuid;

use crate::models::{Dataset, Favourite, User};
use crate::policies::Visitor;

/// A guest who sees a public dataset gets the same answer, and nothing is kept: there is nobody to keep it for.
pub async fn store(auth: Auth<User>, Params(id): Params<Uuid>) -> laravel::Result<Redirect> {
    let dataset = Dataset::visible_or_404(&auth, id).await?;
    if let Some(user) = Visitor::of(&auth).await?.account() {
        Favourite::mark(user.id, dataset.id).await?;
    }

    Ok(Redirect::back())
}

pub async fn destroy(auth: Auth<User>, Params(id): Params<Uuid>) -> laravel::Result<Redirect> {
    let dataset = Dataset::visible_or_404(&auth, id).await?;
    if let Some(user) = Visitor::of(&auth).await?.account() {
        Favourite::unmark(user.id, dataset.id).await?;
    }

    Ok(Redirect::back())
}
