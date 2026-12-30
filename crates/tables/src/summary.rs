//! Counts, sums and the like, for all rows or for groups of them.

use std::cmp::Ordering;
use std::collections::HashMap;

use serde::Serialize;
use serde_json::Value;

use crate::ask::{
    self, Across, Calculation, MOST_ACROSS, MOST_GROUPED, MOST_IN_ORDER, MOST_ROWS, MOST_SUMMARIES, SummaryAsked,
};
use crate::cell::{Cell, Kind, Values, shown_real};
use crate::filter::{Filters, place};
use crate::rows::check_key;
use crate::step::Steps;
use crate::table::{Fold, Source, Table};
use crate::{TableError, refused};

/// All groups are in memory until the last row is read.
const MOST_GROUPS: usize = 5000;

/// Raise this when the same question about the same table gets another answer, such as after a fix. The app keeps answers,
/// and asks again when this has changed.
pub const SUMMARY_VERSION: u32 = 1;

#[derive(Debug, Serialize)]
pub struct Summaries {
    /// How many rows fit the filters.
    pub fitting: u64,
    /// How many groups there are, also those that are not given.
    pub group_count: usize,
    pub groups: Vec<Group>,
}

#[derive(Debug, Serialize)]
pub struct Group {
    /// The values of `group_by`, in its order.
    pub values: Vec<Value>,
    pub rows: u64,
    /// In the order of the question.
    pub summaries: Vec<Value>,
}

impl<S: Source> Table<S> {
    pub fn answer_summary(&self, asked: &SummaryAsked) -> Result<Summaries, TableError> {
        if let Some(across) = &asked.across {
            return self.answer_across(asked, across);
        }
        let limit = match asked.limit {
            None if asked.in_order => MOST_IN_ORDER,
            limit if asked.in_order => ask::limit(limit, MOST_IN_ORDER)?,
            limit => ask::limit(limit, MOST_ROWS)?,
        };
        if asked.in_order && asked.lowest_first {
            return Err(refused("lowest_first", "Leave this out with `in_order`."));
        }
        ask::at_most("group_by", &asked.group_by, MOST_GROUPED)?;
        ask::at_most("summaries", &asked.summaries, MOST_SUMMARIES)?;
        let mut read = Vec::new();
        let filters = Filters::check(self, &asked.filters, &mut read)?;
        let mut grouped = Vec::new();
        for (number, group_by) in asked.group_by.iter().enumerate() {
            let field = format!("group_by.{number}");
            let column = self.find(&field, group_by.column())?;
            let kind = self.columns()[column].kind;
            let steps = match group_by.step() {
                Some(step) => Some(Steps::check(&format!("{field}.step"), step, kind)?),
                None => None,
            };
            grouped.push(Grouped {
                place: place(&mut read, column),
                kind: steps.as_ref().map_or(kind, Steps::kind),
                steps,
            });
        }
        let mut summed = Vec::new();
        for (number, summary) in asked.summaries.iter().enumerate() {
            let field = format!("summaries.{number}.column");
            summed.push(self.summed(field, summary.of, &summary.column, &mut read)?);
        }

        let summing = self.sum_up(filters, grouped, summed, &read)?;
        if asked.in_order && asked.limit.is_none() && summing.groups.len() > MOST_IN_ORDER {
            let count = summing.groups.len();
            return Err(refused(
                "group_by",
                format!(
                    "There are {count} groups, and an answer has at most {MOST_IN_ORDER}. Group by larger steps, use \
                     filters, or set a `limit` to get only the first ones."
                ),
            ));
        }
        let order = match (asked.in_order, asked.lowest_first) {
            (true, _) => Order::Own,
            (false, true) => Order::LowestFirst,
            (false, false) => Order::HighestFirst,
        };
        summing.answer(order, limit)
    }

    /// The groups are the columns, not values of the rows, so all rows that fit are summed up together and then taken
    /// apart.
    fn answer_across(&self, asked: &SummaryAsked, across: &Across) -> Result<Summaries, TableError> {
        for (field, given) in [
            ("group_by", !asked.group_by.is_empty()),
            ("summaries", !asked.summaries.is_empty()),
            ("lowest_first", asked.lowest_first),
            ("in_order", asked.in_order),
            ("limit", asked.limit.is_some()),
        ] {
            if given {
                return Err(refused(field, "Leave this out with `across`."));
            }
        }
        if across.columns.is_empty() {
            return Err(refused("across.columns", "Name at least one column."));
        }
        ask::at_most("across.columns", &across.columns, MOST_ACROSS)?;
        let mut read = Vec::new();
        let filters = Filters::check(self, &asked.filters, &mut read)?;
        let mut summed = Vec::new();
        for (number, column) in across.columns.iter().enumerate() {
            let field = format!("across.columns.{number}");
            summed.push(self.summed(field, across.of, column, &mut read)?);
        }
        let summing = self.sum_up(filters, Vec::new(), summed, &read);
        let all = summing
            .and_then(|summing| summing.answer(Order::Own, 1))
            .map_err(|error| match error {
                // What goes wrong in a column is named as the question names it.
                TableError::Refused { field, message } => {
                    let field = field.replacen("summaries", "across.columns", 1);
                    // A column is named there as it is, without a field of its own.
                    refused(field.trim_end_matches(".column"), message)
                }
                other => other,
            })?;

        let results = all.groups.into_iter().next().map(|group| group.summaries);
        let numbers: Option<Vec<i64>> = across.columns.iter().map(|name| name.parse().ok()).collect();
        let values: Vec<Value> = match &numbers {
            Some(numbers) => numbers.iter().copied().map(Value::from).collect(),
            None => across.columns.iter().cloned().map(Value::from).collect(),
        };
        let mut groups: Vec<Group> = values
            .into_iter()
            .zip(results.unwrap_or_default())
            .map(|(value, result)| Group {
                values: vec![value],
                rows: all.fitting,
                summaries: vec![result],
            })
            .collect();
        // Numbers have a place on a line of their own, whatever order they were named in.
        if numbers.is_some() {
            groups.sort_by_key(|group| group.values[0].as_i64());
        }
        // As with groups of rows: without a row that fits there is nothing to show.
        if all.fitting == 0 {
            groups.clear();
        }
        Ok(Summaries {
            fitting: all.fitting,
            group_count: groups.len(),
            groups,
        })
    }

