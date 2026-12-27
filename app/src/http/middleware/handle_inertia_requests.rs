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

        let person = user.clone();

        Ok(props! {
            // Changes of AI assistants that wait for this person. Not counted for a map tile or a file.
            proposals_waiting => inertia::lazy(async move || -> laravel::Result<usize> {
                match &person {
                    Some(person) => Ok(proposals::waiting_for(person).await?.len()),
                    None => Ok(0),
                }
            }),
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
