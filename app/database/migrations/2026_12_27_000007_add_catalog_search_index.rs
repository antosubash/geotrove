use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("datasets", |table| {
            // `simple`, because an institute writes in several languages.
            table
                .full_text(["title", "description", "keywords"])
                .language("simple");
        })
        .await
}
