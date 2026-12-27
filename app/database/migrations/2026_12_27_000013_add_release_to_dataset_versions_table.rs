use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("dataset_versions", |table| {
            table.timestamp("released_at").nullable();
            table.boolean("needs_release").default(false);
            table.text("change_note").nullable();
            table.string("checksum").length(64).nullable();
        })
        .await?;

    // What people see today stays visible.
    tx.query("UPDATE dataset_versions SET released_at = coalesce(updated_at, now()) WHERE status = 'ready'")
        .update()
        .await?;

    Ok(())
}
