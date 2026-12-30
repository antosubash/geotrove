//! What can be asked. The comments of the fields also tell AI assistants how to ask.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The most rows or groups in one answer, and how many there are if the question does not say.
pub const MOST_ROWS: usize = 100;
/// The most groups in one answer if they come in their own order, so that the days of a year fit.
pub const MOST_IN_ORDER: usize = 500;
const USUAL_ROWS: usize = 20;
/// The most filters in one question, and the most values in one of them.
pub const MOST_FILTERS: usize = 20;
pub const MOST_VALUES: usize = 100;
/// The most columns of the rows in one answer.
pub const MOST_COLUMNS: usize = 20;
/// The most rows to pass over in an order other than that of the file, because all of them are kept meanwhile.
pub const MOST_SKIPPED: u64 = 1000;
pub const MOST_GROUPED: usize = 3;
pub const MOST_SUMMARIES: usize = 10;
/// The most columns of a question across them, so that the years of two centuries fit.
pub const MOST_ACROSS: usize = 200;

// An unknown name is an error everywhere here, or a misspelled filter would count every row.
#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RowsAsked {
    /// Which layer of the file, counted from 1 in the order of its `layers`. Needed if there is more than one.
    pub layer: Option<usize>,
    /// Only rows that fit all of these, at most 20 filters. Without any, every row fits.
    #[serde(default)]
    pub filters: Vec<Filter>,
    /// The columns to give, at most 20. Without this, the first 20.
    pub columns: Option<Vec<String>>,
    /// Without `columns`, how many columns to pass over, to see the ones after the first 20.
    pub skip_columns: Option<usize>,
    /// Without this, the rows come in the order of the file.
    pub sort: Option<Sort>,
    /// How many rows to pass over, to read on after an earlier answer. With `sort`, at most 1,000.
    pub skip: Option<u64>,
    /// How many rows to give, from 1 to 100. 20 if you leave it out.
    pub limit: Option<usize>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SummaryAsked {
    /// Which layer of the file, counted from 1 in the order of its `layers`. Needed if there is more than one.
    pub layer: Option<usize>,
    /// Only rows that fit all of these, at most 20 filters. Without any, every row fits.
    #[serde(default)]
    pub filters: Vec<Filter>,
    /// Rows with the same values in these columns, at most 3, are summed up together. Without this, all rows are.
    #[serde(default)]
    pub group_by: Vec<GroupBy>,
    /// What to calculate, at most 10. The number of rows is always given.
    #[serde(default)]
    pub summaries: Vec<Summary>,
    /// The groups come in the order of the first summary, or of the number of rows if there is no summary: the highest
    /// first, or with `true` the lowest. Not together with `in_order`.
    #[serde(default)]
    pub lowest_first: bool,
    /// With `true`, the groups come in the order of their own values instead, such as one day after the other, and
    /// those without a value last. `limit` then can be up to 500 and gives the first ones. Without it all come,
    /// and more than 500 are refused.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub in_order: bool,
    /// How many groups to give, from 1 to 100, or to 500 with `in_order`. Without that, 20 if you leave it out.
    pub limit: Option<usize>,
    /// For a table with a column for each year or the like: one group for each of these columns, in their order here.
    /// Not together with `group_by`, `summaries`, `lowest_first`, `in_order` or `limit`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub across: Option<Across>,
}

/// One calculation on each of several columns. The value of a group is the name of its column. If all these names are
/// whole numbers, they are numbers instead, and the lowest comes first.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Across {
    pub of: Calculation,
    /// From 1 to 200 columns.
    pub columns: Vec<String>,
}

/// The exact name of a column, or with a step.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(
    untagged,
    expecting = "Give the name of a column, or its `column` and a `step`: `day`, `month`, `year` or a number."
)]
pub enum GroupBy {
    Column(String),
    Stepped(Stepped),
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Stepped {
    pub column: String,
    pub step: Step,
}

/// Puts values together that lie close to each other. The group has the first day of its span, or the number at which
/// it starts.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Step {
    /// For dates and times.
    Of(Span),
    /// For numbers: with 10, the groups are 0 to under 10, 10 to under 20 and so on.
    Number(f64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Span {
    Day,
    Month,
    Year,
}

impl GroupBy {
    pub fn column(&self) -> &str {
        match self {
            Self::Column(column) => column,
            Self::Stepped(stepped) => &stepped.column,
        }
    }

    pub(crate) fn step(&self) -> Option<Step> {
        match self {
            Self::Column(_) => None,
            Self::Stepped(stepped) => Some(stepped.step),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Filter {
    /// The exact name of a column.
    pub column: String,
    pub is: Test,
    /// What to compare with: a number, `true` or `false`, a text, a date such as 2024-05-31, or a time such as
    /// 2024-05-31T12:00:00Z, as fits the column. A list for `one_of`. Left out for `empty` and `not_empty`.
    #[serde(default)]
    pub value: Value,
}

/// An empty value fits only `empty`. A missing value, a text without characters and "not a number" are all empty.
/// `contains` is only for texts and ignores upper and lower case. All other tests of texts are exact.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Test {
    Equal,
    NotEqual,
    LessThan,
    AtMost,
    MoreThan,
    AtLeast,
    OneOf,
    Contains,
    Empty,
    NotEmpty,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Sort {
    pub column: String,
    /// The highest first. Empty values always come last.
    #[serde(default)]
    pub descending: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Summary {
    pub of: Calculation,
    pub column: String,
}

/// Empty values are left out. `count` is how many values are not empty. `sum` and `mean` are only for numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Calculation {
    Count,
    Sum,
    Mean,
    Min,
    Max,
}

/// How many rows or groups to give.
pub(crate) fn limit(asked: Option<usize>, most: usize) -> Result<usize, crate::TableError> {
    let limit = asked.unwrap_or(USUAL_ROWS);
    if !(1..=most).contains(&limit) {
        return Err(crate::refused("limit", format!("Ask for 1 to {most}.")));
    }
    Ok(limit)
}

pub(crate) fn at_most<T>(field: &str, asked: &[T], most: usize) -> Result<(), crate::TableError> {
    if asked.len() > most {
        return Err(crate::refused(field, format!("Give at most {most}.")));
    }
    Ok(())
}
