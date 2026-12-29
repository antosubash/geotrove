//! Puts dates into days, months or years, and numbers into steps of the same size.

use arrow_array::temporal_conversions::{date32_to_datetime, timestamp_us_to_datetime};
use arrow_array::types::Date32Type;
use chrono::{Datelike, NaiveDate};

use crate::ask::{Span, Step};
use crate::cell::{Cell, Kind, short};
use crate::{TableError, refused};

/// A step that fits its column.
pub enum Steps {
    Dates(Span),
    /// Whole numbers in whole steps, so that none is rounded.
    Whole(i128),
    Real {
        step: f64,
        /// Whether the file holds the numbers in 32 bits.
        single: bool,
    },
}

impl Steps {
    pub fn check(field: &str, step: Step, kind: Kind) -> Result<Self, TableError> {
        match (step, kind) {
            (Step::Of(span), Kind::Date | Kind::Time { .. }) => Ok(Self::Dates(span)),
            (Step::Number(step), Kind::Integer | Kind::Real { .. }) => {
                if !(step.is_finite() && step > 0.0) {
                    return Err(refused(field, "Give a number above 0."));
                }
                Ok(match kind {
                    // Beyond this, not every whole number has a value of its own.
                    Kind::Integer if step.fract() == 0.0 && step < 1e15 => Self::Whole(step as i128),
                    _ => Self::Real {
                        step,
                        single: kind == Kind::Real { single: true },
                    },
                })
            }
            (_, Kind::Date | Kind::Time { .. }) => Err(refused(field, "This column needs `day`, `month` or `year`.")),
            (_, Kind::Integer | Kind::Real { .. }) => Err(refused(field, "This column needs a number.")),
            _ => Err(refused(field, "Steps are only for dates, times and numbers.")),
        }
    }

    /// The type of the values that `start` gives.
    pub fn kind(&self) -> Kind {
        match self {
            Self::Dates(_) => Kind::Date,
            Self::Whole(_) => Kind::Integer,
            Self::Real { .. } => Kind::Real { single: false },
        }
    }

    /// Where the step of a value starts.
    pub fn start(&self, cell: &Cell) -> Cell<'static> {
        match (self, cell) {
            (Self::Dates(span), Cell::Date(days)) => day(*span, date32_to_datetime(*days).map(|time| time.date())),
            (Self::Dates(span), Cell::Time(time)) => {
                day(*span, timestamp_us_to_datetime(*time).map(|time| time.date()))
            }
            (Self::Whole(step), Cell::Integer(value)) => {
                let start = value.div_euclid(*step).checked_mul(*step);
                Cell::Integer(start.unwrap_or(*value))
            }
            (Self::Real { step, .. }, Cell::Integer(value)) => real(*value as f64, *step),
            // As people write it, or 0.7 would fall below 0.7.
            (Self::Real { step, single: true }, Cell::Real(value)) => real(short(*value), *step),
            (Self::Real { step, .. }, Cell::Real(value)) => real(*value, *step),
            _ => Cell::Empty,
        }
    }
}

/// A date beyond what the calendar can show is empty in every answer, and so it is here.
fn day(span: Span, date: Option<NaiveDate>) -> Cell<'static> {
    let first = date.and_then(|date| match span {
        Span::Day => Some(date),
        Span::Month => date.with_day(1),
        Span::Year => NaiveDate::from_ymd_opt(date.year(), 1, 1),
    });
    first.map_or(Cell::Empty, |date| Cell::Date(Date32Type::from_naive_date(date)))
}

/// How far a result may be from the exact one because of rounding, as a part of itself.
const ROUNDING: f64 = 2.0 * f64::EPSILON;

fn real(value: f64, step: f64) -> Cell<'static> {
    let is_same = |a: f64, b: f64| (a - b).abs() <= ROUNDING * a.abs();
    let quotient = value / step;
    // 0.3 / 0.1 is a little less than 3.
    let whole = if is_same(quotient, quotient.round()) {
        quotient.round()
    } else {
        quotient.floor()
    };
    let start = whole * step;
    if !start.is_finite() {
        return Cell::Real(value);
    }
    // 3 * 0.1 is a little more than 0.3. Fifteen digits hold no larger number exactly.
    let clean = format!("{start:.14e}").parse().unwrap_or(start);
    Cell::Real(
        if start.abs() < 1e15 && is_same(start, clean) {
            clean
        } else {
            start
        } + 0.0,
    )
}
