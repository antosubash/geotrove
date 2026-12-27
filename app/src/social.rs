//! Sign-in through any system that speaks OpenID Connect, such as Keycloak.

use laravel::auth::social::{Driver, Error, Profile, Tokens};

use crate::config::institute::OpenIdAddresses;

pub struct OpenId(pub OpenIdAddresses);

impl Driver for OpenId {
    fn authorize_url(&self) -> String {
        self.0.authorize.0.clone()
    }

    fn token_url(&self) -> String {
        self.0.token.0.clone()
    }

    fn scopes(&self) -> &[&str] {
        &["openid", "profile", "email"]
    }

    async fn user(&self, tokens: &Tokens<'_>) -> Result<Profile, Error> {
        let claims = tokens.id_token()?;
        let profile = tokens.user_info(&self.0.user.0).await?;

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
}
