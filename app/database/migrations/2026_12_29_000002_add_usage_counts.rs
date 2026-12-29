use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("access_logs", |table| {
            // Whether a search engine sent the request. Its name is not kept.
            table.boolean("robot").default(false);
            // The counting reads one day after the other.
            table.index(["created_at"]);
        })
        .await?;

    tx.schema()
        .create("usage_days", |table| {
            table.id();
            // Not constrained: the totals of the whole system keep what was counted before a dataset was deleted.
            table.foreign_uuid("dataset_id");
            table.date("day");
            table.enumeration("through", ["browser", "script", "assistant"]);
            table.big_integer("opens");
            table.big_integer("downloads");
            table.unique(["dataset_id", "day", "through"]);
        })
        .await
}
