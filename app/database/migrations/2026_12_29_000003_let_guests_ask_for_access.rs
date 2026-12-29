use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("access_requests", |table| {
            // The one in which someone without an account gets the answer.
            table.string("language").nullable();
        })
        .await?;
    // Beside the one for people with an account, which never compares rows without one.
    tx.query(
        "CREATE UNIQUE INDEX access_requests_guest_waiting_unique ON access_requests (dataset_id, email)
         WHERE user_id IS NULL AND decision IS NULL AND ended_at IS NULL",
    )
    .statement()
    .await?;

    Ok(())
}
