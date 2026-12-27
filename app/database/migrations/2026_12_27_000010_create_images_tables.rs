use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("datasets", |table| {
            table.enumeration("kind", ["data", "images"]).default("data");
        })
        .await?;
    tx.schema()
        .alter("dataset_versions", |table| {
            table.enumeration("kind", ["raster", "vector", "images"]).change();
            // An archive of photos is deleted once they are stored on their own.
            table.timestamp("original_deleted_at").nullable();
        })
        .await?;

    tx.schema()
        .create("images", |table| {
            table.uuid("id").primary();
            table.foreign_uuid("dataset_id").constrained().restrict_on_delete();
            table
                .foreign_uuid("version_id")
                .index()
                .references("dataset_versions")
                .restrict_on_delete();
            table.string("name");
            // SHA-256 of the original. Empty for a photo that could not be unpacked.
            table.string("checksum").length(64).nullable();
            table.string("original_key").nullable();
            // Not constrained, because the run names the image already.
            table.uuid("current_run_id").nullable();
            // What the camera's clock showed. It names no time zone.
            table.date_time("taken_at").nullable();
            table.raw_column("position", "geometry(Point, 4326)").nullable();
            table.double("direction").nullable();
            table.string("licence").nullable();
            table.text("credit").nullable();
            table.text("source_url").nullable();
            table.enumeration("state", ["waiting", "cleaned", "checked", "failed"]);
            table.text("failure_reason").nullable();
            table.timestamp("withheld_at").nullable();
            table.timestamps();

            table.unique(["dataset_id", "checksum"]);
            table.spatial_index("position");
        })
        .await?;
    tx.schema()
        .create("image_runs", |table| {
            table.uuid("id").primary();
            table.foreign_uuid("image_id").index().constrained().cascade_on_delete();
            table.jsonb("models");
            table.jsonb("areas");
            table.jsonb("unsure");
            table
                .foreign_id("checked_by")
                .nullable()
                .references("users")
                .null_on_delete();
            table.timestamp("checked_at").nullable();
            table.timestamp("created_at");
        })
        .await
}
