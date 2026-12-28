//! Messages to the owner of a dataset.

use laravel::auth::MustVerifyEmail;
use laravel::feature;
use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use laravel::validation::invalid;

use crate::http::handlers::datasets;
use crate::mail::ContactEmail;
use crate::models::{Dataset, User};
use crate::settings;

/// The owner, if a message would reach a person who can act on it.
pub async fn reachable_owner(dataset: &Dataset) -> laravel::Result<Option<User>> {
    let owner = User::find_or_fail(dataset.owner_id).await?;

    Ok(Some(owner).filter(|owner| owner.disabled_at.is_none() && owner.has_verified_email()))
}

/// Puts the message into the queue for the owner. Refuses it if the sender has sent too many today.
pub async fn send(dataset: &Dataset, sender: &User, message: &str) -> laravel::Result<()> {
    let Some(owner) = reachable_owner(dataset).await? else {
        invalid!(message => "The owner cannot be reached at the moment.");
    };
    if let Some(limit) = feature::value(settings::messages_per_day).await? {
        let asked = rate_limit::attempt(&format!("contact:{}", sender.id), Limit::per_day(limit.get())).await?;
        if asked.is_err() {
            invalid!(message => "You have sent as many messages as one may in a day. Try again tomorrow.");
        }
    }

    laravel::mail::to(owner.email.as_str())
        .queue(ContactEmail {
            app: laravel::config().app.name.clone(),
            title: dataset.title.clone(),
            name: sender.name.clone(),
            reply_to: sender.email.clone(),
            lines: message.lines().map(str::to_owned).collect(),
            url: route!(datasets::show, dataset.id)?,
        })
        .await
}
