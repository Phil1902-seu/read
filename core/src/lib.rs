pub mod cleaning;
pub mod fingerprint;
pub mod model;
pub mod parser;
pub mod search;
pub mod sync;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum CoreError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("invalid book format: {0}")]
    InvalidFormat(String),
    #[error("zip archive error: {0}")]
    Zip(#[from] zip::result::ZipError),
    #[error("invalid replacement rule regex: {0}")]
    Regex(String),
    #[error("xml parse error: {0}")]
    Xml(String),
}

pub type Result<T> = std::result::Result<T, CoreError>;
