use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("scratch_reservations", |table| {
            // The attempt's folder has the same name.
            table.uuid("attempt").primary();
            table
                .foreign_uuid("version_id")
                .index()
                .references("dataset_versions")
                .cascade_on_delete();
            table.big_integer("bytes");
            table.timestamp("created_at");
        })
        .await
}
