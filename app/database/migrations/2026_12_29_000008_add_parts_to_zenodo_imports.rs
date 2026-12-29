use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("zenodo_imports", |table| {
            // The files that are zipped into the original, as the record listed them: name, size and MD5.
            table.jsonb("parts").nullable();
        })
        .await
}
