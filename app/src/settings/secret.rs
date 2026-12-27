use laravel::crypt;
use serde::{Deserialize, Serialize};

/// A value that nobody may read again, such as a password. It is encrypted with the app's key.
///
/// Stored as `{"encrypted": …}`, so that a value nobody encrypted does not fit and is refused.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Secret {
    encrypted: String,
}

impl Secret {
    pub fn new(text: &str) -> laravel::Result<Self> {
        Ok(Self {
            encrypted: crypt::encrypt_string(text)?,
        })
    }

    /// Fails when the app's key is no longer the one that the secret was stored with. The secret
    /// stays stored, so that it works again with the right key.
    pub fn reveal(&self) -> laravel::Result<String> {
        crypt::decrypt_string(&self.encrypted)
            .map_err(|error| error.context("a secret was stored with another APP_KEY; set it again"))
    }
}
