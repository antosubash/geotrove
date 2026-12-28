use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("image_deletions", |table| {
            table.id();
            // Neither is constrained: this list says what is gone, also to a restored backup.
            table.foreign_uuid("image_id").index();
            table.foreign_uuid("version_id");
            table.timestamp("deleted_at");
            table.timestamp("files_deleted_at").nullable();
        })
        .await?;

    tx.schema()
        .alter("access_logs", |table| {
            table
                .enumeration(
                    "action",
                    [
                        "download",
                        "open",
                        "group_change",
                        "owner_change",
                        "admin_open",
                        "withhold",
                        "show_again",
                        "delete_photo",
                    ],
                )
                .change();
        })
        .await
}
