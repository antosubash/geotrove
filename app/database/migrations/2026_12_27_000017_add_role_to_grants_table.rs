use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    // Whoever has access already keeps what they had. An invitation gives the role once it is accepted.
    for name in ["grants", "invitations"] {
        tx.schema()
            .alter(name, |table| {
                table.enumeration("role", ["viewer", "editor"]).default("viewer");
            })
            .await?;
    }

    Ok(())
}
