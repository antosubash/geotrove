//! Sign-in with an institute account.
//!
//! An account whose address nobody has confirmed belongs to whoever confirms the address, not to
//! whoever typed it first. That is why such an account loses its old ways in when it is linked here,
//! and when its password is replaced.

use laravel::auth::social::{self, Provider};
use laravel::auth::{Auth, EmailVerification, MustVerifyEmail};
use laravel::db;
use laravel::hash::Password;
use laravel::lang;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::validation::{InvalidInput, Validate, ValidationError};

use crate::http::handlers::auth::{sessions, verifications};
use crate::http::handlers::datasets;
use crate::models::User;
use crate::services::institute_brand;
use crate::social::SignIn;
use crate::validation::Storable;

/// How long a sign-in with the staff mark counts, so that people who leave stop being staff.
const STAFF_DAYS: i64 = 30;

pub async fn redirect(Params(provider): Params<Provider>) -> laravel::Result<Redirect> {
    chosen(&provider).await?.redirect()
}

async fn chosen(provider: &Provider) -> laravel::Result<SignIn> {
    SignIn::with(provider).await?.ok_or_else(|| laravel::abort(404))
}

pub async fn callback(
    Params(provider): Params<Provider>,
    auth: Auth<User>,
    verification: EmailVerification<User>,
) -> laravel::Result<Redirect> {
    let sign_in = chosen(&provider).await?;
    let profile = match sign_in.user().await? {
        Ok(profile) => profile,
        Err(social::Error::Denied) => return Ok(refused(lang::get!("The sign-in was cancelled."))),
        Err(social::Error::InvalidState) => {
            return Ok(refused(lang::get!(
                "The sign-in took too long or was already used. Please try again."
            )));
        }
        Err(error) => return Err(error.into()),
    };
    if !sign_in.institute.system.admits(&profile.raw) {
        return Ok(refused(lang::get!(
            "This Google account does not belong to the institute. Choose your institute \
     account."
        )));
    }
    let staff_until = sign_in
        .institute
        .marks_as_staff(&profile.raw)
        .then(|| laravel::now().plus(STAFF_DAYS.days()).into());

    let found = match account_for(&profile, staff_until).await {
        // Another sign-in made the account in the meantime, so now it can be found.
        Err(error) if db::is_unique_violation(&error) => account_for(&profile, staff_until).await?,
        found => found?,
    };
    let (user, is_new) = match found {
        Found::Account(user) => (user, false),
        Found::New(user) => (user, true),
        Found::Elsewhere(provider) => {
            return Ok(match SignIn::with(&provider).await? {
                Some(SignIn { institute, .. }) => refused(lang::get!(
                    "You already have an account here. Log in with :name instead.",
                    name = institute.name
                )),
                None => refused(lang::get!(
                    "This email address already belongs to another institute account here. Ask your \
     administrator for help."
                )),
            });
        }
        Found::Refused(why) => return Ok(refused(why)),
    };

    // The institute may ask for a second step too, but not every one does, and we cannot tell.
    auth.login(&user).with_two_factor().await?;

    if user.has_verified_email() {
        return Ok(Redirect::intended(datasets::index, ()));
    }
    if is_new {
        institute_brand::show_in_emails().await?;
        verification.send_link(&user).await?;
    }

    Ok(redirect!(verifications::create))
}

fn refused(why: impl Into<String>) -> Redirect {
    redirect!(sessions::create).with_errors(InvalidInput::new().with("institute", why.into()))
}

enum Found {
    Account(User),
    New(User),
    /// The account is linked to another system. It stays with that one, which alone says whether the person is staff.
    Elsewhere(Provider),
    Refused(String),
}

/// The account that this institute account opens, made or linked if need be.
async fn account_for(profile: &social::User, staff_until: Option<Timestamp>) -> laravel::Result<Found> {
    let address = usable_address(profile).await?;
    let confirmed = profile.verified_email().is_some();
    let now: Timestamp = laravel::now().into();

    db::transaction(async |_| {
        let linked = User::query()
            .filter(User::provider.eq(&profile.provider) & User::provider_id.eq(&profile.id))
            .lock_for_update()
            .first()
            .await?;

        if let Some(mut user) = linked {
            if user.disabled_at.is_some() {
                return Ok(Found::Refused(lang::get!(
                    "This account is disabled. Ask an administrator for help."
                )));
            }
            let confirms = confirmed && address.as_ref() == Some(&user.email);
            let email_verified_at = user.email_verified_at.or(confirms.then_some(now));
            update!(user {
                email_verified_at,
                staff_until
            })
            .await?;

            return Ok(Found::Account(user));
        }

        let Some(address) = &address else {
            return Ok(Found::Refused(lang::get!(
                "Your institute account has no email address that we can use."
            )));
        };
        let existing = User::query()
            .filter(User::email.eq(address))
            .lock_for_update()
            .first()
            .await?;

        let Some(mut user) = existing else {
            let user = create!(User {
                name: usable_name(profile, address),
                email: address,
                email_verified_at: confirmed.then_some(now),
                provider: &profile.provider,
                provider_id: &profile.id,
                staff_until,
            })
            .await?;

            return Ok(Found::New(user));
        };

        if !confirmed {
            return Ok(Found::Refused(lang::get!(
                "This email address already has an account here, and the institute has not \
     confirmed that the address is yours. Log in the way you did before, or reset \
     your password."
            )));
        }
        if user.disabled_at.is_some() {
            return Ok(Found::Refused(lang::get!(
                "This account is disabled. Ask an administrator for help."
            )));
        }
        if user.has_verified_email()
            && let Some(provider) = &user.provider
        {
            return Ok(if *provider == profile.provider {
                Found::Refused(lang::get!(
                    "This email address already belongs to another institute account here. Ask your \
     administrator for help."
                ))
            } else {
                Found::Elsewhere(provider.clone())
            });
        }

        if !user.has_verified_email() {
            // Not an empty password: sessions end when the password changes, and an account made
            // through the institute has none, so its sessions would go on. Nobody knows this one.
            let password = Password::from(laravel::str::random(64));
            update!(user {
                name: usable_name(profile, address),
                password: &password,
                email_verified_at: now,
            })
            .await?;
        }
        update!(user {
            provider: &profile.provider,
            provider_id: &profile.id,
            staff_until,
        })
        .await?;

        Ok(Found::Account(user))
    })
    .await
}

/// The address as accounts store it, if it passes the same checks as on the registration page.
async fn usable_address(profile: &social::User) -> laravel::Result<Option<String>> {
    #[derive(Validate)]
    struct Address {
        #[validate(required, email, max_length(255), Storable)]
        email: String,
    }

    let Some(email) = &profile.email else {
        return Ok(None);
    };
    let address = Address {
        email: email.address.to_lowercase(),
    };

    match address.validate().await {
        Ok(()) => Ok(Some(address.email)),
        Err(ValidationError::Invalid(_)) => Ok(None),
        Err(ValidationError::Failed(error)) => Err(error),
    }
}

fn usable_name(profile: &social::User, address: &str) -> String {
    let name = profile.name.as_deref().unwrap_or_default().replace('\0', "");
    let name = match name.trim() {
        "" => address,
        name => name,
    };

    name.chars().take(255).collect()
}
