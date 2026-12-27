use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query("CREATE EXTENSION IF NOT EXISTS postgis").statement().await?;

    tx.schema()
        .create("dataset_versions", |table| {
            table.uuid("id").primary();
            table.foreign_uuid("dataset_id").constrained().restrict_on_delete();
            table.integer("number");
            table.enumeration("kind", ["raster", "vector"]);
            table.enumeration("status", ["uploading", "converting", "ready", "failed"]);
            table.text("failure_reason").nullable();
            table.string("original_key");
            table.string("original_name");
            table.big_integer("size_bytes");
            table.big_integer("convert_bytes").nullable();
            table.text("upload_id").nullable();
            table.jsonb("meta").nullable();
            table.raw_column("footprint", "geometry(Polygon, 4326)").nullable();
            table.timestamps();

            table.unique(["dataset_id", "number"]);
            table.spatial_index("footprint");
        })
        .await
}
