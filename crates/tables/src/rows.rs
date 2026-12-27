//! The rows that fit a question.

use std::cmp::Ordering;
use std::ops::Range;

use serde::Serialize;
use serde_json::{Value, json};
use tokio::time::Instant;

use crate::ask::{self, MOST_COLUMNS, RowsAsked, Sort};
use crate::cell::{Cell, Kind, Values};
use crate::filter::{Filters, place};
use crate::table::{Column, Fold, Table};
use crate::{TableError, refused};

/// A longer text is not kept to sort or group by it.
const LONGEST_KEY: usize = 1000;

#[derive(Debug, Serialize)]
pub struct Rows {
    /// How many rows fit the filters, also those that are not given.
    pub fitting: u64,
    /// The name and type of each column that is given.
    pub columns: Vec<Value>,
    /// The values in the order of `columns`.
    pub rows: Vec<Vec<Value>>,
}

impl Table {
    pub async fn answer_rows(&self, asked: &RowsAsked, deadline: Instant) -> Result<Rows, TableError> {
        let limit = ask::limit(asked.limit)?;
        let given = self.given(asked.columns.as_deref())?;
        let mut read = Vec::new();
        let filters = Filters::check(self, &asked.filters, &mut read)?;
        let sorted = match &asked.sort {
            Some(Sort { column, descending }) => {
                Some((place(&mut read, self.find("sort.column", column)?), *descending))
            }
            None => None,
        };

        let (fitting, picked) = if filters.is_empty() && sorted.is_none() {
            let rows = self.rows();
            (rows, (0..rows.min(limit as u64)).collect())
        } else {
            let picking = Picking {
                filters,
                sorted,
                limit,
                fitting: 0,
                best: Vec::new(),
            };
            let picking = self.scan(&read, picking, deadline).await?;
            let picked: Vec<u64> = picking.best.into_iter().map(|(_, row)| row).collect();
            (picking.fitting, picked)
        };

        Ok(Rows {
            fitting,
            columns: given.iter().map(|&column| described(&self.columns()[column])).collect(),
            rows: self.values_of(&given, &picked, deadline).await?,
        })
    }

    /// The columns that the answer gives.
    fn given(&self, asked: Option<&[String]>) -> Result<Vec<usize>, TableError> {
        let Some(names) = asked else {
            return Ok((0..self.columns().len().min(MOST_COLUMNS)).collect());
        };
        ask::at_most("columns", names, MOST_COLUMNS)?;
        let mut given = Vec::new();
        for (number, name) in names.iter().enumerate() {
            place(&mut given, self.find(&format!("columns.{number}"), name)?);
        }
        Ok(given)
    }

    /// The values of these rows, in the order in which they were picked.
    async fn values_of(
        &self,
        given: &[usize],
        picked: &[u64],
        deadline: Instant,
    ) -> Result<Vec<Vec<Value>>, TableError> {
        let mut in_file = picked.to_vec();
        in_file.sort_unstable();
        let mut showing = Showing {
            kinds: given.iter().map(|&column| self.columns()[column].kind).collect(),
            rows: Vec::with_capacity(picked.len()),
        };
        let mut start = 0;
        for group in 0..self.groups() {
            let end = start + self.group_rows(group);
            let only: Vec<Range<usize>> = in_file
                .iter()
                .filter(|row| (start..end).contains(*row))
                .map(|row| {
                    let row = (row - start) as usize;
                    row..row + 1
                })
                .collect();
            if !only.is_empty() && !given.is_empty() {
                showing = self.group(group, Some(only), given, 0, showing, deadline).await?;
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
    json!({ "name": Cell::Text(column.name.as_str().into()).shown(column.kind), "type": column.kind() })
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
