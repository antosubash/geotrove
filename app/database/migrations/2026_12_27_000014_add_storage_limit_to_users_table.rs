use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("users", |table| {
            // In bytes. Empty for the usual limit, which is a setting.
            table.big_integer("storage_limit").nullable();
        })
        .await
}
