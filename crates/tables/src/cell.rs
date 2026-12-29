//! The values of a table, whatever type they are stored in.

use std::borrow::Cow;
use std::cmp::Ordering;
use std::hash::{Hash, Hasher};

use arrow_array::cast::AsArray;
use arrow_array::temporal_conversions::{date32_to_datetime, timestamp_us_to_datetime};
use arrow_array::types::{Date32Type, Decimal128Type, Float32Type, Float64Type, Int64Type, TimestampMicrosecondType};
use arrow_array::{Array, ArrayRef};
use arrow_cast::cast;
use arrow_schema::{ArrowError, DataType, TimeUnit};
use serde_json::{Number, Value};

/// The most characters of a text in an answer.
const SHOWN: usize = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Boolean,
    Integer,
    /// Whether the file holds the numbers in 32 bits.
    Real {
        single: bool,
    },
    Date,
    /// Whether the file says that the times are in UTC.
    Time {
        zoned: bool,
    },
    Text,
}

impl Kind {
    /// Nothing for a type that cannot be asked about, such as a shape or a list.
    pub fn of(kind: &DataType) -> Option<Self> {
        Some(match kind {
            DataType::Boolean => Self::Boolean,
            kind if kind.is_integer() => Self::Integer,
            DataType::Decimal32(_, 0) | DataType::Decimal64(_, 0) | DataType::Decimal128(_, 0) => Self::Integer,
            DataType::Float16 | DataType::Float32 => Self::Real { single: true },
            kind if kind.is_decimal() || *kind == DataType::Float64 => Self::Real { single: false },
            DataType::Date32 | DataType::Date64 => Self::Date,
            DataType::Timestamp(_, zone) => Self::Time { zoned: zone.is_some() },
            DataType::Utf8 | DataType::LargeUtf8 | DataType::Utf8View => Self::Text,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Boolean => "boolean",
            Self::Integer => "integer",
            Self::Real { .. } => "number",
            Self::Date => "date",
            Self::Time { .. } => "time",
            Self::Text => "text",
        }
    }

    pub fn is_number(self) -> bool {
        matches!(self, Self::Integer | Self::Real { .. })
    }
}

/// The values of one column in a batch of rows.
pub struct Values {
    array: ArrayRef,
}

impl Values {
    pub fn new(array: &ArrayRef) -> Result<Self, ArrowError> {
        let to = match array.data_type() {
            DataType::UInt64 | DataType::Decimal32(_, 0) | DataType::Decimal64(_, 0) | DataType::Decimal128(_, 0) => {
                DataType::Decimal128(38, 0)
            }
            kind if kind.is_integer() => DataType::Int64,
            DataType::Float16 => DataType::Float32,
            kind if kind.is_decimal() => DataType::Float64,
            DataType::Date64 => DataType::Date32,
            DataType::Timestamp(_, zone) => DataType::Timestamp(TimeUnit::Microsecond, zone.clone()),
            kind => kind.clone(),
        };
        Ok(Self {
            array: cast(array, &to)?,
        })
    }

    /// Whether there is no value at all, which a text without characters is not.
    pub(crate) fn is_missing(&self, row: usize) -> bool {
        self.array.is_null(row)
    }

    pub fn cell(&self, row: usize) -> Cell<'_> {
        if self.array.is_null(row) {
            return Cell::Empty;
        }
        match self.array.data_type() {
            DataType::Boolean => Cell::Boolean(self.array.as_boolean().value(row)),
            DataType::Int64 => Cell::Integer(self.array.as_primitive::<Int64Type>().value(row).into()),
            DataType::Decimal128(..) => Cell::Integer(self.array.as_primitive::<Decimal128Type>().value(row)),
            DataType::Float32 => Cell::real(self.array.as_primitive::<Float32Type>().value(row).into()),
            DataType::Float64 => Cell::real(self.array.as_primitive::<Float64Type>().value(row)),
            DataType::Date32 => Cell::Date(self.array.as_primitive::<Date32Type>().value(row)),
            DataType::Timestamp(..) => Cell::Time(self.array.as_primitive::<TimestampMicrosecondType>().value(row)),
            DataType::Utf8 => Cell::text(self.array.as_string::<i32>().value(row)),
            DataType::LargeUtf8 => Cell::text(self.array.as_string::<i64>().value(row)),
            DataType::Utf8View => Cell::text(self.array.as_string_view().value(row)),
            // `Kind::of` lets no other type through.
            _ => Cell::Empty,
        }
    }
}

/// One value. Texts are borrowed from the batch until `keep`.
#[derive(Clone, Debug)]
pub enum Cell<'a> {
    /// A missing value, a text without characters, or "not a number".
    Empty,
    Boolean(bool),
    Integer(i128),
    Real(f64),
    /// Days since 1970.
    Date(i32),
    /// Microseconds since 1970.
    Time(i64),
    Text(Cow<'a, str>),
}

