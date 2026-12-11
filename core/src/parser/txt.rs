use std::path::Path;

use encoding_rs::{GB18030, UTF_16BE, UTF_16LE, UTF_8};
use regex::Regex;

use crate::model::{BookFormat, BookMetadata, ChapterInfo};
use crate::parser::ParsedBook;
use crate::{CoreError, Result};

pub fn parse_txt(
    path: &Path,
    fingerprint: String,
    file_size: u64,
    fallback_title: String,
) -> Result<ParsedBook> {
    parse_txt_with_rule(path, fingerprint, file_size, fallback_title, None)
}

/// Same as [`parse_txt`], with an optional custom chapter-heading regex.
pub fn parse_txt_with_rule(
    path: &Path,
    fingerprint: String,
    file_size: u64,
    fallback_title: String,
    rule: Option<&str>,
) -> Result<ParsedBook> {
    let raw = std::fs::read(path)?;
    let text = decode_txt_bytes(&raw);
    let chapters = detect_txt_chapters_with_rule(&text, rule)?;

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
    detect_txt_chapters_with_rule(text, None).expect("built-in chapter heuristics never fail")
}

/// Same as [`detect_txt_chapters`], but a non-empty `rule` replaces the built-in
/// heuristics: any non-empty trimmed line (≤128 chars) matching the regex becomes
/// a chapter heading. Returns an error when the regex does not compile.
pub fn detect_txt_chapters_with_rule(text: &str, rule: Option<&str>) -> Result<Vec<ChapterInfo>> {
    let custom = match rule.map(str::trim).filter(|r| !r.is_empty()) {
        Some(pattern) => Some(
            Regex::new(pattern)
                .map_err(|e| CoreError::InvalidFormat(format!("invalid txt chapter rule: {e}")))?,
        ),
        None => None,
    };

    let mut chapters = Vec::new();
    let mut offset: usize = 0;

    for line in text.split_inclusive('\n') {
        let trimmed = line.trim();
        let heading = match &custom {
            Some(re) => !trimmed.is_empty() && trimmed.chars().count() <= 128 && re.is_match(trimmed),
            None => is_chapter_heading(trimmed),
        };
        if heading {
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

    Ok(chapters)
}

/// Validates a custom chapter rule without reading any book.
pub fn validate_txt_rule(rule: &str) -> Result<()> {
    if rule.trim().is_empty() {
        return Ok(());
    }
    Regex::new(rule.trim())
        .map(|_| ())
        .map_err(|e| CoreError::InvalidFormat(format!("invalid txt chapter rule: {e}")))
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

    #[test]
    fn custom_rule_replaces_builtin_heuristics() {
        let sample = "第一章 不应命中\n正文一\n卷一 风起\n正文二\n卷二 落幕\n正文三";
        let chapters = detect_txt_chapters_with_rule(sample, Some(r"^卷[0-9一二三四五六七八九十]+")).unwrap();
        assert_eq!(chapters.len(), 2);
        assert_eq!(chapters[0].title, "卷一 风起");
        assert_eq!(chapters[1].title, "卷二 落幕");
        // 卷二 的 byte_offset 必须指向原文位置，供按章节读取内容
        let second = chapters[1].byte_offset.unwrap() as usize;
        assert!(sample[second..].starts_with("卷二 落幕"));
    }

    #[test]
    fn custom_rule_empty_and_invalid_cases() {
        // 空规则回退到内置启发式
        let chapters = detect_txt_chapters_with_rule("第一章 风起\n正文", Some("  ")).unwrap();
        assert_eq!(chapters.len(), 1);
        // 无命中时仍为整本书生成正文章节
        let chapters = detect_txt_chapters_with_rule("没有标题\n只有正文", Some(r"^第.+章")).unwrap();
        assert_eq!(chapters.len(), 1);
        assert_eq!(chapters[0].title, "正文");
        // 非法正则应报错
        assert!(detect_txt_chapters_with_rule("第一章", Some("[")).is_err());
        assert!(validate_txt_rule("[").is_err());
        assert!(validate_txt_rule("").is_ok());
        assert!(validate_txt_rule(r"^第[0-9]+章").is_ok());
    }

    #[test]
    fn custom_rule_handles_crlf_and_skips_long_lines() {
        let long_heading = format!("卷{}", "长".repeat(200));
        let sample = format!("卷一 风起\r\n正文一\r\n{long_heading}\r\n不应命中\r\n卷二 落幕\r\n正文二\r\n");
        let chapters = detect_txt_chapters_with_rule(&sample, Some(r"^卷")).unwrap();
        assert_eq!(chapters.len(), 2, "超过 128 字符的行不算章节");
        assert_eq!(chapters[0].title, "卷一 风起", "CRLF 的 \\r 应被去除");
        assert_eq!(chapters[1].title, "卷二 落幕");
        // CRLF 下 byte_offset 仍指向原始字节位置
        let second = chapters[1].byte_offset.unwrap() as usize;
        assert!(sample[second..].starts_with("卷二 落幕"));
    }

    #[test]
    fn custom_rule_uses_partial_match_semantics() {
        // regex.is_match 是包含匹配，^/$ 锚点由用户自己控制
        let sample = "第一章\n正文\n终章\n正文\n第一章 重复出现\n正文";
        let chapters = detect_txt_chapters_with_rule(sample, Some("章$")).unwrap();
        assert_eq!(chapters.len(), 2, "只有以“章”结尾的行命中");
        assert_eq!(chapters[0].title, "第一章");
        assert_eq!(chapters[1].title, "终章");
        let anchored = detect_txt_chapters_with_rule(sample, Some(r"^第[0-9一二三四五六七八九十]+章$")).unwrap();
        assert_eq!(anchored.len(), 1);
    }
}
