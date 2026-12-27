use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("attachments", |table| {
            table.uuid("id").primary();
            table.foreign_uuid("version_id").index().references("dataset_versions").restrict_on_delete();
            table.text("name");
            table.big_integer("size_bytes");
            table.string("checksum").length(32);
            table.string("key");
        })
        .await?;

    tx.schema()
        .create("zenodo_imports", |table| {
            table
                .uuid("version_id")
                .primary()
                .references("dataset_versions")
                .cascade_on_delete();
            table.big_integer("record_id");
            table.string("checksum").length(32);
            table.timestamp("files_removed_at").nullable();
        })
        .await?;

    tx.schema()
        .alter("dataset_versions", |table| {
            table
                .enumeration("status", ["importing", "uploading", "converting", "ready", "failed"])
                .change();
        })
        .await?;

    tx.schema()
        .alter("access_logs", |table| {
            table.foreign_uuid("attachment_id").nullable();
        })
        .await
}
