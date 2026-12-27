use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("version_styles", |table| {
            table.id();
            // Apart from the version, which never changes once it is ready.
            table.foreign_uuid("version_id").references("dataset_versions").cascade_on_delete();
            table.jsonb("style");
            table.timestamps();

            table.unique(["version_id"]);
        })
        .await
}
