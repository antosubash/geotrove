use laravel::auth::social::Provider;
use laravel::auth::{Authenticatable, MustVerifyEmail, RememberToken, TwoFactorAuthenticatable, TwoFactorCredentials};
use laravel::crypt::Encrypted;
use laravel::hash::PasswordHash;
use laravel::mail::Address;
use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;

#[model]
#[derive(Authenticatable, MustVerifyEmail)]
pub struct User {
    pub id: u64,
    pub name: String,
    pub email: String,
    pub email_verified_at: Option<Timestamp>,
    /// The address that the person wants instead. It counts for nothing until they confirm it.
    #[serde(skip)]
    pub new_email: Option<String>,
    /// Nothing, or one that nobody knows, for someone who has only signed in through the institute.
    #[serde(skip)]
    pub password: Option<PasswordHash>,
    #[serde(skip)]
    pub remember_token: Option<RememberToken>,
    /// Set once the person has confirmed their authenticator app. Then every sign-in asks for a code.
    #[serde(skip)]
    pub two_factor: Option<Encrypted<TwoFactorCredentials>>,
    /// May open the administration screens. Only a command on the server sets it.
    #[default]
    pub is_admin: bool,
    /// Since when the account counts as a guest, whatever it owns or was given.
    #[serde(skip)]
    pub disabled_at: Option<Timestamp>,
    #[serde(skip)]
    pub last_login_at: Option<Timestamp>,
    /// The institute account that opens this one, if any. The id never changes; the address may.
    #[serde(skip)]
    pub provider: Option<Provider>,
    #[serde(skip)]
    pub provider_id: Option<String>,
    /// Set or cleared by each sign-in through the institute, and by nothing else.
    #[serde(skip)]
    pub staff_until: Option<Timestamp>,
    /// Set by an administrator on the server. Someone is staff while either date lies ahead.
    #[serde(skip)]
    pub staff_by_hand_until: Option<Timestamp>,
    /// How many bytes this person may store, if not the usual limit. Only an administrator sets it.
    #[serde(skip)]
    pub storage_limit: Option<i64>,
    /// Whether they are told about shared datasets and finished files. What keeps the account safe is always sent.
    #[serde(skip)]
    #[default]
    pub wants_emails: bool,
    /// The language that the person chose, such as `de`. The institute's until then.
    #[serde(skip)]
    pub locale: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl User {
    /// Whether the institute account is the only way in, so that the name and address come from there.
    pub fn signs_in_only_through_institute(&self) -> bool {
        self.provider_id.is_some() && self.password.is_none()
    }

    /// For a record of who did something. With the address, because anyone can take the name of somebody else.
    pub fn name_and_address(&self) -> String {
        format!("{} ({})", self.name, self.email)
    }

    /// Whether a password without a second step opens the account.
    pub fn signs_in_with_password_alone(&self) -> bool {
        self.password.is_some() && !self.has_two_factor()
    }

    /// Until when the person is staff, or was.
    pub fn staff_date(&self) -> Option<Timestamp> {
        self.staff_until.max(self.staff_by_hand_until)
    }
}

impl From<&User> for Address {
    fn from(user: &User) -> Self {
        Address::new(&user.email).with_name(&user.name)
    }
}

#[factory(User)]
pub struct UserFactory;

impl UserFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<User> {
        create!(User {
            name: fake.unique().name(),
            email: fake.unique().email(),
            email_verified_at: laravel::now(),
            password: "password",
        })
    }

    pub fn unverified(self) -> Self {
        self.state(|user, _| user.email_verified_at(None::<Timestamp>))
    }
}
