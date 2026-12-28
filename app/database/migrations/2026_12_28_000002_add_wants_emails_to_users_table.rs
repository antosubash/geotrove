use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("users", |table| {
            // Only about shared datasets and finished files. What keeps an account safe is always sent.
            table.boolean("wants_emails").default(true);
        })
        .await
}
