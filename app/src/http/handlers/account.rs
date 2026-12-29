//! The page where people change their own name, email address and password.

use laravel::auth::{Auth, TwoFactorAuthenticatable};
use laravel::db::{self, values};
use laravel::hash::Password;
use laravel::inertia::{self, Page, props};
use laravel::lang;
use laravel::model::update;
use laravel::prelude::*;
use laravel::url;
use laravel::validation::{InvalidInput, invalid};

use crate::http::handlers::auth::sessions;
use crate::mail::{AddressChangeEmail, ConfirmNewAddressEmail};
use crate::models::{Invitation, Presentation, User};
use crate::services::language;
use crate::services::{accounts, hex_sha256, institute_brand};
use crate::validation::Storable;

/// How long the link to a new address works.
const MINUTES: i64 = 60;

pub async fn show(user: Authenticated<User>) -> laravel::Result<Page> {
    Ok(inertia::render(
        "account",
        props! {
            "new_email" => &user.new_email,
            "wants_emails" => user.wants_emails,
            "two_step" => user.has_two_factor(),
            "only_through_institute" => user.signs_in_only_through_institute(),
            "owned" => accounts::owned_by(&user).await?,
            // What closing the account deletes or passes on.
            "has_presentations" => Presentation::query().filter(Presentation::author_id.eq(user.id)).exists().await?,
        },
    ))
}

#[laravel::input]
#[validate(authenticated)]
pub struct NewName {
    #[validate(required, max_length(255), Storable)]
    name: String,
}

pub async fn update(
    Authenticated(mut user): Authenticated<User>,
    Valid(form): Valid<NewName>,
) -> laravel::Result<Redirect> {
    if user.signs_in_only_through_institute() {
        invalid!(name => lang::get!("Your name comes from your institute account."));
    }
    update!(user { name: form.name }).await?;

    Ok(Redirect::back().with("status", lang::get!("Your name is changed.")))
}

#[laravel::input]
#[validate(authenticated)]
pub struct Emails {
    #[validate(required)]
    wanted: bool,
}

pub async fn update_emails(
    Authenticated(mut user): Authenticated<User>,
    Valid(form): Valid<Emails>,
) -> laravel::Result<Redirect> {
    update!(user {
        wants_emails: form.wanted
    })
    .await?;

    Ok(Redirect::back().with(
        "status",
        match form.wanted {
            true => lang::get!("You get emails about your data."),
            false => lang::get!("You get no more emails about your data."),
        },
    ))
}

/// Someone who signs in only through the institute has no password, so the form refuses them.
#[laravel::input]
#[validate(authenticated, form = "new_email")]
pub struct NewEmail {
    // Lower case, as on the registration page.
    #[transform(lowercase)]
    #[validate(required, email, max_length(255), Storable, unique(User::email))]
    email: String,
    #[validate(required, current_password)]
    current_password: Password,
}

/// Keeps the new address aside until its mailbox confirms it. Until then the old one counts.
pub async fn update_email(user: Authenticated<User>, Valid(form): Valid<NewEmail>) -> laravel::Result<Redirect> {
    let app = laravel::config().app.name.clone();
    // In the query, because the log of requests holds the path.
    let url = url::temporary_signed_route(confirm_email, MINUTES.minutes(), [("address", hex_sha256(&form.email))])?;

    // All or nothing, so that no address changes without a word to the old one.
    db::transaction(async |_| {
        // Not if the password has changed since the form was checked: that cancels a waiting address.
        let stored = User::query()
            .filter(User::id.eq(user.id) & User::password.eq(user.password.clone()))
            .update_values(values! { "new_email": &form.email })
            .await?;
        if stored == 0 {
            invalid!(current_password => lang::get!("The password is incorrect."));
        }
        institute_brand::show_in_emails().await?;
        laravel::mail::to(&user)
            .locale(language::of_reader(Some(&user)).await?)
            .queue(AddressChangeEmail {
                app: app.clone(),
                new_email: form.email.clone(),
            })
            .await?;
        laravel::mail::to(&form.email)
            .locale(language::of_reader(Some(&user)).await?)
            .queue(ConfirmNewAddressEmail {
                app,
                url,
                minutes: MINUTES,
            })
            .await
    })
    .await?;

    Ok(Redirect::back().with("status", lang::get!("We've sent a link to :email.", email = form.email)))
}

