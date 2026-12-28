use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("images", |table| {
            // How often covering this photo has ended in an error, and when to try again.
            table.integer("cover_tries").default(0);
            table.timestamp("cover_after").nullable();
        })
        .await
}
