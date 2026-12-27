//! Checks the filters of a question against the columns, and then the rows against the filters.

use std::cmp::Ordering;

use arrow_array::types::Date32Type;
use arrow_cast::parse::{Parser, string_to_datetime};
use serde_json::Value;

use crate::ask::{self, Filter, MOST_FILTERS, MOST_VALUES, Test};
use crate::cell::{Cell, Kind};
use crate::table::{Source, Table};
use crate::{TableError, refused};

/// Filters whose values have the type of their column.
pub struct Filters(Vec<Checked>);

struct Checked {
    /// The place of the column among those that are read.
    place: usize,
    test: Test,
    /// What to compare with. For `contains`, one text in lower case.
    values: Vec<Cell<'static>>,
}

impl Filters {
    /// Adds the columns that the filters need to `read`.
    pub fn check(table: &Table<impl Source>, filters: &[Filter], read: &mut Vec<usize>) -> Result<Self, TableError> {
        ask::at_most("filters", filters, MOST_FILTERS)?;
        filters
            .iter()
            .enumerate()
            .map(|(number, filter)| {
                let column = table.find(&format!("filters.{number}.column"), &filter.column)?;
                Ok(Checked {
                    place: place(read, column),
                    test: filter.is,
                    values: values(&format!("filters.{number}"), filter, table.columns()[column].kind)?,
                })
            })
            .collect::<Result<_, _>>()
            .map(Self)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn fit(&self, row: &[Cell]) -> bool {
        self.0.iter().all(|filter| filter.fits(&row[filter.place]))
    }
}

/// Where a column stands in `read`, which it is added to if it is not there yet.
pub fn place(read: &mut Vec<usize>, column: usize) -> usize {
    read.iter().position(|&other| other == column).unwrap_or_else(|| {
        read.push(column);
        read.len() - 1
    })
}

impl Checked {
    fn fits(&self, cell: &Cell) -> bool {
        match self.test {
            Test::Empty => return cell.is_empty(),
            _ if cell.is_empty() => return false,
            Test::NotEmpty => return true,
            _ => {}
        }
        let first = || self.values.first().map(|value| compare(cell, value));
        match self.test {
            Test::Equal | Test::OneOf => self.values.iter().any(|value| compare(cell, value).is_eq()),
            Test::NotEqual => first().is_some_and(Ordering::is_ne),
            Test::LessThan => first().is_some_and(Ordering::is_lt),
            Test::AtMost => first().is_some_and(Ordering::is_le),
            Test::MoreThan => first().is_some_and(Ordering::is_gt),
            Test::AtLeast => first().is_some_and(Ordering::is_ge),
            Test::Contains => match (cell, self.values.first()) {
                (Cell::Text(text), Some(Cell::Text(part))) => text.to_lowercase().contains(part.as_ref()),
                _ => false,
            },
            Test::Empty | Test::NotEmpty => false,
        }
    }
}

/// A column of integers may be compared with a number such as 1.5, which `number` keeps as it is.
fn compare(cell: &Cell, value: &Cell) -> Ordering {
    match (cell, value) {
        (Cell::Integer(cell), Cell::Real(value)) => (*cell as f64).total_cmp(value),
        _ => cell.cmp(value),
    }
}

fn values(field: &str, filter: &Filter, kind: Kind) -> Result<Vec<Cell<'static>>, TableError> {
    let field = format!("{field}.value");
    match filter.is {
        Test::Empty | Test::NotEmpty => match filter.value {
            Value::Null => Ok(Vec::new()),
            _ => Err(refused(field, "Leave this out for `empty` and `not_empty`.")),
        },
        Test::OneOf => {
            let list = filter.value.as_array().filter(|list| !list.is_empty());
            let list = list.ok_or_else(|| refused(&field, "Give a list with at least one value."))?;
            ask::at_most(&field, list, MOST_VALUES)?;
            list.iter().map(|value| typed(&field, value, kind)).collect()
        }
        Test::Contains => match (&filter.value, kind) {
            (Value::String(text), Kind::Text) if !text.is_empty() => Ok(vec![Cell::Text(text.to_lowercase().into())]),
            (_, Kind::Text) => Err(refused(field, "Give a text.")),
            _ => Err(refused(field, "`contains` is only for a column of texts.")),
        },
        _ => Ok(vec![typed(&field, &filter.value, kind)?]),
    }
}

/// A value of a question as the type of a column.
fn typed(field: &str, value: &Value, kind: Kind) -> Result<Cell<'static>, TableError> {
    let (cell, wanted) = match kind {
        Kind::Boolean => (value.as_bool().map(Cell::Boolean), "`true` or `false`"),
        Kind::Integer => (integer(value), "a number"),
        Kind::Real { single } => {
            // A 32-bit column holds a number such as 0.1 rounded.
            let held = |value: f64| if single { f64::from(value as f32) } else { value };
            (value.as_f64().map(|value| Cell::Real(held(value) + 0.0)), "a number")
        }
        Kind::Date => (
            value.as_str().and_then(date).map(Cell::Date),
            "a date such as 2024-05-31",
        ),
        Kind::Time { .. } => (
            value.as_str().and_then(time).map(Cell::Time),
            "a time such as 2024-05-31T12:00:00Z",
        ),
        Kind::Text => (
            value
                .as_str()
                .filter(|text| !text.is_empty())
                .map(|text| Cell::Text(text.to_owned().into())),
            "a text",
        ),
    };
    cell.ok_or_else(|| {
        refused(
            field,
            format!("This column needs {wanted}. To find empty values, use `empty`."),
        )
    })
}

fn integer(value: &Value) -> Option<Cell<'static>> {
    if let Some(whole) = value.as_i64() {
        return Some(Cell::Integer(whole.into()));
    }
    if let Some(whole) = value.as_u64() {
        return Some(Cell::Integer(whole.into()));
    }
    let number = value.as_f64()?;
    // Beyond this, it is larger or smaller than any integer of a table.
    let is_whole = number.fract() == 0.0 && number.abs() < 1e38;
    Some(if is_whole {
        Cell::Integer(number as i128)
    } else {
        Cell::Real(number)
    })
}

/// Days since 1970. Without this check, a time would count as its day.
fn date(text: &str) -> Option<i32> {
    let is_date = text.len() == 10 && text.bytes().all(|byte| byte.is_ascii_digit() || byte == b'-');
    is_date.then(|| Date32Type::parse(text))?
}

/// Microseconds since 1970. A time without a zone counts as UTC, as in the converter.
fn time(text: &str) -> Option<i64> {
    let utc: arrow_array::timezone::Tz = "+00:00".parse().ok()?;
    string_to_datetime(&utc, text).ok().map(|time| time.timestamp_micros())
}
