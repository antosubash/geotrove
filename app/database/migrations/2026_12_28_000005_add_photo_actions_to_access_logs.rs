use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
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
                    ],
                )
                .change();
            // Not constrained: the log must outlast the photo.
            table.foreign_uuid("image_id").nullable();
        })
        .await
}
