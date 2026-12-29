//! How often datasets were opened and downloaded, counted from the access log. The counts name nobody.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use laravel::context;
use laravel::db::{self, FromRow};
use laravel::str::Uuid;
use serde::Serialize;
use woothee::parser::Parser;

/// Kept in the context of a request, for whoever writes the access log during it.
const ROBOT: &str = "robot";

/// Notes whether the request comes from a search engine. Ordinary programs, such as `curl`, do not count as one.
pub fn note_robot(user_agent: &str) {
    static PARSER: LazyLock<Parser> = LazyLock::new(Parser::new);

    let is_robot = PARSER
        .parse(user_agent)
        .is_some_and(|agent| agent.category == "crawler");
    context::add_hidden(ROBOT, is_robot);
}

/// Whether a search engine asks. False outside a request.
pub fn by_robot() -> bool {
    context::get_hidden(ROBOT).unwrap_or(false)
}

/// Counts all days since the last count that are over, in one statement, so that no line is held here. Counting a day
/// again gives the same numbers.
///
/// An opening is a line of the log. A download is one person and version on one day, however many pieces it had. The log
/// does not tell guests apart, so for them each piece that starts at the first byte is one. The owner counts nothing, nor
/// do search engines and administrators who opened the dataset for an hour.
pub async fn count() -> laravel::Result<()> {
    let now = laravel::now();
    db::query!(
        "with lines as (
            select l.id, l.dataset_id, l.user_id, l.version_id, l.action, l.through, l.bytes_from, l.created_at,
                l.created_at::date as day
            from access_logs l
            join datasets d on d.id = l.dataset_id
            where l.created_at >= coalesce((select max(day) + 1 from usage_days), '-infinity'::date)
                and l.created_at < date_trunc('day', {now}::timestamp)
                and l.action in ('open', 'download')
                and not l.robot
                and l.user_id is distinct from d.owner_id
                and not exists (
                    select 1 from admin_openings a
                    where a.user_id = l.user_id and a.dataset_id = l.dataset_id
                        and l.created_at >= a.created_at and l.created_at < a.expires_at
                )
        ),
        counted as (
            select dataset_id, day, through, action from lines where action = 'open'
            union all
            (
                select distinct on (dataset_id, day, user_id, version_id) dataset_id, day, through, action
                from lines
                where action = 'download' and user_id is not null
                order by dataset_id, day, user_id, version_id, created_at, id
            )
            union all
            select dataset_id, day, through, action from lines
            where action = 'download' and user_id is null and coalesce(bytes_from, 0) = 0
        )
        insert into usage_days (dataset_id, day, through, opens, downloads)
        select dataset_id, day, through, count(*) filter (where action = 'open'),
            count(*) filter (where action = 'download')
        from counted
        group by dataset_id, day, through
        on conflict (dataset_id, day, through) do update set opens = excluded.opens, downloads = excluded.downloads"
    )
    .insert()
    .await?;

    Ok(())
}

/// How often in all, up to the day before the last count.
#[derive(FromRow, Serialize)]
pub struct Totals {
    pub opens: i64,
    pub downloads: i64,
}

pub async fn totals(dataset_id: Uuid) -> laravel::Result<Totals> {
    let row = db::query!(
        "select coalesce(sum(opens), 0)::bigint as opens, coalesce(sum(downloads), 0)::bigint as downloads
        from usage_days where dataset_id = {dataset_id}"
    )
    .select_one()
    .await?;

    Ok(match row {
        Some(row) => Totals {
            opens: row.try_get("opens")?,
            downloads: row.try_get("downloads")?,
        },
        None => Totals { opens: 0, downloads: 0 },
    })
}

/// How often by each way in.
#[derive(Clone, Copy, Default, Serialize)]
pub struct Ways {
    browser: i64,
    script: i64,
    assistant: i64,
}

#[derive(Serialize)]
pub struct Month {
    /// Such as `2026-12`.
    month: String,
    opens: Ways,
    downloads: Ways,
}

/// The months of one dataset, or of all of them together, newest first: from the first with a count to this one, also
/// those without any.
pub async fn months(dataset_id: Option<Uuid>) -> laravel::Result<Vec<Month>> {
    let now = laravel::now();
    let rows = db::query!(
        "with counted as (
            select date_trunc('month', day) as month, through, sum(opens)::bigint as opens,
                sum(downloads)::bigint as downloads
            from usage_days
            where {dataset_id}::uuid is null or dataset_id = {dataset_id}::uuid
            group by 1, 2
        )
        select to_char(m.month, 'YYYY-MM') as month, c.through, c.opens, c.downloads
        from generate_series(
            (select min(month) from counted), date_trunc('month', {now}::timestamp), interval '1 month'
        ) as m(month)
        left join counted c on c.month = m.month"
    )
    .select()
    .await?;

    let mut months: BTreeMap<String, (Ways, Ways)> = BTreeMap::new();
    for row in rows {
        let (opens, downloads) = months.entry(row.try_get("month")?).or_default();
        let through: Option<String> = row.try_get("through")?;
        let Some(through) = through else {
            continue;
        };
        let (opened, downloaded): (i64, i64) = (row.try_get("opens")?, row.try_get("downloads")?);
        match through.as_str() {
            "browser" => (opens.browser, downloads.browser) = (opened, downloaded),
            "script" => (opens.script, downloads.script) = (opened, downloaded),
            _ => (opens.assistant, downloads.assistant) = (opened, downloaded),
        }
    }

    Ok(months
        .into_iter()
        .rev()
        .map(|(month, (opens, downloads))| Month {
            month,
            opens,
            downloads,
        })
        .collect())
}
