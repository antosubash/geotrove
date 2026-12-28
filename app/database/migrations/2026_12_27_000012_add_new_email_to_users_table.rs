use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("users", |table| {
            // Not unique: anyone can type an address, and only a confirmed one may keep others out.
            table.string("new_email").nullable();
        })
        .await
}
