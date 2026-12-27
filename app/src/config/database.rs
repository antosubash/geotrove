use laravel::config::database::{ConnectionConfig, Database};
use laravel::config::{self, Env};

#[config::section]
fn database(env: &Env) -> Database {
    let mut database = Database::from_env(env);

    database
        .add_connection(
            "postgres",
            // PostgreSQL would compile the queries of the catalog first, which takes twenty times as long as running them.
            ConnectionConfig::new("postgres://postgres@127.0.0.1/laravel").initialize("SET jit = off"),
        )
        .apply_env(env);

    database
}