    fn summed(&self, field: String, of: Calculation, name: &str, read: &mut Vec<usize>) -> Result<Summed, TableError> {
        let column = self.find(&field, name)?;
        let kind = self.columns()[column].kind;
        if matches!(of, Calculation::Sum | Calculation::Mean) && !kind.is_number() {
            return Err(refused(field, "`sum` and `mean` need a column of numbers."));
        }
        Ok(Summed {
            of,
            place: place(read, column),
            kind,
        })
    }

    /// Reads the columns in `read` and counts every row that fits.
    fn sum_up(
        &self,
        filters: Filters,
        grouped: Vec<Grouped>,
        summed: Vec<Summed>,
        read: &[usize],
    ) -> Result<Summing, TableError> {
        let mut summing = Summing {
            filters,
            grouped,
            summed,
            fitting: 0,
            places: HashMap::new(),
            groups: Vec::new(),
        };
        if summing.grouped.is_empty() {
            // Without groups there is one answer, also if no row fits.
            summing.group(Vec::new());
        }
        if read.is_empty() {
            summing.fitting = self.rows();
            summing.groups[0].rows = self.rows();
        } else {
            self.scan(read, &mut summing)?;
        }
        Ok(summing)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Order {
    HighestFirst,
    LowestFirst,
    /// That of the values which make the groups.
    Own,
}

struct Grouped {
    place: usize,
    /// Of the values in the answer, which can differ from that of the column.
    kind: Kind,
    steps: Option<Steps>,
}

impl Grouped {
    fn key<'a>(&self, cells: &[Cell<'a>]) -> Cell<'a> {
        let cell = &cells[self.place];
        match &self.steps {
            Some(steps) => steps.start(cell),
            None => cell.clone().within_calendar(),
        }
    }
}

struct Summed {
    of: Calculation,
    place: usize,
    kind: Kind,
}

struct Summing {
    filters: Filters,
    grouped: Vec<Grouped>,
    summed: Vec<Summed>,
    fitting: u64,
    places: HashMap<Vec<Cell<'static>>, usize>,
    groups: Vec<Counted>,
}

struct Counted {
    key: Vec<Cell<'static>>,
    rows: u64,
    sums: Vec<Sum>,
}

impl Summing {
    /// A new group, and its place.
    fn group(&mut self, key: Vec<Cell<'static>>) -> usize {
        self.places.insert(key.clone(), self.groups.len());
        self.groups.push(Counted {
            key,
            rows: 0,
            sums: self.summed.iter().map(|_| Sum::default()).collect(),
        });
        self.groups.len() - 1
    }

    fn place_of(&mut self, key: &[Cell]) -> Result<usize, TableError> {
        if self.grouped.is_empty() {
            return Ok(0);
        }
        if let Some(&place) = find(&self.places, key) {
            return Ok(place);
        }
        for (number, cell) in key.iter().enumerate() {
            check_key(&format!("group_by.{number}"), cell)?;
        }
        if self.groups.len() == MOST_GROUPS {
            return Err(refused(
                "group_by",
                format!("There are more than {MOST_GROUPS} groups. Use filters, larger steps or another column."),
            ));
        }
        Ok(self.group(key.iter().map(Cell::keep).collect()))
    }

