//! Answers questions about attribute tables: rows that fit filters, and summaries of columns. It knows nothing about
//! users or access.
//!
//! A question names columns and picks from fixed lists of tests and calculations. There is no query language, so a
//! question cannot reach another file, the network or the disk. The table is hostile too, because the converter made
//! it from an upload: `table.rs` checks how much memory each part takes before it unpacks anything.

mod ask;
mod cell;
mod filter;
mod rows;
mod summary;
mod table;

pub use ask::{Calculation, Filter, MOST_FILTERS, MOST_ROWS, RowsAsked, Sort, Summary, SummaryAsked, Test};
pub use rows::Rows;
pub use summary::Summaries;
pub use table::{Column, Table};

#[derive(Debug, thiserror::Error)]
pub enum TableError {
    /// The question cannot be answered. The text is for whoever asked, and never repeats anything from the table.
    #[error("{field}: {message}")]
    Refused { field: String, message: String },
    #[error("the question took too long")]
    TooSlow,
    /// A row group of this table does not fit in the memory that a question may use.
    #[error("the values are too large to ask about")]
    TooLarge,
    #[error("cannot fetch the table: {0}")]
    Fetch(#[from] object_store::Error),
    #[error("cannot read the table: {0}")]
    Read(#[from] parquet::errors::ParquetError),
    #[error("cannot read the values of the table: {0}")]
    Values(#[from] arrow_schema::ArrowError),
    #[error("not a table of the converter: {0}")]
    Unsupported(&'static str),
    #[error("reading stopped: {0}")]
    Stopped(#[from] tokio::task::JoinError),
}

fn refused(field: impl Into<String>, message: impl Into<String>) -> TableError {
    TableError::Refused {
        field: field.into(),
        message: message.into(),
    }
}
