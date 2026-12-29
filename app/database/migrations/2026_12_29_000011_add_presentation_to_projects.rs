use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("projects", |table| {
            // Markdown, as in a story.
            table.text("about").nullable();
            // No foreign key: it counts only while that one is published here, which every reading checks. A key that
            // empties this column would lock the project after the presentation, the other way round than publishing.
            table.uuid("leading_presentation_id").nullable();
        })
        .await
}
