use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("images", |table| {
            // The places that a person has marked and that are not covered yet, each as left, top, right and bottom.
            table.jsonb("cover_areas").nullable();
        })
        .await
}
