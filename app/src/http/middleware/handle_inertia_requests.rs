use laravel::auth::Authorizable;
use laravel::feature;
use laravel::inertia::{self, Props, props};
use laravel::lang;
use laravel::prelude::*;
use serde_json::json;

use crate::models::User;
use crate::policies::{AdminPolicy, Visitor};
use crate::services::institute_brand::InstituteBrand;
use crate::services::{access_requests, proposals, reports, reviews, warnings};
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
        let person = user.clone();
        let checker = user.clone();
        let owner = user.clone();
        let reviewer = user.clone();

        Ok(props! {
            attention,
            // Changes of AI assistants that wait for this person. Not counted for a map tile or a file.
            proposals_waiting => inertia::lazy(async move || -> laravel::Result<usize> {
                match &person {
                    Some(person) => Ok(proposals::waiting_for(person).await?.len()),
                    None => Ok(0),
                }
            }),
            // Reports about photos that this person decides about.
            reports_waiting => inertia::lazy(async move || -> laravel::Result<u64> {
                match checker {
                    Some(checker) => reports::count_waiting(&Visitor::in_browser(Some(checker)), None).await,
                    None => Ok(0),
                }
            }),
            // Requests for access that this person answers.
            requests_waiting => inertia::lazy(async move || -> laravel::Result<u64> {
                match owner {
                    Some(owner) => access_requests::count_waiting(&Visitor::in_browser(Some(owner))).await,
                    None => Ok(0),
                }
            }),
            // Datasets that this person reviews before everyone gets them.
            reviews_waiting => inertia::lazy(async move || -> laravel::Result<u64> {
                reviews::count_waiting(&Visitor::in_browser(reviewer)).await
            }),
            // The institute that runs this system, if it has given a name or a logo.
            institute => inertia::lazy(InstituteBrand::current),
            name => laravel::config().app.name.clone(),
            // The browser loads the texts of this language.
            locale => lang::locale().to_string(),
            registration_open => feature::active(settings::open_registration).await?,
            auth => json!({ "user": user }),
            status => request.session().ok().and_then(|session| session.get::<String>("status")),
        })
    }

    fn error_page(&self) -> Option<&str> {
        Some("Error")
    }
}
