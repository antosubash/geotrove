use laravel::auth::Authorizable;
use laravel::feature;
use laravel::inertia::{self, Props, props};
use laravel::prelude::*;
use serde_json::json;

use crate::models::User;
use crate::policies::{AdminPolicy, Visitor};
use crate::services::warnings;
use crate::settings;

pub struct HandleInertiaRequests;

impl inertia::Middleware for HandleInertiaRequests {
    async fn share(&self, request: &Request) -> laravel::Result<Props> {
        let user: Option<User> = request.user().await?;

        // Faults that go on. Only administrators are told.
        let attention = match &user {
            Some(user)
                if Visitor::in_browser(Some(user.clone()))
                    .can(AdminPolicy::administer, ())
                    .await? =>
            {
                Some(warnings::count_open().await?)
            }
            _ => None,
        };

        Ok(props! {
            attention,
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
