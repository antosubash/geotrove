use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("presentations", |table| {
            table.uuid("id").primary();
            // Closing an account says what becomes of them.
            table
                .foreign_id("author_id")
                .index()
                .references("users")
                .restrict_on_delete();
            // Deleting a project ends the publishing first.
            table
                .foreign_uuid("project_id")
                .index()
                .nullable()
                .constrained()
                .restrict_on_delete();
            table.enumeration("kind", ["map", "story", "dashboard"]);
            table.jsonb("draft");
            table.integer("revision").default(0);
            // Not a foreign key, like the token of a proposal: it may have ended since.
            table.big_integer("drafted_through").nullable();
            table.boolean("open_to_assistants").default(false);
            table.jsonb("published").nullable();
            table.timestamp("published_at").nullable();
            table.boolean("for_everyone").default(false);
            table.timestamps();
        })
        .await?;
    tx.query(
        "ALTER TABLE presentations ADD CONSTRAINT presentations_published_check CHECK (
            (project_id IS NULL) = (published IS NULL) AND (project_id IS NULL) = (published_at IS NULL)
            AND (project_id IS NOT NULL OR NOT for_everyone)
        )",
    )
    .statement()
    .await?;

    tx.schema()
        .create("presentation_versions", |table| {
            table.id();
            table.foreign_uuid("presentation_id").constrained().cascade_on_delete();
            table
                .foreign_uuid("version_id")
                .index()
                .references("dataset_versions")
                .cascade_on_delete();
            table.boolean("in_draft");
            table.boolean("in_published");

            table.unique(["presentation_id", "version_id"]);
        })
        .await
}
