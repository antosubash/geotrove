use laravel::config;
use laravel::config::cors::{Allowed, Cors};

/// Which addresses the scripts of other websites may read. Never with cookies, so they get what a guest or a token gets.
#[config::section]
fn cors() -> Cors {
    Cors {
        paths: vec!["api/*".to_owned(), "public/*".to_owned()],
        origins: Allowed::Any,
        credentials: false,
        ..Cors::default()
    }
}
