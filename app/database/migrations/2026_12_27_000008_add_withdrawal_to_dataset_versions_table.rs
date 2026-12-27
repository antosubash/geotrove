use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("dataset_versions", |table| {
            table.timestamp("withdrawn_at").nullable();
            table.text("withdrawn_reason").nullable();
        })
        .await
}
