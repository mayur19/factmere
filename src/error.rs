//! Error type shared by every module.

use std::fmt;

/// Result alias used across the crate.
pub type Result<T> = std::result::Result<T, Error>;

/// Every failure the engine, the reference and the tools can report.
#[derive(Debug, Clone, PartialEq)]
pub enum Error {
    /// The rule source could not be tokenised or parsed.
    Syntax { line: usize, col: usize, msg: String },
    /// The program parsed but is not valid (arity, safety, stratification).
    Check { line: usize, msg: String },
    /// A planned feature that has not been written yet. `task` is an ID
    /// from docs/TASKS.md.
    NotImplemented { task: &'static str, what: &'static str },
    /// Reading or writing a file failed.
    Io(String),
    /// Bad command line or bad input data.
    Usage(String),
}

impl Error {
    pub fn is_not_implemented(&self) -> bool {
        matches!(self, Error::NotImplemented { .. })
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Syntax { line, col, msg } => write!(f, "syntax error at {line}:{col}: {msg}"),
            Error::Check { line, msg } => write!(f, "invalid program (line {line}): {msg}"),
            Error::NotImplemented { task, what } => write!(f, "not implemented: {what} ({task})"),
            Error::Io(m) => write!(f, "io error: {m}"),
            Error::Usage(m) => write!(f, "{m}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e.to_string())
    }
}

/// Shorthand for returning a pending-feature error.
pub fn not_implemented<T>(task: &'static str, what: &'static str) -> Result<T> {
    Err(Error::NotImplemented { task, what })
}
