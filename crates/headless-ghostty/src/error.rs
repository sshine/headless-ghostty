//! Error types for headless-ghostty.

use thiserror::Error;

/// A convenient result alias.
pub type Result<T> = std::result::Result<T, Error>;

/// Top-level error type.
#[derive(Debug, Error)]
pub enum Error {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("PTY error: {0}")]
    Pty(String),

    #[error("parse error: {0}")]
    Parse(String),

    #[error("PNG error: {0}")]
    Png(String),

    #[error("regex error: {0}")]
    Regex(#[from] regex::Error),

    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("timeout after {seconds:.1}s waiting for {what}")]
    Timeout { seconds: f64, what: String },

    #[error("assertion failed: {0}")]
    Assertion(String),

    #[error("{0}")]
    Other(String),
}
