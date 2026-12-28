use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("datasets", |table| {
            table.boolean("keep_originals").default(false);
            // When an email told the owner which originals go, and which owner that was. Nothing goes without it.
            table.timestamp("originals_announced_at").nullable();
            table.big_integer("originals_announced_to").nullable();
        })
        .await?;

    tx.schema()
        .alter("images", |table| {
            // Set while the file of an original that nobody can open any more still has to be removed.
            table.timestamp("original_ended_at").nullable();
        })
        .await
}
