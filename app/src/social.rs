//! Sign-in with an institute account, through the system that the settings name now.
//!
//! Laravel makes its drivers once, when the app starts, and its Microsoft driver keeps the organisation from then
//! on. The driver here looks up the system at each sign-in instead, so that a change needs no restart.

use laravel::auth::social::{self, Driver, Email, Error, PendingRedirect, Profile, Tokens};
use laravel::config::social::Credentials;
use laravel::feature;
use laravel::prelude::Redirect;
use serde_json::Value;

use crate::settings::{self, Institute, Secret, System};

tokio::task_local! {
    /// The system of the sign-in that is going on. A driver's methods cannot read a setting themselves.
    static SYSTEM: System;
}

pub struct SignIn {
    pub institute: Institute,
    secret: Secret,
}

impl SignIn {
    /// Nothing unless both the system and the client's secret are set, so that no button leads nowhere.
    pub async fn current() -> laravel::Result<Option<Self>> {
        let institute = feature::value(settings::institute_sign_in).await?;
        let secret = feature::value(settings::institute_client_secret).await?;

        Ok(institute
            .zip(secret)
            .map(|(institute, secret)| Self { institute, secret }))
    }

    pub fn redirect(&self) -> laravel::Result<Redirect> {
        let pending = self.pending()?;

        SYSTEM.sync_scope(self.institute.system.clone(), || pending.redirect())
    }

    /// Who came back from the institute's system.
    pub async fn user(&self) -> laravel::Result<Result<social::User, Error>> {
        let pending = self.pending()?;

        Ok(SYSTEM.scope(self.institute.system.clone(), pending.user()).await)
    }

    fn pending(&self) -> laravel::Result<PendingRedirect> {
        Ok(social::provider(self.institute.system.provider()).client(Credentials {
            client_id: self.institute.client_id.clone(),
            client_secret: self
                .secret
                .reveal()
                .map_err(|error| error.context("`institute_client_secret` cannot be read"))?,
            redirect: None,
        }))
    }
}

/// Works only within [`SignIn`].
pub struct InstituteDriver;

impl Driver for InstituteDriver {
    fn authorize_url(&self) -> String {
        SYSTEM.with(|system| match system {
            System::Microsoft { tenant } => microsoft(tenant.as_str(), "oauth2/v2.0/authorize"),
            System::OpenId { authorize_url, .. } => authorize_url.as_str().to_owned(),
        })
    }

    fn token_url(&self) -> String {
        SYSTEM.with(|system| match system {
            System::Microsoft { tenant } => microsoft(tenant.as_str(), "oauth2/v2.0/token"),
            System::OpenId { token_url, .. } => token_url.as_str().to_owned(),
        })
    }

    fn scopes(&self) -> &[&str] {
        &["openid", "profile", "email"]
    }

    async fn user(&self, tokens: &Tokens<'_>) -> Result<Profile, Error> {
        let claims = tokens.id_token()?;

        match SYSTEM.get() {
            System::Microsoft { tenant } => microsoft_profile(tenant.as_str(), claims),
            System::OpenId { user_url, .. } => {
                let profile = tokens.user_info(user_url.as_str()).await?;
                openid_profile(&claims, profile)
            }
        }
    }
}

fn microsoft(tenant: &str, path: &str) -> String {
    format!("https://login.microsoftonline.com/{tenant}/{path}")
}

fn microsoft_profile(tenant: &str, claims: Value) -> Result<Profile, Error> {
    let text = |name: &str| claims[name].as_str().map(str::to_owned);
    if claims["tid"].as_str() != Some(tenant) || text("iss") != Some(microsoft(tenant, "v2.0")) {
        return Err(Error::Provider("the ID token is from another organisation".to_owned()));
    }
    let Some(id) = text("oid") else {
        return Err(Error::Provider("the ID token names no person".to_owned()));
    };
    // Microsoft sends it in any of these forms.
    let verified = match &claims["xms_edov"] {
        Value::Bool(verified) => *verified,
        Value::String(verified) => verified == "1" || verified == "true",
        _ => false,
    };

    Ok(Profile {
        id,
        name: text("name"),
        nickname: None,
        email: text("email").map(|address| Email { address, verified }),
        avatar: None,
        raw: claims,
    })
}

fn openid_profile(claims: &Value, profile: Profile) -> Result<Profile, Error> {
    // The standard asks for this check, so that nobody gets the details of someone else.
    if claims["sub"].as_str() != Some(&profile.id) {
        return Err(Error::Provider(
            "the user details are not for the person in the ID token".to_owned(),
        ));
    }
    // The standard's own limit, which is also what the column holds.
    if profile.id.len() > 255 || profile.id.contains('\0') {
        return Err(Error::Provider(
            "the user's id is too long or cannot be stored".to_owned(),
        ));
    }

    Ok(profile)
}