pub async fn cancel_email(user: Authenticated<User>) -> laravel::Result<Redirect> {
    User::query()
        .filter(User::id.eq(user.id))
        .update_values(values! { "new_email": None::<String> })
        .await?;

    Ok(Redirect::back().with("status", lang::get!("Your email address stays as it is.")))
}

#[laravel::query]
pub struct Confirmation {
    #[default]
    address: String,
}

/// Only the mailbox of the new address shows the link, and it works only in the account that asked for it.
pub async fn confirm_email(
    user: Authenticated<User>,
    Query(Confirmation { address }): Query<Confirmation>,
    request: Request,
) -> laravel::Result<Redirect> {
    let new_email = user
        .new_email
        .as_ref()
        .filter(|new_email| request.has_valid_signature() && hex_sha256(new_email) == address);
    let Some(new_email) = new_email else {
        return Ok(refused(lang::get!(
            "That link has expired or is not valid. Enter the new address again."
        )));
    };

    let changed = db::transaction(async |_| {
        // Invitations before the account, in the same order as when one is accepted.
        let invitations = Invitation::query().filter(Invitation::email.eq(&user.email));
        invitations.clone().lock_for_update().get().await?;
        // One statement, which changes nothing if the person has cancelled or chosen another address since.
        let changed = User::query()
            .filter(User::id.eq(user.id) & User::new_email.eq(new_email))
            .update_values(values! {
                "email": new_email,
                "email_verified_at": laravel::now(),
                "new_email": None::<String>,
            })
            .await?;
        if changed > 0 {
            // They would keep the old address. Open ones go too: they are for an address that the person gave up.
            invitations.delete().await?;
        }

        Ok(changed)
    })
    .await;

    match changed {
        Ok(0) => Ok(refused(lang::get!(
            "That link has expired or is not valid. Enter the new address again."
        ))),
        Ok(_) => Ok(redirect!(show).with("status", lang::get!("Your email address is changed."))),
        Err(error) if db::is_unique_violation(&error) => Ok(refused(lang::get!("The email has already been taken."))),
        Err(error) => Err(error),
    }
}

fn refused(why: String) -> Redirect {
    redirect!(show).with_errors(InvalidInput::new().with("link", why))
}

/// Someone who signs in only through the institute has no password, so the form refuses them.
#[laravel::input]
#[validate(authenticated, form = "new_password")]
pub struct NewPassword {
    #[validate(required, current_password)]
    current_password: Password,
    #[validate(required, password, confirmed)]
    password: Password,
}

/// Ends all other sessions and remembered browsers. Access tokens go on, as their page says.
pub async fn update_password(auth: Auth<User>, Valid(form): Valid<NewPassword>) -> laravel::Result<Redirect> {
    auth.update_password(&form.password).await?;

    Ok(Redirect::back().with(
        "status",
        lang::get!("Your password is changed. All other browsers are signed out."),
    ))
}

#[laravel::input]
#[validate(authenticated, form = "close")]
pub struct WithPassword {
    #[validate(required, current_password)]
    current_password: Password,
}

/// For someone who has no password here. It guards against a slip, not against someone else at the browser.
#[laravel::input]
#[validate(authenticated, form = "close")]
pub struct WithAddress {
    #[transform(lowercase)]
    #[validate(required)]
    email: String,
}

/// Closes the account for good.
pub async fn destroy(auth: Auth<User>, user: Authenticated<User>, request: Request) -> laravel::Result<Redirect> {
    if user.signs_in_only_through_institute() {
        let form = request.validate::<WithAddress>().await?;
        if form.email != user.email {
            invalid!(email => lang::get!("This is not the address of your account."));
        }
    } else {
        request.validate::<WithPassword>().await?;
    }

    if !accounts::close(&user).await? {
        // The page says what they still own.
        return Ok(redirect!(show));
    }
    tracing::info!(user.id = user.id, "account closed");
    auth.logout().await?;
    inertia::clear_history()?;

    Ok(redirect!(sessions::create).with("status", lang::get!("Your account is closed.")))
}
