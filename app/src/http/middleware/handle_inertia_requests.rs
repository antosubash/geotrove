use laravel::feature;
use laravel::inertia::{self, Props, props};
use laravel::prelude::*;
use serde_json::json;

use crate::models::User;
use crate::services::proposals;
use crate::settings;

pub struct HandleInertiaRequests;

impl inertia::Middleware for HandleInertiaRequests {
    async fn share(&self, request: &Request) -> laravel::Result<Props> {
        let user: Option<User> = request.user().await?;

        // Changes of AI assistants that wait for this person.
        let proposals_waiting = match &user {
            Some(user) => proposals::waiting_for(user).await?.len(),
            None => 0,
        };

        Ok(props! {
            proposals_waiting,
            name => laravel::config().app.name.clone(),
            registration_open => feature::active(settings::open_registration).await?,
            auth => json!({ "user": user }),
            status => request.session().ok().and_then(|session| session.get::<String>("status")),
        })
    }

    fn error_page(&self) -> Option<&str> {
        Some("Error")
    }
}
