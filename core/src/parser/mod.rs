pub mod comic;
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

/// Parses an EPUB, TXT, or CBZ comic file from disk, returning its metadata,
/// chapters/pages, and optional cover image.
pub fn parse_book_file(path: &Path) -> Result<ParsedBook> {
    parse_book_file_with_rule(path, None)
}

/// Same as [`parse_book_file`], applying an optional custom TXT chapter rule.
pub fn parse_book_file_with_rule(path: &Path, txt_rule: Option<&str>) -> Result<ParsedBook> {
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
        BookFormat::Txt => txt::parse_txt_with_rule(path, fingerprint, file_size, fallback_title, txt_rule),
        BookFormat::Comic => comic::parse_comic(path, fingerprint, file_size, fallback_title),
    }
}

/// Reads and structures a single chapter from an EPUB/TXT file, or one page
/// from a CBZ comic, on disk.
///
/// Tracks are addressed by their spine index (EPUB), detected chapter index
/// (TXT), or natural page order (CBZ) as listed by [`parse_book_file`].
pub fn read_book_chapter(path: &Path, chapter_index: usize) -> Result<ChapterDocument> {
    read_book_chapter_with_rule(path, chapter_index, None)
}

/// Same as [`read_book_chapter`], applying an optional custom TXT chapter rule so
/// chapter content stays consistent with the rule used at scan time.
pub fn read_book_chapter_with_rule(
    path: &Path,
    chapter_index: usize,
    txt_rule: Option<&str>,
) -> Result<ChapterDocument> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .ok_or_else(|| CoreError::InvalidFormat("missing file extension".into()))?;

    match BookFormat::from_extension(ext) {
        Some(BookFormat::Epub) => epub::read_chapter(path, chapter_index),
        Some(BookFormat::Txt) => {
            let raw = std::fs::read(path)?;
            let text = txt::decode_txt_bytes(&raw);
            let chapters = txt::detect_txt_chapters_with_rule(&text, txt_rule)?;
            content::parse_txt_chapter(&text, &chapters, chapter_index)
        }
        Some(BookFormat::Comic) => comic::read_comic_page_doc(path, chapter_index),
        None => Err(CoreError::InvalidFormat(format!(
            "unsupported extension: {ext}"
        ))),
    }
}
