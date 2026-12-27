use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("datasets", |table| {
            // One per line, so that the catalog can search them as text.
            table.text("keywords").default("");
            table.text("authors").default("");
            table.date("covers_from").nullable();
            table.date("covers_to").nullable();
            table.text("source_url").nullable();
            table.string("source_doi").nullable();
        })
        .await
}