impl<'a> Cell<'a> {
    fn real(value: f64) -> Self {
        // One zero, so that -0 and 0 fall into the same group.
        if value.is_nan() {
            Self::Empty
        } else {
            Self::Real(value + 0.0)
        }
    }

    fn text(value: &'a str) -> Self {
        if value.is_empty() {
            Self::Empty
        } else {
            Self::Text(Cow::Borrowed(value))
        }
    }

    pub fn is_empty(&self) -> bool {
        matches!(self, Self::Empty)
    }

    /// The same, but for a day or time that the calendar cannot show. In an answer that is empty.
    pub fn within_calendar(self) -> Self {
        let is_outside = match &self {
            Self::Date(days) => date32_to_datetime(*days).is_none(),
            Self::Time(micros) => timestamp_us_to_datetime(*micros).is_none(),
            _ => false,
        };
        if is_outside { Self::Empty } else { self }
    }

    /// How many bytes keeping this value takes besides its fixed size.
    pub fn text_bytes(&self) -> usize {
        match self {
            Self::Text(text) => text.len(),
            _ => 0,
        }
    }

    pub fn keep(&self) -> Cell<'static> {
        match self {
            Self::Empty => Cell::Empty,
            Self::Boolean(value) => Cell::Boolean(*value),
            Self::Integer(value) => Cell::Integer(*value),
            Self::Real(value) => Cell::Real(*value),
            Self::Date(value) => Cell::Date(*value),
            Self::Time(value) => Cell::Time(*value),
            Self::Text(text) => Cell::Text(Cow::Owned(text.clone().into_owned())),
        }
    }

    /// As it stands in an answer. JSON has no number for infinity or for an integer beyond 64 bits, so those are texts.
    pub fn shown(&self, kind: Kind) -> Value {
        match self {
            Self::Empty => Value::Null,
            Self::Boolean(value) => (*value).into(),
            Self::Integer(value) => i64::try_from(*value)
                .map(Number::from)
                .or_else(|_| u64::try_from(*value).map(Number::from))
                .map_or_else(|_| value.to_string().into(), Value::Number),
            Self::Real(value) if kind == (Kind::Real { single: true }) => shown_real(short(*value)),
            Self::Real(value) => shown_real(*value),
            Self::Date(days) => date32_to_datetime(*days).map_or(Value::Null, |day| day.date().to_string().into()),
            Self::Time(micros) => timestamp_us_to_datetime(*micros).map_or(Value::Null, |time| {
                let zone = if kind == (Kind::Time { zoned: true }) { "Z" } else { "" };
                format!("{time:?}{zone}").into()
            }),
            Self::Text(text) => match text.char_indices().nth(SHOWN) {
                Some((end, _)) => format!("{}…", &text[..end]).into(),
                None => text.as_ref().into(),
            },
        }
    }
}

/// A number of 32 bits as people write it. 0.1 would otherwise read 0.10000000149011612.
pub fn short(value: f64) -> f64 {
    (value as f32).to_string().parse().unwrap_or(value)
}

pub fn shown_real(value: f64) -> Value {
    match Number::from_f64(value) {
        Some(number) => Value::Number(number),
        None if value.is_nan() => Value::Null,
        None if value > 0.0 => "Infinity".into(),
        None => "-Infinity".into(),
    }
}

/// Values of one column have the same type, except that an empty one comes before all others.
impl Ord for Cell<'_> {
    fn cmp(&self, other: &Self) -> Ordering {
        match (self, other) {
            (Self::Boolean(a), Self::Boolean(b)) => a.cmp(b),
            (Self::Integer(a), Self::Integer(b)) => a.cmp(b),
            (Self::Real(a), Self::Real(b)) => a.total_cmp(b),
            (Self::Date(a), Self::Date(b)) => a.cmp(b),
            (Self::Time(a), Self::Time(b)) => a.cmp(b),
            (Self::Text(a), Self::Text(b)) => a.cmp(b),
            _ => self.rank().cmp(&other.rank()),
        }
    }
}

impl Cell<'_> {
    fn rank(&self) -> u8 {
        match self {
            Self::Empty => 0,
            Self::Boolean(_) => 1,
            Self::Integer(_) => 2,
            Self::Real(_) => 3,
            Self::Date(_) => 4,
            Self::Time(_) => 5,
            Self::Text(_) => 6,
        }
    }
}

impl PartialOrd for Cell<'_> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl PartialEq for Cell<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other).is_eq()
    }
}

impl Eq for Cell<'_> {}

impl Hash for Cell<'_> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.rank().hash(state);
        match self {
            Self::Empty => {}
            Self::Boolean(value) => value.hash(state),
            Self::Integer(value) => value.hash(state),
            Self::Real(value) => value.to_bits().hash(state),
            Self::Date(value) => value.hash(state),
            Self::Time(value) => value.hash(state),
            Self::Text(text) => text.hash(state),
        }
    }
}
