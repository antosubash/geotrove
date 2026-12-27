use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("dataset_deletions", |table| {
            table.id();
            // Not constrained: this list says what is gone, also to a restored backup.
            table.foreign_uuid("dataset_id").index();
            // Each deletion has one row without a version, for the dataset itself, and one for each version.
            table.foreign_uuid("version_id").nullable();
            table.timestamp("deleted_at");
            // For rows with a version.
            table.timestamp("files_deleted_at").nullable();
        })
        .await?;

    // A conversion may still run when its version is deleted. Its space stays reserved until it has stopped.
    tx.schema()
        .alter("scratch_reservations", |table| {
            table.drop_foreign(["version_id"]);
        })
        .await
}
