use laravel::config::session::Session;
use laravel::config::{self, Env};

/// Always encrypts sessions, whatever `SESSION_ENCRYPT` says. The framework stores the last address
/// that each visitor opened, and some addresses hold a secret, such as the link of an invitation.
#[config::section]
fn session(env: &Env) -> Session {
    let mut session = Session::from_env(env);
    session.encrypt = true;

    session
}
