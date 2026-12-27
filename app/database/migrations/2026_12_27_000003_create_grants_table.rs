use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("grants", |table| {
            table.id();
            table.foreign_uuid("dataset_id").constrained().cascade_on_delete();
            table.foreign_id("user_id").index().constrained().cascade_on_delete();
            table.timestamp("expires_at").nullable();
            table.timestamps();

            table.unique(["dataset_id", "user_id"]);
        })
        .await
}
