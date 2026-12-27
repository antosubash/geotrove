use laravel::auth::social::Provider;
use laravel::axum::http::Uri;
use laravel::str::Uuid;
use serde::{Deserialize, Deserializer, Serialize, de};
use serde_json::{Number, Value};

/// The provider under which accounts of an [`OpenId`] system are linked.
pub const OPENID: &str = "openid";

/// Microsoft Entra ID.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Microsoft {
    tenant: OneOrganisation,
    #[serde(deserialize_with = "filled")]
    client_id: String,
    /// What the button on the sign-in page calls it.
    #[serde(default = "microsoft_name", deserialize_with = "filled")]
    name: String,
    /// What marks staff. Without it, signing in makes nobody staff.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    staff_claim: Option<StaffClaim>,
}

/// Google Workspace.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Google {
    domain: OneDomain,
    #[serde(deserialize_with = "filled")]
    client_id: String,
    /// What the button on the sign-in page calls it.
    #[serde(default = "google_name", deserialize_with = "filled")]
    name: String,
    /// What marks staff. Without it, signing in makes nobody staff.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    staff_claim: Option<StaffClaim>,
}

/// Any system that speaks OpenID Connect, such as Keycloak.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OpenId {
    authorize_url: SafeUrl,
    token_url: SafeUrl,
    user_url: SafeUrl,
    #[serde(deserialize_with = "filled")]
    client_id: String,
    /// What the button on the sign-in page calls it.
    #[serde(default = "openid_name", deserialize_with = "filled")]
    name: String,
    /// What marks staff. Without it, signing in makes nobody staff.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    staff_claim: Option<StaffClaim>,
}

/// One system that people may sign in through, whichever kind it is.
pub struct Institute {
    pub system: System,
    pub client_id: String,
    pub name: String,
    staff_claim: Option<StaffClaim>,
}

#[derive(Clone)]
pub enum System {
    Microsoft {
        tenant: OneOrganisation,
    },
    Google {
        domain: OneDomain,
    },
    OpenId {
        authorize_url: SafeUrl,
        token_url: SafeUrl,
        user_url: SafeUrl,
    },
}

impl From<Microsoft> for Institute {
    fn from(settings: Microsoft) -> Self {
        Self {
            system: System::Microsoft {
                tenant: settings.tenant,
            },
            client_id: settings.client_id,
            name: settings.name,
            staff_claim: settings.staff_claim,
        }
    }
}

impl From<Google> for Institute {
    fn from(settings: Google) -> Self {
        Self {
            system: System::Google {
                domain: settings.domain,
            },
            client_id: settings.client_id,
            name: settings.name,
            staff_claim: settings.staff_claim,
        }
    }
}

impl From<OpenId> for Institute {
    fn from(settings: OpenId) -> Self {
        Self {
            system: System::OpenId {
                authorize_url: settings.authorize_url,
                token_url: settings.token_url,
                user_url: settings.user_url,
            },
            client_id: settings.client_id,
            name: settings.name,
            staff_claim: settings.staff_claim,
        }
    }
}

impl System {
    /// The name that accounts are linked under, so it must never change.
    pub fn provider(&self) -> Provider {
        match self {
            Self::Microsoft { .. } => Provider::MICROSOFT,
            Self::Google { .. } => Provider::GOOGLE,
            Self::OpenId { .. } => Provider::new(OPENID),
        }
    }

    /// Whether this person belongs to the institute. Google lets everyone choose any of their accounts, also a
    /// personal one, and names the domain only for accounts that an organisation manages.
    pub fn admits(&self, claims: &Value) -> bool {
        match self {
            Self::Google { domain } => claims["hd"].as_str() == Some(domain.as_str()),
            Self::Microsoft { .. } | Self::OpenId { .. } => true,
        }
    }
}

