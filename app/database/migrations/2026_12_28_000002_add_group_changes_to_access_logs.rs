use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("access_logs", |table| {
            table.enumeration("action", ["download", "open", "group_change"]).change();
            table.jsonb("details").nullable();
        })
        .await?;

    tx.schema()
        .alter("group_members", |table| {
            // A name and no id: the record must outlast the account.
            table.string("added_by").nullable();
        })
        .await?;

    // People choose a group by its name, so "Soil team" and "soil team" cannot be two.
    tx.query("CREATE UNIQUE INDEX groups_name_lower_unique ON groups (lower(name))")
        .statement()
        .await?;

    Ok(())
}
