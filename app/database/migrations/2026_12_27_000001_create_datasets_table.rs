use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("datasets", |table| {
            table.uuid("id").primary();
            // An account that owns data cannot simply be deleted.
            table.foreign_id("owner_id").index().references("users").restrict_on_delete();
            table.string("title");
            table.text("description");
            table.string("licence");
            table.timestamps();
        })
        .await
}
