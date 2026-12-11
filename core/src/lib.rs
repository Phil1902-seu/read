pub mod cleaning;
pub mod fingerprint;
pub mod mobile;
pub mod model;
pub mod parser;
pub mod search;
pub mod sync;

use thiserror::Error;

uniffi::setup_scaffolding!();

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

#[cfg(test)]
mod mobile_tests {
    #[test]
    fn exports_rf1_fingerprint_for_android() {
        assert_eq!(
            crate::mobile::fingerprint_bytes(b"Read M0".to_vec()),
            "rf1:7:e05a9be7d221df7dfb08b274acc7cbc63d96c15b7b0674df55b8e4bb86433a50"
        );
    }
}
