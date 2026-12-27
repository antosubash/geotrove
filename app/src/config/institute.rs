use std::str::FromStr;

use laravel::auth::social::Provider;
use laravel::axum::http::Uri;
use laravel::config::{Env, Section};
use laravel::str::Uuid;
use serde_json::{Number, Value};

/// How staff sign in with their institute account.
#[derive(Clone, Section)]
pub struct Institute {
    /// The one system people may sign in through. Without it, there is no institute sign-in.
    #[env(with = provider_from_env)]
    pub provider: Option<Provider>,
    /// What the button on the sign-in page calls it.
    #[env("INSTITUTE_NAME", default = "your institute account")]
    pub name: String,
    /// What marks staff. Without it, signing in makes nobody staff.
    #[env("INSTITUTE_STAFF_CLAIM")]
    staff_claim: Option<StaffClaim>,
    /// The addresses of the `openid` provider, empty when it is not the chosen one.
    #[env(with = openid_from_env)]
    pub openid: OpenIdAddresses,
}

#[derive(Clone, Default)]
pub struct OpenIdAddresses {
    pub authorize: SafeUrl,
    pub token: SafeUrl,
    pub user: SafeUrl,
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

fn provider_from_env(env: &Env) -> Option<Provider> {
    let system: System = env.get("INSTITUTE_SIGN_IN")?;

    // Asked for here, so that the app does not start with a button that leads nowhere.
    let (provider, client) = match system {
        System::Microsoft => {
            env.require::<OneOrganisation>("MICROSOFT_TENANT");
            (Provider::MICROSOFT, ["MICROSOFT_CLIENT_ID", "MICROSOFT_CLIENT_SECRET"])
        }
        System::OpenId => (Provider::new("openid"), ["OPENID_CLIENT_ID", "OPENID_CLIENT_SECRET"]),
    };
    for name in client {
        env.require::<String>(name);
    }

    Some(provider)
}

fn openid_from_env(env: &Env) -> Option<OpenIdAddresses> {
    matches!(env.get("INSTITUTE_SIGN_IN")?, System::OpenId).then(|| OpenIdAddresses {
        authorize: env.require("OPENID_AUTHORIZE_URL"),
        token: env.require("OPENID_TOKEN_URL"),
        user: env.require("OPENID_USER_URL"),
    })
}

enum System {
    Microsoft,
    OpenId,
}

impl FromStr for System {
    type Err = &'static str;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        match text {
            "microsoft" => Ok(Self::Microsoft),
            "openid" => Ok(Self::OpenId),
            _ => Err("give `microsoft` or `openid`, or leave it empty"),
        }
    }
}

/// Checks that only one organisation's accounts can sign in. Anyone can make an organisation of their
/// own and mark themselves as staff there.
#[derive(Default)]
struct OneOrganisation;

/// Stands for all personal Microsoft accounts.
const PERSONAL_ACCOUNTS: &str = "9188040d-6c67-4c5b-b112-36a304b66dad";

impl FromStr for OneOrganisation {
    type Err = &'static str;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        match text.parse::<Uuid>().map(|id| id.to_string()) {
            Ok(id) if id.eq_ignore_ascii_case(text) && id != PERSONAL_ACCOUNTS => Ok(Self),
            _ => Err("give the id of your organisation, such as 11111111-2222-3333-4444-555555555555"),
        }
    }
}

#[derive(Clone)]
struct StaffClaim {
    name: String,
    value: String,
}

impl FromStr for StaffClaim {
    type Err = &'static str;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        match text.split_once('=').map(|(name, value)| (name.trim(), value.trim())) {
            Some((name, value)) if !name.is_empty() && !value.is_empty() => Ok(Self {
                name: name.to_owned(),
                value: value.to_owned(),
            }),
            _ => Err("give a claim and its value, such as `roles=staff`"),
        }
    }
}

/// An address that passwords and tokens may be sent to: over HTTPS, or without leaving this machine or container.
#[derive(Clone, Default)]
pub struct SafeUrl(pub String);

impl FromStr for SafeUrl {
    type Err = &'static str;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let uri: Option<Uri> = text.parse().ok();
        let safe = uri.is_some_and(|uri| match (uri.scheme_str(), uri.host()) {
            (Some("https"), Some(_)) => true,
            (Some("http"), Some(host)) => matches!(host, "localhost" | "127.0.0.1" | "[::1]"),
            _ => false,
        });

        if safe {
            Ok(Self(text.to_owned()))
        } else {
            Err("give a full address that starts with https://")
        }
    }
}
