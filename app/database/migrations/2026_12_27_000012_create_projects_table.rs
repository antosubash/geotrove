use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("projects", |table| {
            table.uuid("id").primary();
            table.string("name");
            table.foreign_id("owner_id").index().references("users").restrict_on_delete();
            table.enumeration("access", ["private", "shared", "public"]);
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("project_members", |table| {
            table.id();
            table.foreign_uuid("project_id").constrained().cascade_on_delete();
            table.foreign_id("user_id").index().constrained().cascade_on_delete();
            table.enumeration("role", ["viewer", "contributor"]);
            table.timestamp("expires_at").nullable();
            table.timestamps();

            table.unique(["project_id", "user_id"]);
        })
        .await?;

    tx.schema()
        .alter("datasets", |table| {
            // Not emptied by the database when a project is deleted: without a project, `agreed_access`
            // counts alone, so a dataset that its project kept from the public would open to everyone.
            table
                .foreign_uuid("project_id")
                .nullable()
                .index()
                .constrained()
                .restrict_on_delete();
            table.enumeration("agreed_access", ["shared", "public"]).nullable();
        })
        .await?;

    tx.schema()
        .alter("access_logs", |table| {
            // A guest has no account.
            table.foreign_id("user_id").nullable().change();
        })
        .await
}