    fn answer(self, order: Order, limit: usize) -> Result<Summaries, TableError> {
        let mut groups = Vec::with_capacity(self.groups.len());
        for group in self.groups {
            let results = group.sums.into_iter().zip(&self.summed);
            let results = results
                .map(|(sum, summed)| sum.result(summed))
                .collect::<Result<Vec<_>, _>>()?;
            groups.push((group.key, group.rows, results));
        }
        groups.sort_by(|(key, rows, results), (other_key, other_rows, other_results)| {
            if order == Order::Own {
                return in_order(key, other_key);
            }
            let lowest_first = order == Order::LowestFirst;
            let order = match (results.first(), other_results.first()) {
                (Some(a), Some(b)) => match (a.is_empty(), b.is_empty()) {
                    (false, false) if lowest_first => a.cmp(b),
                    (false, false) => b.cmp(a),
                    // Groups without a result come last either way.
                    (a, b) => a.cmp(&b),
                },
                _ if lowest_first => rows.cmp(other_rows),
                _ => other_rows.cmp(rows),
            };
            order.then_with(|| key.cmp(other_key))
        });
        Ok(Summaries {
            fitting: self.fitting,
            group_count: groups.len(),
            groups: groups
                .into_iter()
                .take(limit)
                .map(|(key, rows, results)| Group {
                    values: key
                        .iter()
                        .zip(&self.grouped)
                        .map(|(cell, grouped)| cell.shown(grouped.kind))
                        .collect(),
                    rows,
                    summaries: results
                        .iter()
                        .zip(&self.summed)
                        .map(|(result, summed)| match (summed.of, result) {
                            // These have more digits than the column.
                            (Calculation::Sum | Calculation::Mean, Cell::Real(value)) => shown_real(*value),
                            _ => result.shown(summed.kind),
                        })
                        .collect(),
                })
                .collect(),
        })
    }
}

/// The lowest first, and empty values last.
fn in_order(key: &[Cell], other: &[Cell]) -> Ordering {
    let pairs = key.iter().zip(other);
    let mut orders = pairs.map(|(a, b)| a.is_empty().cmp(&b.is_empty()).then_with(|| a.cmp(b)));
    orders.find(|order| order.is_ne()).unwrap_or(Ordering::Equal)
}

/// Looks a borrowed key up without copying its texts.
fn find<'a, 'b>(places: &'a HashMap<Vec<Cell<'b>>, usize>, key: &[Cell<'b>]) -> Option<&'a usize> {
    places.get(key)
}

impl Fold for Summing {
    fn batch(&mut self, _: u64, rows: usize, columns: &[Values]) -> Result<(), TableError> {
        let mut cells = Vec::with_capacity(columns.len());
        for row in 0..rows {
            cells.clear();
            cells.extend(columns.iter().map(|column| column.cell(row)));
            if !self.filters.fit(&cells) {
                continue;
            }
            self.fitting += 1;
            let key: Vec<Cell> = self.grouped.iter().map(|grouped| grouped.key(&cells)).collect();
            let place = self.place_of(&key)?;
            let group = &mut self.groups[place];
            group.rows += 1;
            for (number, (sum, summed)) in group.sums.iter_mut().zip(&self.summed).enumerate() {
                sum.add(summed.of, &cells[summed.place], number)?;
            }
        }
        Ok(())
    }
}

/// What is known so far for one summary of one group.
#[derive(Default)]
struct Sum {
    /// Values that are not empty.
    count: u64,
    whole: i128,
    real: f64,
    /// What rounding took from `real`.
    lost: f64,
    /// The lowest or highest value.
    extreme: Option<Cell<'static>>,
}

impl Sum {
    fn add(&mut self, of: Calculation, cell: &Cell, number: usize) -> Result<(), TableError> {
        if cell.is_empty() {
            return Ok(());
        }
        self.count += 1;
        let better = match of {
            Calculation::Min => Ordering::Less,
            Calculation::Max => Ordering::Greater,
            Calculation::Count => return Ok(()),
            Calculation::Sum | Calculation::Mean => {
                match cell {
                    Cell::Integer(value) => {
                        let sum = self.whole.checked_add(*value);
                        self.whole = sum.ok_or_else(|| {
                            refused(format!("summaries.{number}"), "The numbers are too large to add up.")
                        })?;
                    }
                    Cell::Real(value) => self.add_real(*value),
                    _ => {}
                }
                return Ok(());
            }
        };
        if self.extreme.as_ref().is_none_or(|extreme| cell.cmp(extreme) == better) {
            check_key(&format!("summaries.{number}.column"), cell)?;
            self.extreme = Some(cell.keep());
        }
        Ok(())
    }

    /// Neumaier's sum, which does not lose small numbers beside large ones.
    fn add_real(&mut self, value: f64) {
        let sum = self.real + value;
        self.lost += if self.real.abs() >= value.abs() {
            (self.real - sum) + value
        } else {
            (value - sum) + self.real
        };
        self.real = sum;
    }

    fn result(self, summed: &Summed) -> Result<Cell<'static>, TableError> {
        let whole = summed.kind == Kind::Integer;
        // Beside infinity, what was lost is not a number.
        let real = if self.real.is_finite() {
            self.real + self.lost
        } else {
            self.real
        };
        Ok(match summed.of {
            Calculation::Count => Cell::Integer(self.count.into()),
            _ if self.count == 0 => Cell::Empty,
            Calculation::Sum if whole => Cell::Integer(self.whole),
            Calculation::Sum => Cell::Real(real),
            Calculation::Mean if whole => Cell::Real(self.whole as f64 / self.count as f64),
            Calculation::Mean => Cell::Real(real / self.count as f64),
            Calculation::Min | Calculation::Max => self.extreme.unwrap_or(Cell::Empty),
        })
    }
}
