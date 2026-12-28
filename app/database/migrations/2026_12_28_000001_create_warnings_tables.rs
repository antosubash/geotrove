use laravel::db::{self, Transaction};
use laravel::time::Timestamp;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    // One row for each kind of fault, which is used again when the fault comes back.
    tx.schema()
        .create("warnings", |table| {
            table.string("kind").primary();
            table.string("message");
            table.timestamp("since");
            table.timestamp("ended_at").nullable();
            // When administrators last got an email about this kind.
            table.timestamp("emailed_at").nullable();
            // Whether they still wait to hear that the fault is over.
            table.boolean("announced").default(false);
            // Emails that could not be sent since the fault began.
            table.big_integer("failures").default(0);
        })
        .await?;

    // A single row. `scripts/backup.sh` writes its two times.
    tx.schema()
        .create("monitoring", |table| {
            table.big_integer("id").primary();
            table.timestamp("installed_at");
            table.timestamp("checked_at").nullable();
            table.timestamp("backup_succeeded_at").nullable();
            table.timestamp("backup_failed_at").nullable();
        })
        .await?;
    let now: Timestamp = laravel::now().into();
    db::query!("INSERT INTO monitoring (id, installed_at) VALUES (1, {now})")
        .insert()
        .await?;

    Ok(())
}
