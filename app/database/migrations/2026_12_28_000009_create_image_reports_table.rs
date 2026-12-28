use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("image_reports", |table| {
            table.uuid("id").primary();
            table
                .foreign_uuid("dataset_id")
                .index()
                .constrained()
                .cascade_on_delete();
            // A report outlives its photo.
            table
                .foreign_uuid("image_id")
                .index()
                .nullable()
                .constrained()
                .null_on_delete();
            table
                .foreign_id("user_id")
                .index()
                .nullable()
                .constrained()
                .null_on_delete();
            table.enumeration("reason", ["private", "offensive", "rights", "mistake"]);
            // Whether others do not see the photo until someone has decided.
            table.boolean("hides");
            table.text("note").nullable();
            table
                .enumeration("decision", ["keep", "withhold", "corrected", "deleted"])
                .nullable();
            // The copy that a person kept. It has no row of its own any more once a newer one has replaced it for long.
            table.uuid("kept_run_id").nullable();
            table
                .foreign_id("decided_by")
                .nullable()
                .references("users")
                .null_on_delete();
            table.timestamp("decided_at").nullable();
            table.timestamp("created_at");
        })
        .await
}
