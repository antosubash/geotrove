use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("users", |table| {
            table.boolean("is_admin").default(false);
            table.timestamp("disabled_at").nullable();
            table.timestamp("last_login_at").nullable();
        })
        .await?;

    tx.schema()
        .alter("dataset_versions", |table| {
            // Everything that was made from the original. Empty for versions converted before this column.
            table.big_integer("derived_bytes").nullable();
        })
        .await
}
