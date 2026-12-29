use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("chart_answers", |table| {
            table.id();
            table
                .foreign_uuid("version_id")
                .references("dataset_versions")
                .cascade_on_delete();
            table.string("question_hash");
            // JSON as a text. PostgreSQL would refuse some values of files as `jsonb`, and nothing searches in it.
            table.text("answer");
            table.timestamp("used_at").index();

            table.unique(["version_id", "question_hash"]);
        })
        .await
}
