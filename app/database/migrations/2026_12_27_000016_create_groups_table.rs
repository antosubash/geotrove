use laravel::db::{Transaction, col};

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("groups", |table| {
            table.id();
            table.string("name").unique();
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("group_members", |table| {
            table.id();
            table.foreign_id("group_id").constrained().cascade_on_delete();
            table.foreign_id("user_id").index().constrained().cascade_on_delete();
            table.timestamps();

            table.unique(["group_id", "user_id"]);
        })
        .await?;

    // Either names a person or a group.
    for (name, thing) in [("grants", "dataset_id"), ("project_members", "project_id")] {
        tx.schema()
            .alter(name, |table| {
                table.big_integer("user_id").nullable().change();
                table
                    .foreign_id("group_id")
                    .nullable()
                    .index()
                    .constrained()
                    .cascade_on_delete();
                table.unique([thing, "group_id"]);
                table.check(
                    format!("{name}_person_or_group_check"),
                    (col("user_id").is_null() & col("group_id").is_not_null())
                        | (col("user_id").is_not_null() & col("group_id").is_null()),
                );
            })
            .await?;
    }

    Ok(())
}
