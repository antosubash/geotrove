use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("users", |table| {
            // Nothing until the person chooses one. Until then, the institute's language counts.
            table.string("locale").nullable();
        })
        .await
}
