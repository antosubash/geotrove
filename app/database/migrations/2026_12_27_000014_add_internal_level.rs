use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("datasets", |table| {
            table
                .enumeration("agreed_access", ["shared", "internal", "public"])
                .nullable()
                .change();
        })
        .await?;

    tx.schema()
        .alter("projects", |table| {
            table
                .enumeration("access", ["private", "shared", "internal", "public"])
                .change();
        })
        .await
}
