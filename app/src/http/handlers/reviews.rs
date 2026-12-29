use laravel::auth::Auth;
use laravel::prelude::*;
use laravel::str::Uuid;

use crate::models::{Review, User};
use crate::policies::Visitor;
use crate::services::reviews::{self, Decision};

pub async fn decide(auth: Auth<User>, Params(id): Params<Uuid>, request: Request) -> laravel::Result<Redirect> {
    // Check access before the form, or a wrong form would answer something other than 404.
    let review = Review::decidable_or_404(&auth, id).await?;
    let decision = request.validate::<Decision>().await?;
    reviews::decide(&Visitor::of(&auth).await?, &review, decision).await?;

    Ok(Redirect::back())
}

/// Lets the owner take back what nobody has decided yet.
pub async fn destroy(auth: Auth<User>, Params(id): Params<Uuid>) -> laravel::Result<Redirect> {
    let review = Review::managed_or_404(&auth, id).await?;
    reviews::take_back(&Visitor::of(&auth).await?, &review).await?;

    Ok(Redirect::back())
}
