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
        let mut pending = self.pending()?;
        if let System::Google { domain } = &self.institute.system {
            // Google then offers the accounts of this domain first. It is no more than a hint.
            pending = pending.with([("hd", domain.as_str())]);
        }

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
            System::Google { .. } => "https://accounts.google.com/o/oauth2/v2/auth".to_owned(),
            System::OpenId { authorize_url, .. } => authorize_url.as_str().to_owned(),
        })
    }

    fn token_url(&self) -> String {
        SYSTEM.with(|system| match system {
            System::Microsoft { tenant } => microsoft(tenant.as_str(), "oauth2/v2.0/token"),
            System::Google { .. } => "https://oauth2.googleapis.com/token".to_owned(),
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
            System::Google { .. } => google_profile(claims),
            System::OpenId { user_url, .. } => {
                let details = tokens.user_info(user_url.as_str()).await?.raw;
                openid_profile(claims, details)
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

fn google_profile(claims: Value) -> Result<Profile, Error> {
    if !matches!(
        claims["iss"].as_str(),
        Some("https://accounts.google.com" | "accounts.google.com")
    ) {
        return Err(Error::Provider("the ID token is not from Google".to_owned()));
    }

    standard_profile(claims)
}

/// Joins the ID token with the user details. Some systems put a person's details in only one of them.
fn openid_profile(mut claims: Value, mut details: Value) -> Result<Profile, Error> {
    // The standard asks for this check, so that nobody gets the details of someone else.
    if claims["sub"] != details["sub"] {
        return Err(Error::Provider(
            "the user details are not for the person in the ID token".to_owned(),
        ));
    }

    if let (Some(claims), Some(details)) = (claims.as_object_mut(), details.as_object_mut()) {
        // Whether an address is confirmed counts only for the address beside it.
        if details.contains_key("email") {
            claims.remove("email_verified");
        } else {
            details.remove("email_verified");
        }
        claims.append(details);
    }

    standard_profile(claims)
}

/// The person in claims with the names from the OpenID Connect standard.
fn standard_profile(claims: Value) -> Result<Profile, Error> {
    let text = |name: &str| claims[name].as_str().map(str::to_owned);
    // The longest id that the standard allows, which is also what the column holds.
    let Some(id) = text("sub").filter(|id| !id.is_empty() && id.len() <= 255 && !id.contains('\0')) else {
        return Err(Error::Provider(
            "the user's id is missing, too long or cannot be stored".to_owned(),
        ));
    };
    // Some systems send it as text.
    let verified =
        matches!(&claims["email_verified"], Value::Bool(true)) || claims["email_verified"].as_str() == Some("true");

    Ok(Profile {
        id,
        name: text("name"),
        nickname: None,
        email: text("email").map(|address| Email { address, verified }),
        avatar: None,
        raw: claims,
    })
}
