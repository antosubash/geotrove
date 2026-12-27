use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("access_logs", |table| {
            table.enumeration("action", ["download", "open"]).change();
            // Opening a page has no place in a file, and may happen before there is one. Guests
            // have no account.
            table.foreign_id("user_id").nullable().change();
            table.foreign_uuid("version_id").nullable().change();
            table.big_integer("bytes_from").nullable().change();
            // For the log page, and for finding out whether a visit was already written.
            table.index(["dataset_id", "user_id", "created_at"]);
            table.drop_index(["dataset_id"]);
        })
        .await
}