impl Institute {
    /// Whether what the institute says about a person marks them as staff.
    pub fn marks_as_staff(&self, claims: &Value) -> bool {
        let Some(StaffClaim { name, value }) = &self.staff_claim else {
            return false;
        };
        let matches = |claim: &Value| match claim {
            Value::String(text) => text == value,
            Value::Bool(flag) => value.parse() == Ok(*flag),
            Value::Number(number) => value.parse::<Number>().is_ok_and(|value| value == *number),
            _ => false,
        };

        match claims.get(name) {
            Some(Value::Array(claims)) => claims.iter().any(matches),
            Some(claim) => matches(claim),
            None => false,
        }
    }
}

fn microsoft_name() -> String {
    "Microsoft".to_owned()
}

fn google_name() -> String {
    "Google".to_owned()
}

fn openid_name() -> String {
    "your institute account".to_owned()
}

fn filled<'de, D: Deserializer<'de>>(value: D) -> Result<String, D::Error> {
    let text = String::deserialize(value)?;
    if text.trim().is_empty() {
        return Err(de::Error::custom("`client_id` and `name` must not be empty"));
    }

    Ok(text)
}

/// The id of one organisation, so that only its accounts can sign in. Anyone can make an organisation of their
/// own and mark themselves as staff there.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(try_from = "String")]
pub struct OneOrganisation(String);

/// Stands for all personal Microsoft accounts.
const PERSONAL_ACCOUNTS: &str = "9188040d-6c67-4c5b-b112-36a304b66dad";

impl OneOrganisation {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for OneOrganisation {
    type Error = &'static str;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        match text.parse::<Uuid>().map(|id| id.to_string()) {
            Ok(id) if id.eq_ignore_ascii_case(&text) && id != PERSONAL_ACCOUNTS => Ok(Self(id)),
            _ => Err("give the id of your organisation as `tenant`, such as 11111111-2222-3333-4444-555555555555"),
        }
    }
}

/// The domain of one organisation at Google, in lower case as Google sends it.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(try_from = "String")]
pub struct OneDomain(String);

impl OneDomain {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for OneDomain {
    type Error = &'static str;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        let domain = text.to_ascii_lowercase();
        let is_domain = domain.contains('.')
            && domain
                .split('.')
                .all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'));
        // Personal accounts belong to no organisation, so with these nobody could sign in.
        let is_personal = matches!(domain.as_str(), "gmail.com" | "googlemail.com");

        if is_domain && !is_personal {
            Ok(Self(domain))
        } else {
            Err("give the domain of your organisation at Google as `domain`, such as example.org")
        }
    }
}

/// Written as `roles=staff`.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
struct StaffClaim {
    name: String,
    value: String,
}

impl TryFrom<String> for StaffClaim {
    type Error = &'static str;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        match text.split_once('=').map(|(name, value)| (name.trim(), value.trim())) {
            Some((name, value)) if !name.is_empty() && !value.is_empty() => Ok(Self {
                name: name.to_owned(),
                value: value.to_owned(),
            }),
            _ => Err("give a claim and its value as `staff_claim`, such as `roles=staff`"),
        }
    }
}

impl From<StaffClaim> for String {
    fn from(StaffClaim { name, value }: StaffClaim) -> Self {
        format!("{name}={value}")
    }
}

/// An address that passwords and tokens may be sent to: over HTTPS, or without leaving this machine or container.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(try_from = "String")]
pub struct SafeUrl(String);

impl SafeUrl {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for SafeUrl {
    type Error = &'static str;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        let uri: Option<Uri> = text.parse().ok();
        let safe = uri.is_some_and(|uri| match (uri.scheme_str(), uri.host()) {
            (Some("https"), Some(_)) => true,
            (Some("http"), Some(host)) => matches!(host, "localhost" | "127.0.0.1" | "[::1]"),
            _ => false,
        });

        if safe {
            Ok(Self(text))
        } else {
            Err("give each address in full, starting with https://")
        }
    }
}
