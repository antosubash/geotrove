use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("datasets", |table| {
            // Empty also for what was public before anyone reviewed.
            table.timestamp("reviewed_at").nullable();
        })
        .await?;
    tx.schema()
        .create("reviews", |table| {
            table.uuid("id").primary();
            table.foreign_uuid("dataset_id").index().constrained().cascade_on_delete();
            // The group that the owner was told. Nobody reviews any more once it is deleted.
            table
                .foreign_id("group_id")
                .index()
                .nullable()
                .constrained()
                .null_on_delete();
            table
                .foreign_uuid("version_id")
                .index()
                .nullable()
                .references("dataset_versions")
                .cascade_on_delete();
            table
                .foreign_id("asked_by")
                .index()
                .nullable()
                .references("users")
                .null_on_delete();
            table.jsonb("wish");
            table.jsonb("seen");
            table.text("note").nullable();
            table.boolean("approved").nullable();
            table.text("answer").nullable();
            table
                .foreign_id("decided_by")
                .index()
                .nullable()
                .references("users")
                .null_on_delete();
            table.timestamp("decided_at").nullable();
            table.timestamp("created_at");
            table.timestamp("updated_at");
        })
        .await?;
    tx.query("CREATE UNIQUE INDEX reviews_waiting_unique ON reviews (dataset_id) WHERE approved IS NULL")
        .statement()
        .await?;

    Ok(())
}
