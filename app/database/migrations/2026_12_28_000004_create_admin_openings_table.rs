use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("admin_openings", |table| {
            table.id();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.foreign_uuid("dataset_id").constrained().cascade_on_delete();
            table.text("reason");
            table.timestamp("expires_at");
            table.timestamp("created_at");

            table.index(["user_id", "dataset_id"]);
        })
        .await?;

    tx.schema()
        .alter("access_logs", |table| {
            table
                .enumeration(
                    "action",
                    ["download", "open", "group_change", "owner_change", "admin_open"],
                )
                .change();
        })
        .await
}
