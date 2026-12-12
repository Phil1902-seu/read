use std::io::Cursor;
use std::path::PathBuf;
use std::sync::Arc;

use crate::fingerprint::compute_rf1_from_reader;
use crate::model::{BookMetadata, ChapterInfo};
use crate::parser;

/// Error surfaced to mobile callers through UniFFI.
#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum MobileError {
    #[error("{reason}")]
    Book { reason: String },
}

impl From<crate::CoreError> for MobileError {
    fn from(error: crate::CoreError) -> Self {
        Self::Book {
            reason: error.to_string(),
        }
    }
}

/// A parsed book opened from a local file, shared with mobile clients.
///
/// The chapter list is parsed once at construction; chapter contents are read
/// on demand and returned as JSON so Kotlin/ArkTS can map them with their own
/// serialization stack without re-declaring UniFFI enums.
#[derive(uniffi::Object)]
pub struct MobileBook {
    path: PathBuf,
    metadata: BookMetadata,
}

#[uniffi::export]
impl MobileBook {
    /// Parses an EPUB/TXT/CBZ file from disk, caching metadata and chapter list.
    #[uniffi::constructor]
    pub fn open_file(path: String) -> Result<Arc<Self>, MobileError> {
        let path = PathBuf::from(path);
        let parsed = parser::parse_book_file(&path)?;
        Ok(Arc::new(Self {
            path,
            metadata: parsed.metadata,
        }))
    }

    pub fn title(&self) -> String {
        self.metadata.title.clone()
    }

    pub fn author(&self) -> Option<String> {
        self.metadata.author.clone()
    }

    pub fn chapter_count(&self) -> u32 {
        self.metadata.chapters.len() as u32
    }

    /// Chapter list as JSON (`[{index,title,locator,byte_offset}]`).
    pub fn chapters_json(&self) -> Result<String, MobileError> {
        let chapters: Vec<&ChapterInfo> = self.metadata.chapters.iter().collect();
        serde_json::to_string(&chapters).map_err(|error| MobileError::Book {
            reason: error.to_string(),
        })
    }

    /// One structured chapter as JSON (`{chapter_index,title,blocks:[...]}`).
    pub fn chapter_json(&self, index: u32) -> Result<String, MobileError> {
        let document = parser::read_book_chapter(&self.path, index as usize)?;
        serde_json::to_string(&document).map_err(|error| MobileError::Book {
            reason: error.to_string(),
        })
    }
}

#[uniffi::export]
pub fn fingerprint_bytes(bytes: Vec<u8>) -> String {
    let size = bytes.len() as u64;
    compute_rf1_from_reader(&mut Cursor::new(bytes), size)
        .expect("reading an in-memory cursor cannot fail")
}
