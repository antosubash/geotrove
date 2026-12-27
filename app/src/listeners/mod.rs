use laravel::auth::events::LoggedIn;
use laravel::event::{Event, listener};
use laravel::model::update;

use crate::models::User;

/// Also runs when a remembered browser signs someone in again.
#[listener]
pub async fn record_last_login(event: Event<LoggedIn<User>>) -> laravel::Result<()> {
    let mut user = event.user.clone();
    update!(user {
        last_login_at: laravel::now()
    })
    .await?;

    Ok(())
}
