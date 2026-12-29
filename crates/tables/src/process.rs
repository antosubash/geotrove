//! Answers one question in a process of its own.
//!
//! A program that broke out of its limits in the converter could have written the table. A file of a few hundred bytes
//! can make the reader ask for gigabytes, or go on for hours, in more ways than checks could cover. So the operating
//! system limits this process, and whoever started it ends it when the time is over. It gets the table and the question
//! through its input, and needs no file, address or secret.

use std::io::{self, BufRead, Read, Write};
use std::ops::Range;
use std::process::ExitCode;

use bytes::Bytes;
use rustix::process::{Resource, Rlimit, setrlimit};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{ExportAsked, RowsAsked, Source, SummaryAsked, Table, TableError};

/// The most memory that a question may use.
pub const MOST_MEMORY: u64 = 768 << 20;

/// The first line of the input.
#[derive(Debug, Serialize, Deserialize)]
pub struct Task {
    /// The size of the table's file.
    pub size: u64,
    /// The process ends itself after so much work, should nobody else do it.
    pub seconds: u64,
    pub question: Question,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Question {
    Rows(RowsAsked),
    Summary(SummaryAsked),
    Export(ExportAsked),
}

impl Question {
    pub fn layer(&self) -> Option<usize> {
        match self {
            Self::Rows(asked) => asked.layer,
            Self::Summary(asked) => asked.layer,
            Self::Export(asked) => asked.layer,
        }
    }
}

/// One line of the output.
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Line {
    /// The next bytes of the input have to be this part of the file.
    Read(Range<u64>),
    /// The next piece of an exported file.
    Piece(String),
    /// The last line is one of these. That of an export is `Answer(null)`.
    Answer(Value),
    Refused {
        field: String,
        message: String,
    },
    /// For the log.
    Failed(String),
}

/// What the process does.
pub fn answer_question() -> ExitCode {
    in_limited_process(|first| {
        let Ok(task) = serde_json::from_str::<Task>(first) else {
            // The server could read it, so only its depth can be wrong: here it stands inside of something else.
            return say(&Line::Refused {
                field: "filters".to_owned(),
                message: "A value is nested too deeply.".to_owned(),
            });
        };
        limit_time(task.seconds)?;

        say(&match answered(task) {
            Ok(answer) => Line::Answer(answer),
            Err(TableError::Refused { field, message }) => Line::Refused { field, message },
            Err(error) => Line::Failed(error.to_string()),
        })
    })
}

/// Limits the memory of this process, then lets `work` answer what the first line of the input asks. Such a process is
/// also how other files of the converter are read.
pub fn in_limited_process(work: impl FnOnce(&str) -> io::Result<()>) -> ExitCode {
    let run = || {
        limit(Resource::As, MOST_MEMORY)?;
        limit(Resource::Core, 0)?;
        let mut first = String::new();
        io::stdin().lock().read_line(&mut first)?;
        work(&first)
    };
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}

/// Ends the process after so much work, a little more than the server waits, so that the server is first and knows the
/// reason.
pub fn limit_time(seconds: u64) -> io::Result<()> {
    limit(Resource::Cpu, seconds.saturating_add(1))
}

fn limit(resource: Resource, most: u64) -> io::Result<()> {
    let most = Some(most);
    setrlimit(
        resource,
        Rlimit {
            current: most,
            maximum: most,
        },
    )?;
    Ok(())
}

fn answered(task: Task) -> Result<Value, TableError> {
    let table = Table::open(Input::whole(task.size))?;
    let answer = match task.question {
        Question::Rows(asked) => serde_json::to_value(table.answer_rows(&asked)?),
        Question::Summary(asked) => serde_json::to_value(table.answer_summary(&asked)?),
        Question::Export(asked) => {
            table.export(&asked, &mut |piece| say(&Line::Piece(piece.to_owned())))?;
            Ok(Value::Null)
        }
    };
    Ok(answer.map_err(io::Error::from)?)
}

/// Writes one line of the output.
pub fn say(line: &Line) -> io::Result<()> {
    let mut text = serde_json::to_vec(line)?;
    text.push(b'\n');
    let mut output = io::stdout().lock();
    output.write_all(&text)?;
    output.flush()
}

/// A file of which each part has to be asked for. Several files stand one after another in what the server can give.
#[derive(Clone)]
pub struct Input {
    start: u64,
    size: u64,
}

impl Input {
    fn whole(size: u64) -> Self {
        Self { start: 0, size }
    }

    /// The file that begins at `start` and is `size` long.
    pub fn part(start: u64, size: u64) -> Self {
        Self { start, size }
    }
}

impl Source for Input {
    fn size(&self) -> u64 {
        self.size
    }

    fn read(&self, range: Range<u64>) -> io::Result<Bytes> {
        if range.start >= range.end || range.end > self.size {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "a part is not in the file"));
        }
        let length = usize::try_from(range.end - range.start).map_err(io::Error::other)?;
        let mut bytes = vec![0; length];
        say(&Line::Read(self.start + range.start..self.start + range.end))?;
        io::stdin().lock().read_exact(&mut bytes)?;
        Ok(bytes.into())
    }
}
