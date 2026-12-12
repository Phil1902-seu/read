use std::io::Cursor;
use std::path::PathBuf;
use std::sync::Arc;

use crate::cleaning::{apply_replace_rules, ReplaceRule};
use crate::fingerprint::compute_rf1_from_reader;
use crate::model::{BookMetadata, ChapterInfo};
use crate::search::search_book_chapters;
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

    /// Content fingerprint of the parsed book, used to scope cleaning rules.
    pub fn fingerprint(&self) -> String {
        self.metadata.fingerprint.clone()
    }

    /// One chapter with user replacement rules applied, keeping source anchors.
    pub fn chapter_json_with_rules(
        &self,
        index: u32,
        rules_json: String,
        book_fingerprint: String,
    ) -> Result<String, MobileError> {
        let rules = parse_rules(Some(rules_json))?;
        let document = parser::read_book_chapter(&self.path, index as usize)?;
        let cleaned = apply_replace_rules(&document, &rules, &book_fingerprint)?;
        serde_json::to_string(&cleaned).map_err(|error| MobileError::Book {
            reason: error.to_string(),
        })
    }

    /// Case-insensitive full-text search over every chapter as JSON hits.
    ///
    /// When `rules_json` is provided the chapters are cleaned first, so hits
    /// match the text the reader actually sees.
    pub fn search_json(
        &self,
        query: String,
        rules_json: Option<String>,
        book_fingerprint: Option<String>,
    ) -> Result<String, MobileError> {
        let rules = parse_rules(rules_json)?;
        let fingerprint = book_fingerprint.unwrap_or_else(|| self.metadata.fingerprint.clone());
        let mut chapters = Vec::with_capacity(self.metadata.chapters.len());
        for index in 0..self.metadata.chapters.len() {
            let document = parser::read_book_chapter(&self.path, index)?;
            chapters.push(apply_replace_rules(&document, &rules, &fingerprint)?);
        }
        let hits = search_book_chapters(&chapters, &query);
        serde_json::to_string(&hits).map_err(|error| MobileError::Book {
            reason: error.to_string(),
        })
    }
}

fn parse_rules(rules_json: Option<String>) -> Result<Vec<ReplaceRule>, MobileError> {
    match rules_json {
        Some(raw) if !raw.trim().is_empty() => serde_json::from_str(&raw).map_err(|error| {
            MobileError::Book {
                reason: format!("invalid replace rules: {error}"),
            }
        }),
        _ => Ok(Vec::new()),
    }
}

#[uniffi::export]
pub fn fingerprint_bytes(bytes: Vec<u8>) -> String {
    let size = bytes.len() as u64;
    compute_rf1_from_reader(&mut Cursor::new(bytes), size)
        .expect("reading an in-memory cursor cannot fail")
}
