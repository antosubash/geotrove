//! Messages to the owner of a dataset.

use laravel::auth::MustVerifyEmail;
use laravel::feature;
use laravel::lang;
use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use laravel::validation::invalid;

use crate::http::handlers::datasets;
use crate::mail::ContactEmail;
use crate::models::{Dataset, DatasetKind, User};
use crate::policies::Visitor;
use crate::services::institute_brand;
use crate::services::language;
use crate::settings;

/// The owner, if a message would reach a person who can act on it.
pub async fn reachable_owner(dataset: &Dataset) -> laravel::Result<Option<User>> {
    let owner = User::find_or_fail(dataset.owner_id).await?;

    Ok(Some(owner).filter(|owner| owner.disabled_at.is_none() && owner.has_verified_email()))
}

/// Whether the page offers this person to write to the owner.
pub async fn is_offered_to(visitor: &Visitor, dataset: &Dataset) -> laravel::Result<bool> {
    let is_someone_else = visitor.account().is_some_and(|user| user.id != dataset.owner_id);

    Ok(is_someone_else && reachable_owner(dataset).await?.is_some())
}

/// Puts the message into the queue for the owner. Refuses it if the sender has sent too many lately.
pub async fn send(dataset: &Dataset, sender: &User, message: &str) -> laravel::Result<()> {
    let Some(owner) = reachable_owner(dataset).await? else {
        invalid!(message => lang::get!("The owner cannot be reached at the moment."));
    };
    if let Some(limit) = feature::value(settings::messages_per_day).await? {
        let asked = rate_limit::attempt(&format!("contact:{}", sender.id), Limit::per_day(limit.get())).await?;
        if asked.is_err() {
            invalid!(message => lang::get!("You have sent many messages lately. Try again in a few hours."));
        }
    }

    institute_brand::show_in_emails().await?;
    laravel::mail::to(owner.email.as_str())
        .locale(language::of_reader(Some(&owner)).await?)
        .queue(ContactEmail {
            app: laravel::config().app.name.clone(),
            of_collection: dataset.kind == DatasetKind::Images,
            // It becomes part of the subject, where a line break is an error. Titles from imports can have one.
            title: dataset.title.replace(char::is_control, " "),
            name: sender.name.clone(),
            reply_to: sender.email.clone(),
            lines: message.lines().map(str::to_owned).collect(),
            url: route!(datasets::show, dataset.id)?,
        })
        .await
}
