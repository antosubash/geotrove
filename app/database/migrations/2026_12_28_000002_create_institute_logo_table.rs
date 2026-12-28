use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    // A single row. The setting `institute_logo` says which picture it is and that it is in use.
    tx.schema()
        .create("institute_logo", |table| {
            table.big_integer("id").primary();
            table.string("hash");
            table.binary("png");
        })
        .await?;

    Ok(())
}
