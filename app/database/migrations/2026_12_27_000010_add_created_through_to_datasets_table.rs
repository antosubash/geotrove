use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("datasets", |table| {
            // Not constrained: tokens end, and a backup leaves them out. Their ids are never used again.
            table.big_integer("created_through").nullable();
        })
        .await
}
