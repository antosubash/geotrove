use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("datasets", |table| {
            // Whether its owner lets everyone find it, whoever may open it.
            table.boolean("on_request").default(false);
        })
        .await
}
