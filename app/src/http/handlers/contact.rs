use laravel::auth::Auth;
use laravel::prelude::*;
use laravel::str::Uuid;

use crate::models::{Dataset, User};
use crate::policies::Visitor;
use crate::services::contact;
use crate::validation::Storable;

#[laravel::input]
#[validate(anyone)]
pub struct Message {
    #[validate(required, max_length(2000), Storable)]
    message: String,
}

/// Sends a message to the owner. A guest who sees a public dataset, and the owner, get the same answer as everyone,
/// and nothing is sent.
pub async fn store(auth: Auth<User>, Params(id): Params<Uuid>, request: Request) -> laravel::Result<Redirect> {
    // Check access before the form, or a wrong form would answer something other than 404.
    let dataset = Dataset::visible_or_404(&auth, id).await?;
    let visitor = Visitor::of(&auth).await?;
    if let Some(sender) = visitor.account().filter(|sender| sender.id != dataset.owner_id) {
        let form = request.validate::<Message>().await?;
        contact::send(&dataset, sender, &form.message).await?;
    }

    Ok(Redirect::back())
}
