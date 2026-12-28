use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("users", |table| {
            // Encrypted: the secret of the authenticator app and the unused recovery codes.
            table.text("two_factor").nullable();
        })
        .await
}
