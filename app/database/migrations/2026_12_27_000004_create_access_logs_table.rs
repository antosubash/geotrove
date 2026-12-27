use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("access_logs", |table| {
            table.id();
            // Not constrained: the log must outlast the people and datasets it names.
            table.foreign_id("user_id").index();
            table.foreign_uuid("dataset_id").index();
            table.foreign_uuid("version_id");
            table.enumeration("action", ["download"]);
            table.big_integer("bytes_from");
            table.timestamp("created_at");
        })
        .await
}
