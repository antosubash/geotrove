//! How accounts are found and changed at sign-in, and what administrators do to them.

use laravel::auth::{
    Authenticatable, MustVerifyEmail, PersonalAccessToken, RememberToken, TwoFactorCredentials, TwoFactorUpdate,
    UserProvider,
};
use laravel::container::singleton;
use laravel::crypt::Encrypted;
use laravel::db::{self, col, values};
use laravel::feature;
use laravel::hash::PasswordHash;
use laravel::model::update;
use serde::Serialize;

use crate::models::{Dataset, Invitation, Project, User};
use crate::services::{originals, presentations};
use crate::settings;

/// The account to give access to. An address that is not confirmed answers like an unknown one, so nobody learns who has
/// started to register.
pub async fn confirmed(email: &str) -> laravel::Result<Option<User>> {
    let user = User::query().filter(User::email.eq(email)).first().await?;

    Ok(user.filter(MustVerifyEmail::has_verified_email))
}

/// For the administration screens. The database counts up to what fits an i64, so the rest is not found either.
pub async fn found_or_404(id: i64) -> laravel::Result<User> {
    let id = u64::try_from(id).map_err(|_| laravel::abort(404))?;

    User::find(id).await?.ok_or_else(|| laravel::abort(404))
}

/// Whether this person must set up two-step sign-in before they go on.
pub async fn must_set_up_two_step(user: &User) -> laravel::Result<bool> {
    Ok(user.signs_in_with_password_alone() && feature::active(settings::require_two_step).await?)
}

/// Finds the account of a session, a remembered browser, a login form or a reset link.
///
/// It never finds a disabled account, so such a person is a guest from their next request on.
#[singleton]
pub struct Accounts;

impl UserProvider for Accounts {
    type User = User;

    async fn find(&self, id: &u64) -> laravel::Result<Option<User>> {
        User::query()
            .use_write_connection()
            .filter(User::id.eq(*id) & User::disabled_at.is_null())
            .first()
            .await
    }

    async fn find_for_login(&self, login: &str) -> laravel::Result<Option<User>> {
        User::query()
            .use_write_connection()
            .filter(User::email.eq(login) & User::disabled_at.is_null())
            .first()
            .await
    }

    async fn update_password(&self, user: &User, password: &PasswordHash) -> laravel::Result<()> {
        // Someone who knew the old password may have asked for the new address. A sign-in that only
        // hashes the same password again also comes here, and then the person asks once more.
        // `update!` would skip an address that was stored after `user` was loaded.
        User::query()
            .filter(User::id.eq(user.id))
            .update_values(values! {
                "password": password.clone(),
                "new_email": None::<String>,
            })
            .await?;

        Ok(())
    }

    async fn update_remember_token(&self, user: &User, token: &str) -> laravel::Result<()> {
        // Not if another request has replaced the token since.
        User::query()
            .filter(User::id.eq(user.id) & User::remember_token.eq(user.remember_token.clone()))
            .update_values(values! { "remember_token": token })
            .await?;

        Ok(())
    }

    /// Changes nothing if the password or the codes are no longer those of `user`, so that two requests cannot use the
    /// same code. The row is locked while it is compared.
    async fn update_two_factor(&self, user: &User, update: TwoFactorUpdate<'_>) -> laravel::Result<Option<User>> {
        db::transaction(async |_| {
            let current = User::query()
                .filter(User::id.eq(user.id) & User::disabled_at.is_null())
                .lock_for_update()
                .first()
                .await?;
            let Some(mut current) = current else {
                return Ok(None);
            };
            if current.auth_password() != user.auth_password() || current.two_factor != user.two_factor {
                return Ok(None);
            }

            match update {
                TwoFactorUpdate::Store(credentials) => {
                    update!(current {
                        two_factor: credentials
                    })
                    .await?
                }
                TwoFactorUpdate::Disable(token) => {
                    update!(current {
                        two_factor: None::<Encrypted<TwoFactorCredentials>>,
                        remember_token: token.clone(),
                    })
                    .await?;
                }
            }

            Ok(Some(current))
        })
        .await
    }

