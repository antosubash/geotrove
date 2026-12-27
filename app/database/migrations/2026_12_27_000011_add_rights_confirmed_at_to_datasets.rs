use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("datasets", |table| {
            // When the owner of a collection confirmed that they may upload its photos.
            table.timestamp("rights_confirmed_at").nullable();
        })
        .await
}
