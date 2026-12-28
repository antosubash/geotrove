use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("access_logs", |table| {
            table
                .enumeration("action", ["download", "open", "group_change", "owner_change"])
                .change();
        })
        .await
}
