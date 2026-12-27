use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("invitations", |table| {
            table.uuid("id").primary();
            // Empty for someone invited on the server, and once the dataset is gone. The person can
            // still make their account then, but gets no access.
            table.foreign_uuid("dataset_id").nullable().constrained().null_on_delete();
            table.string("email");
            // SHA-256 of the secret in the link, so that reading the database opens no invitation.
            table.string("token_hash").length(64).unique();
            table
                .foreign_id("invited_by")
                .nullable()
                .index()
                .references("users")
                .null_on_delete();
            table.timestamp("access_until").nullable();
            table.timestamp("expires_at");
            table.timestamp("accepted_at").nullable();
            table.timestamps();

            table.unique(["dataset_id", "email"]);
        })
        .await
}
