pub mod content;
pub mod epub;
pub mod txt;

use std::path::Path;

use crate::fingerprint::compute_rf1_file;
use crate::model::{BookFormat, BookMetadata, ChapterDocument};
use crate::{CoreError, Result};

pub struct ParsedBook {
    pub metadata: BookMetadata,
    pub cover_bytes: Option<(Vec<u8>, String)>,
}

/// Parses an EPUB or TXT book file from disk, returning its metadata, chapters, and optional cover image.
pub fn parse_book_file(path: &Path) -> Result<ParsedBook> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .ok_or_else(|| CoreError::InvalidFormat("missing file extension".into()))?;

    let format = BookFormat::from_extension(ext)
        .ok_or_else(|| CoreError::InvalidFormat(format!("unsupported extension: {ext}")))?;

    let fingerprint = compute_rf1_file(path)?;
    let file_size = std::fs::metadata(path)?.len();
    let fallback_title = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Untitled")
        .to_string();

    match format {
        BookFormat::Epub => epub::parse_epub(path, fingerprint, file_size, fallback_title),
        BookFormat::Txt => txt::parse_txt(path, fingerprint, file_size, fallback_title),
    }
}

/// Reads and structures a single chapter from an EPUB or TXT file on disk.
///
/// Tracks are addressed by their spine index (EPUB) or detected chapter index (TXT)
/// as listed by [`parse_book_file`].
pub fn read_book_chapter(path: &Path, chapter_index: usize) -> Result<ChapterDocument> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .ok_or_else(|| CoreError::InvalidFormat("missing file extension".into()))?;

    match BookFormat::from_extension(ext) {
        Some(BookFormat::Epub) => epub::read_chapter(path, chapter_index),
        Some(BookFormat::Txt) => {
            let raw = std::fs::read(path)?;
            let text = txt::decode_txt_bytes(&raw);
            let chapters = txt::detect_txt_chapters(&text);
            content::parse_txt_chapter(&text, &chapters, chapter_index)
        }
        None => Err(CoreError::InvalidFormat(format!(
            "unsupported extension: {ext}"
        ))),
    }
}
