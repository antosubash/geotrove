//! The rows that fit a question.

use std::cmp::Ordering;
use std::ops::Range;

use serde::Serialize;
use serde_json::{Value, json};

use crate::ask::{self, MOST_COLUMNS, MOST_ROWS, MOST_SKIPPED, RowsAsked, Sort};
use crate::cell::{Cell, Kind, Values};
use crate::filter::{Filters, place};
use crate::table::{Column, Fold, Source, Table};
use crate::{TableError, refused};

/// A longer text is not kept to sort or group by it.
const LONGEST_KEY: usize = 1000;

#[derive(Debug, Serialize)]
pub struct Rows {
    /// How many rows fit the filters, also those that are not given.
    pub fitting: u64,
    /// How many columns can be given.
    pub column_count: usize,
    /// The name and type of each column that is given.
    pub columns: Vec<Value>,
    /// The values in the order of `columns`.
    pub rows: Vec<Vec<Value>>,
}

impl<S: Source> Table<S> {
    pub fn answer_rows(&self, asked: &RowsAsked) -> Result<Rows, TableError> {
        let limit = ask::limit(asked.limit, MOST_ROWS)?;
        let given = self.given(asked)?;
        let mut read = Vec::new();
        let filters = Filters::check(self, &asked.filters, &mut read)?;
        let sorted = match &asked.sort {
            Some(Sort { column, descending }) => {
                Some((place(&mut read, self.find("sort.column", column)?), *descending))
            }
            None => None,
        };
        let skip = asked.skip.unwrap_or(0);
        if sorted.is_some() && skip > MOST_SKIPPED {
            return Err(refused(
                "skip",
                "This can be at most 1000 with an order. Use a filter to start later.",
            ));
        }

        let (fitting, picked) = if filters.is_empty() && sorted.is_none() {
            let rows = self.rows();
            (
                rows,
                (skip.min(rows)..skip.saturating_add(limit as u64).min(rows)).collect(),
            )
        } else {
            let mut picking = Picking {
                filters,
                sorted,
                // Rows in the order of the file never move, so those before need not be kept.
                skip: if sorted.is_none() { skip } else { 0 },
                limit: if sorted.is_none() { limit } else { limit + skip as usize },
                fitting: 0,
                best: Vec::new(),
            };
            self.scan(&read, &mut picking)?;
            let kept = if sorted.is_none() { 0 } else { skip as usize };
            let picked: Vec<u64> = picking.best.into_iter().skip(kept).map(|(_, row)| row).collect();
            (picking.fitting, picked)
        };

        Ok(Rows {
            fitting,
            column_count: self.columns().len(),
            columns: given.iter().map(|&column| described(&self.columns()[column])).collect(),
            rows: self.values_of(&given, &picked)?,
        })
    }

    /// The columns that the answer gives.
    fn given(&self, asked: &RowsAsked) -> Result<Vec<usize>, TableError> {
        let Some(names) = &asked.columns else {
            let all = 0..self.columns().len();
            return Ok(all.skip(asked.skip_columns.unwrap_or(0)).take(MOST_COLUMNS).collect());
        };
        ask::at_most("columns", names, MOST_COLUMNS)?;
        let mut given = Vec::new();
        for (number, name) in names.iter().enumerate() {
            place(&mut given, self.find(&format!("columns.{number}"), name)?);
        }
        Ok(given)
    }

    /// The values of these rows, in the order in which they were picked.
    fn values_of(&self, given: &[usize], picked: &[u64]) -> Result<Vec<Vec<Value>>, TableError> {
        let mut in_file = picked.to_vec();
        in_file.sort_unstable();
        let mut showing = Showing {
            kinds: given.iter().map(|&column| self.columns()[column].kind).collect(),
            rows: Vec::with_capacity(picked.len()),
        };
        let mut start = 0;
        for (group, rows) in self.group_rows().enumerate() {
            let end = start + rows;
            let only: Vec<Range<usize>> = in_file
                .iter()
                .filter(|row| (start..end).contains(*row))
                .map(|row| {
                    let row = (row - start) as usize;
                    row..row + 1
                })
                .collect();
            if !only.is_empty() && !given.is_empty() {
                self.group(group, Some(only), given, 0, &mut showing)?;
            }
            start = end;
        }
        let place = |row: &u64| in_file.binary_search(row).ok();
        Ok(picked
            .iter()
            .filter_map(|row| showing.rows.get_mut(place(row)?).map(std::mem::take))
            .collect())
    }
}

pub(crate) fn described(column: &Column) -> Value {
    json!({ "name": column.name, "type": column.kind() })
}

/// Refuses a value that is too long to be kept while the rest of the table is read.
pub(crate) fn check_key(field: &str, cell: &Cell) -> Result<(), TableError> {
    if cell.text_bytes() > LONGEST_KEY {
        return Err(refused(field, "This column has texts that are too long for this."));
    }
    Ok(())
}

/// Finds the numbers of the rows to give.
struct Picking {
    filters: Filters,
    /// The place of the column to sort by, and whether the highest comes first.
    sorted: Option<(usize, bool)>,
    /// How many of the first rows that fit are left out.
    skip: u64,
    limit: usize,
    fitting: u64,
    /// In the order of the answer.
    best: Vec<(Cell<'static>, u64)>,
}

impl Picking {
    fn order(&self, a: &Cell, b: &Cell) -> Ordering {
        // Empty values come last either way.
        let empty = a.is_empty().cmp(&b.is_empty());
        match self.sorted {
            Some((_, true)) => empty.then_with(|| b.cmp(a)),
            _ => empty.then_with(|| a.cmp(b)),
        }
    }
}

impl Fold for Picking {
    fn batch(&mut self, first_row: u64, rows: usize, columns: &[Values]) -> Result<(), TableError> {
        let mut cells = Vec::with_capacity(columns.len());
        for row in 0..rows {
            cells.clear();
            cells.extend(columns.iter().map(|column| column.cell(row)));
            if !self.filters.fit(&cells) {
                continue;
            }
            self.fitting += 1;
            if self.fitting <= self.skip {
                continue;
            }
            let key = self.sorted.map_or(&Cell::Empty, |(place, _)| &cells[place]);
            check_key("sort.column", key)?;
            // Rows with the same value keep the order of the file.
            let at = self.best.partition_point(|(other, _)| self.order(other, key).is_le());
            if at < self.limit {
                self.best.truncate(self.limit - 1);
                self.best.insert(at, (key.keep(), first_row + row as u64));
            }
        }
        Ok(())
    }
}

/// Collects rows for the answer, in the order of the file.
struct Showing {
    kinds: Vec<Kind>,
    rows: Vec<Vec<Value>>,
}

impl Fold for Showing {
    fn batch(&mut self, _: u64, rows: usize, columns: &[Values]) -> Result<(), TableError> {
        self.rows.extend((0..rows).map(|row| {
            let cells = columns.iter().zip(&self.kinds);
            cells.map(|(column, &kind)| column.cell(row).shown(kind)).collect()
        }));
        Ok(())
    }
}