    async fn mark_email_as_verified(&self, user: &User) -> laravel::Result<()> {
        let mut user = user.clone();
        update!(user {
            email_verified_at: laravel::now()
        })
        .await
    }
}

/// Makes the person a guest at once. What they own and have shared stays as it is.
pub async fn disable(user: &User) -> laravel::Result<()> {
    User::query()
        .filter(User::id.eq(user.id) & User::disabled_at.is_null())
        .update_values(values! { "disabled_at": laravel::now() })
        .await?;

    Ok(())
}

/// Lets the person sign in again. Sessions and remembered browsers from before stay signed out, and access tokens
/// from before have ended. A new address that was not confirmed yet is forgotten.
pub async fn enable(user: &User) -> laravel::Result<()> {
    db::transaction(async |_| {
        // Here and not in `disable`: a request that was still running then could have saved its
        // session again.
        end_sessions(user.id).await?;
        PersonalAccessToken::revoke_all(user).await?;
        User::query()
            .filter(User::id.eq(user.id))
            .update_values(values! {
                "disabled_at": None::<laravel::time::Timestamp>,
                "remember_token": None::<RememberToken>,
                "new_email": None::<String>,
            })
            .await?;
        originals::forget_announcements_to(user).await
    })
    .await
}

/// What keeps an account from being closed.
#[derive(Serialize)]
pub struct Owned {
    pub datasets: u64,
    pub projects: u64,
}

pub async fn owned_by(user: &User) -> laravel::Result<Owned> {
    Ok(Owned {
        datasets: Dataset::query().filter(Dataset::owner_id.eq(user.id)).count().await?,
        projects: Project::query().filter(Project::owner_id.eq(user.id)).count().await?,
    })
}

/// Deletes the account, with its grants, memberships and access tokens. The access log keeps its lines, without a name.
/// Maps, stories and dashboards that are published go to the owner of their project.
///
/// Returns false, and changes nothing, while the person owns a dataset or a project.
pub async fn close(user: &User) -> laravel::Result<bool> {
    db::transaction(async |_| {
        // Invitations before the account, in the same order as when one is accepted.
        let invitations = Invitation::query().filter(Invitation::email.eq(&user.email));
        invitations.clone().lock_for_update().get().await?;
        // Nobody can give the account a dataset or a project while this lock is held.
        User::query()
            .filter(User::id.eq(user.id))
            .lock_for_update()
            .first()
            .await?;
        let owned = owned_by(user).await?;
        if owned.datasets > 0 || owned.projects > 0 {
            return Ok(false);
        }

        // Also open ones, or their links would still hold the address.
        invitations.delete().await?;
        end_sessions(user.id).await?;
        presentations::pass_on(user).await?;
        User::query().filter(User::id.eq(user.id)).delete().await?;

        Ok(true)
    })
    .await
}

/// Turns two-step sign-in off for the account with this address, or for all, and signs those people out everywhere.
/// Returns how many had it on.
///
/// It reads only ids, because an account cannot be loaded while its codes are encrypted with a key that is lost.
pub async fn end_two_step(email: Option<&str>) -> laravel::Result<usize> {
    db::transaction(async |_| {
        let mut uses_it = User::two_factor.is_not_null();
        if let Some(email) = email {
            uses_it &= User::email.eq(email);
        }
        let ids: Vec<u64> = User::query().filter(uses_it).lock_for_update().pluck(User::id).await?;
        User::query()
            .filter(User::id.is_in(ids.clone()))
            .update_values(values! {
                "two_factor": None::<String>,
                "remember_token": None::<RememberToken>,
            })
            .await?;
        // Also those from before it was turned on, which would count again.
        for id in &ids {
            end_sessions(*id).await?;
        }

        Ok(ids.len())
    })
    .await
}

/// This needs the sessions in the database, where the system keeps them.
async fn end_sessions(user_id: u64) -> laravel::Result<()> {
    db::table(laravel::config().session.table.as_str())
        .filter(col("user_id").eq(user_id))
        .delete()
        .await?;

    Ok(())
}
