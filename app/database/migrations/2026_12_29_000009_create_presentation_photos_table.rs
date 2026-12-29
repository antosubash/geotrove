use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("presentation_photos", |table| {
            table.id();
            table.foreign_uuid("presentation_id").constrained().cascade_on_delete();
            table
                .foreign_uuid("image_id")
                .index()
                .references("images")
                .cascade_on_delete();
            table.boolean("in_draft");
            table.boolean("in_published");

            table.unique(["presentation_id", "image_id"]);
        })
        .await
}
