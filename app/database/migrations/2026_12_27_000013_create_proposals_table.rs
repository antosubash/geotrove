use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("proposals", |table| {
            table.uuid("id").primary();
            table.foreign_id("user_id").index().constrained().cascade_on_delete();
            table.foreign_uuid("dataset_id").index().constrained().cascade_on_delete();
            // Not a foreign key: a backup leaves the tokens out, and could not be restored.
            table.big_integer("token_id");
            table.jsonb("change");
            table.timestamp("expires_at");
            table.timestamp("answered_at").nullable();
            table.boolean("confirmed").nullable();
            table.timestamps();
        })
        .await
}
