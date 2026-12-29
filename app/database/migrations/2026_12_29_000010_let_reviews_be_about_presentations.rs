use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("presentations", |table| {
            // Both empty for what nobody has reviewed, also for what was published before anyone did.
            table.timestamp("reviewed_at").nullable();
            table.jsonb("reviewed_parts").nullable();
        })
        .await?;
    tx.query(
        "ALTER TABLE presentations ADD CONSTRAINT presentations_reviewed_check CHECK (
            (reviewed_at IS NULL) = (reviewed_parts IS NULL) AND (project_id IS NOT NULL OR reviewed_at IS NULL)
        )",
    )
    .statement()
    .await?;

    tx.schema()
        .alter("reviews", |table| {
            table
                .foreign_uuid("presentation_id")
                .index()
                .nullable()
                .constrained()
                .cascade_on_delete();
        })
        .await?;
    for change in [
        "ALTER TABLE reviews ALTER COLUMN dataset_id DROP NOT NULL",
        "ALTER TABLE reviews ADD CONSTRAINT reviews_about_check CHECK (num_nonnulls(dataset_id, presentation_id) = 1)",
        "CREATE UNIQUE INDEX reviews_waiting_presentation_unique ON reviews (presentation_id) WHERE approved IS NULL",
    ] {
        tx.query(change).statement().await?;
    }

    Ok(())
}
