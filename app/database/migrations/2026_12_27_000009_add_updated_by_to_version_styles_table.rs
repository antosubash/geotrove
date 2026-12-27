use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("version_styles", |table| {
            // Who saved the style last. Empty once that account is gone.
            table
                .foreign_id("updated_by")
                .nullable()
                .index()
                .references("users")
                .null_on_delete();
        })
        .await
}
