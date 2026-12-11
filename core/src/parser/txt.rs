use std::path::Path;

use encoding_rs::{GB18030, UTF_16BE, UTF_16LE, UTF_8};

use crate::model::{BookFormat, BookMetadata, ChapterInfo};
use crate::parser::ParsedBook;
use crate::Result;

pub fn parse_txt(
    path: &Path,
    fingerprint: String,
    file_size: u64,
    fallback_title: String,
) -> Result<ParsedBook> {
    let raw = std::fs::read(path)?;
    let text = decode_txt_bytes(&raw);
    let chapters = detect_txt_chapters(&text);

    Ok(ParsedBook {
        metadata: BookMetadata {
            fingerprint,
            format: BookFormat::Txt,
            title: fallback_title,
            author: None,
            description: None,
            language: None,
            file_size,
            has_cover: false,
            chapters,
        },
        cover_bytes: None,
    })
}

/// Decodes TXT bytes with BOM detection and UTF-8 -> GB18030 fallback for Chinese novels.
pub fn decode_txt_bytes(raw: &[u8]) -> String {
    if raw.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8_lossy(&raw[3..]).into_owned();
    }
    if raw.starts_with(&[0xFF, 0xFE]) {
        let (cow, _, _) = UTF_16LE.decode(&raw[2..]);
        return cow.into_owned();
    }
    if raw.starts_with(&[0xFE, 0xFF]) {
        let (cow, _, _) = UTF_16BE.decode(&raw[2..]);
        return cow.into_owned();
    }

    let (cow, _, had_errors) = UTF_8.decode(raw);
    if !had_errors {
        return cow.into_owned();
    }

    let (gb_cow, _, _) = GB18030.decode(raw);
    gb_cow.into_owned()
}

/// Splits UTF-8 normalized TXT content into chapters using common Chinese/English heading heuristics.
pub fn detect_txt_chapters(text: &str) -> Vec<ChapterInfo> {
    let mut chapters = Vec::new();
    let mut offset: usize = 0;

    for line in text.split_inclusive('\n') {
        let trimmed = line.trim();
        if is_chapter_heading(trimmed) {
            let idx = chapters.len();
            chapters.push(ChapterInfo {
                index: idx,
                title: trimmed.to_string(),
                locator: format!("byte:{offset}"),
                byte_offset: Some(offset as u64),
            });
        }
        offset += line.len();
    }

    if chapters.is_empty() && !text.is_empty() {
        chapters.push(ChapterInfo {
            index: 0,
            title: "正文".to_string(),
            locator: "byte:0".to_string(),
            byte_offset: Some(0),
        });
    }

    chapters
}

fn is_chapter_heading(line: &str) -> bool {
    if line.is_empty() || line.chars().count() > 48 {
        return false;
    }

    if let Some(rest) = line.strip_prefix('第') {
        let mut chars = rest.chars().peekable();
        let mut num_len = 0;
        while let Some(&c) = chars.peek() {
            if c.is_ascii_digit() || "零一二三四五六七八九十百千万两〇".contains(c) {
                chars.next();
                num_len += 1;
            } else {
                break;
            }
        }
        if num_len > 0 {
            if let Some(unit) = chars.next() {
                if "章节回卷集部篇幕".contains(unit) {
                    return true;
                }
            }
        }
    }

    let lower = line.to_ascii_lowercase();
    if let Some(rest) = lower.strip_prefix("chapter ") {
        return rest
            .split_whitespace()
            .next()
            .map(|w| w.chars().all(|c| c.is_ascii_digit()))
            .unwrap_or(false);
    }

    matches!(line, "序" | "序章" | "楔子" | "前言" | "后记" | "尾声" | "番外")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_chinese_and_english_chapters() {
        let sample = "楔子\n一些开篇内容\n第一章 风起\n正文一\n第十二回 落幕\n正文二\nChapter 3 Finale\n结束";
        let chapters = detect_txt_chapters(sample);
        assert_eq!(chapters.len(), 4);
        assert_eq!(chapters[0].title, "楔子");
        assert_eq!(chapters[1].title, "第一章 风起");
        assert_eq!(chapters[2].title, "第十二回 落幕");
        assert_eq!(chapters[3].title, "Chapter 3 Finale");
    }

    #[test]
    fn decodes_gb18030_txt() {
        let (encoded, _, _) = GB18030.encode("第一章 测试编码");
        let decoded = decode_txt_bytes(&encoded);
        assert_eq!(decoded, "第一章 测试编码");
    }
}
