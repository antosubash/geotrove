use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("access_logs", |table| {
            table
                .enumeration("through", ["browser", "script", "assistant"])
                .default("browser");
            // Not constrained: the log must outlast the token.
            table.big_integer("token_id").nullable();
        })
        .await
}
