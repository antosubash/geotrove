use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("image_reports", |table| {
            // Of someone without an account who wants to know what became of the report. It goes once that is decided.
            table.string("email").nullable();
            // Of the email about it.
            table.string("language").nullable();
        })
        .await
}
