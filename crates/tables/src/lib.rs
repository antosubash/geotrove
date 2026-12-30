//! Answers questions about attribute tables: rows that fit filters, and summaries of columns. Writes them as CSV or
//! GeoJSON. It knows nothing about users or access.
//!
//! A question names columns and picks from fixed lists of tests and calculations. There is no query language, so a
//! question cannot reach another file, the network or the disk. The table is hostile too, because the converter made
//! it from an upload. So a server reads it only in a process of its own, as `process.rs` says.

mod ask;
mod cell;
mod export;
mod filter;
mod process;
mod rows;
mod step;
mod summary;
mod table;

pub use ask::{
    Across, Calculation, Filter, GroupBy, MOST_ACROSS, MOST_FILTERS, MOST_ROWS, RowsAsked, Sort, Span, Step, Stepped,
    Summary, SummaryAsked, Test,
};
pub use export::{ExportAsked, Format};
pub use process::{Input, Line, MOST_MEMORY, Question, Task, answer_question, in_limited_process, limit_time, say};
pub use rows::Rows;
pub use summary::{SUMMARY_VERSION, Summaries};
pub use table::{Column, Source, Table};

#[derive(Debug, thiserror::Error)]
pub enum TableError {
    /// The question cannot be answered. The text is for whoever asked, and never repeats anything from the table.
    #[error("{field}: {message}")]
    Refused { field: String, message: String },
    #[error("cannot fetch the table: {0}")]
    Fetch(#[from] std::io::Error),
    #[error("cannot read the table: {0}")]
    Read(#[from] parquet::errors::ParquetError),
    #[error("cannot read the values of the table: {0}")]
    Values(#[from] arrow_schema::ArrowError),
    #[error("not a table of the converter: {0}")]
    Unsupported(&'static str),
}

fn refused(field: impl Into<String>, message: impl Into<String>) -> TableError {
    TableError::Refused {
        field: field.into(),
        message: message.into(),
    }
}
