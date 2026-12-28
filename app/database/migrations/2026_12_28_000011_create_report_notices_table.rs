use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("report_notices", |table| {
            table.id();
            table
                .foreign_uuid("report_id")
                .references("image_reports")
                .cascade_on_delete();
            table.foreign_id("user_id").index().constrained().cascade_on_delete();
            table.timestamp("created_at");
            table.unique(["report_id", "user_id"]);
        })
        .await
}
