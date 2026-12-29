use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("datasets", |table| {
            // What people have to accept who ask for access.
            table.text("terms").nullable();
        })
        .await?;
    tx.schema()
        .create("access_requests", |table| {
            table.uuid("id").primary();
            // One that was never answered outlives its dataset, so that whoever sent it sees what became of it.
            table
                .foreign_uuid("dataset_id")
                .index()
                .nullable()
                .constrained()
                .null_on_delete();
            table
                .foreign_id("user_id")
                .index()
                .nullable()
                .constrained()
                .cascade_on_delete();
            // Of someone without an account.
            table.string("name").nullable();
            table.string("email").nullable();
            table.text("reason");
            // As they were when they were accepted.
            table.text("terms").nullable();
            table.timestamp("terms_accepted_at").nullable();
            table.enumeration("decision", ["granted", "refused"]).nullable();
            table.text("answer").nullable();
            table.timestamp("decided_at").nullable();
            // Set when it ends without a decision.
            table.timestamp("ended_at").nullable();
            table.timestamp("created_at");
            table.timestamp("updated_at");
        })
        .await?;
    // Two at the same moment would otherwise both find none.
    tx.query(
        "CREATE UNIQUE INDEX access_requests_waiting_unique ON access_requests (dataset_id, user_id)
         WHERE decision IS NULL AND ended_at IS NULL",
    )
    .statement()
    .await?;

    Ok(())
}
