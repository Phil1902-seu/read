use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::model::{ChapterDocument, ContentBlock, InlineRun};
use crate::{CoreError, Result};

/// A user configured text replacement rule (global or scoped to one book).
///
/// Rules are synced between devices like any other entity; `id` is a client
/// generated UUID, `updated_at` a UTC millisecond timestamp and `deleted_at`
/// marks tombstones.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ReplaceRule {
    pub id: String,
    pub name: String,
    pub pattern: String,
    pub replacement: String,
    pub is_regex: bool,
    pub scope_fingerprint: Option<String>,
    pub enabled: bool,
    pub sort_order: i64,
    pub updated_at: i64,
    pub deleted_at: Option<i64>,
}

struct CompiledRule<'a> {
    regex: Option<Regex>,
    pattern: &'a str,
    replacement: &'a str,
}

impl<'a> CompiledRule<'a> {
    fn new(rule: &'a ReplaceRule) -> Result<Self> {
        let regex = if rule.is_regex {
            Some(
                Regex::new(&rule.pattern)
                    .map_err(|err| CoreError::Regex(err.to_string()))?,
            )
        } else {
            None
        };
        Ok(Self {
            regex,
            pattern: &rule.pattern,
            replacement: &rule.replacement,
        })
    }

    fn transform(&self, text: &str) -> String {
        match &self.regex {
            Some(regex) => regex.replace_all(text, self.replacement).into_owned(),
            None => text.replace(self.pattern, self.replacement),
        }
    }
}

/// Applies active replacement rules to a chapter document.
///
/// Every block keeps its original `source_offset`, so progress anchors and
/// "jump back to this paragraph" actions stay valid when rules are toggled.
/// Blocks that become empty after cleaning are dropped.
pub fn apply_replace_rules(
    doc: &ChapterDocument,
    rules: &[ReplaceRule],
    book_fingerprint: &str,
) -> Result<ChapterDocument> {
    let mut active: Vec<&ReplaceRule> = rules
        .iter()
        .filter(|rule| {
            rule.enabled
                && rule.deleted_at.is_none()
                && rule
                    .scope_fingerprint
                    .as_deref()
                    .map(|scope| scope == book_fingerprint)
                    .unwrap_or(true)
        })
        .collect();
    active.sort_by_key(|rule| rule.sort_order);

    let compiled: Vec<CompiledRule<'_>> = active
        .iter()
        .map(|rule| CompiledRule::new(rule))
        .collect::<Result<_>>()?;

    let mut blocks = Vec::with_capacity(doc.blocks.len());
    for block in &doc.blocks {
        match block {
            ContentBlock::Heading {
                level,
                text,
                source_offset,
            } => {
                let mut cleaned = text.clone();
                for rule in &compiled {
                    cleaned = rule.transform(&cleaned);
                    if cleaned.is_empty() {
                        break;
                    }
                }
                let cleaned = cleaned.trim().to_string();
                if !cleaned.is_empty() {
                    blocks.push(ContentBlock::Heading {
                        level: *level,
                        text: cleaned,
                        source_offset: *source_offset,
                    });
                }
            }
            ContentBlock::Paragraph { runs, source_offset } => {
                let cleaned_runs: Vec<InlineRun> = runs
                    .iter()
                    .map(|run| clean_run(run, &compiled))
                    .filter(|run| !run.text().is_empty())
                    .collect();
                let has_text = cleaned_runs.iter().any(|run| !run.text().trim().is_empty());
                if has_text {
                    blocks.push(ContentBlock::Paragraph {
                        runs: cleaned_runs,
                        source_offset: *source_offset,
                    });
                }
            }
            other => blocks.push(other.clone()),
        }
    }

    Ok(ChapterDocument {
        chapter_index: doc.chapter_index,
        title: doc.title.clone(),
        blocks,
    })
}

fn clean_run(run: &InlineRun, rules: &[CompiledRule<'_>]) -> InlineRun {
    let mut text = run.text().to_string();
    for rule in rules {
        text = rule.transform(&text);
        if text.is_empty() {
            break;
        }
    }
    match run {
        InlineRun::Text(_) => InlineRun::Text(text),
        InlineRun::Bold(_) => InlineRun::Bold(text),
        InlineRun::Italic(_) => InlineRun::Italic(text),
        InlineRun::Link { href, .. } => InlineRun::Link {
            text,
            href: href.clone(),
        },
    }
}

/// Finds the block that contains the given pre-cleaning source offset.
///
/// Returns the last block whose `source_offset` is not greater than the target,
/// which keeps anchor lookups stable even when cleaning removed earlier blocks.
pub fn locate_block_by_source_offset(doc: &ChapterDocument, target_offset: u64) -> Option<usize> {
    let mut found = None;
    for (index, block) in doc.blocks.iter().enumerate() {
        if block.source_offset() <= target_offset {
            found = Some(index);
        } else {
            break;
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paragraph(text: &str, offset: u64) -> ContentBlock {
        ContentBlock::Paragraph {
            runs: vec![InlineRun::Text(text.into())],
            source_offset: offset,
        }
    }

    fn rule(pattern: &str, replacement: &str, is_regex: bool, scope: Option<&str>) -> ReplaceRule {
        ReplaceRule {
            id: "r1".into(),
            name: "rule".into(),
            pattern: pattern.into(),
            replacement: replacement.into(),
            is_regex,
            scope_fingerprint: scope.map(str::to_string),
            enabled: true,
            sort_order: 0,
            updated_at: 100,
            deleted_at: None,
        }
    }

    #[test]
    fn toggling_cleaning_rule_preserves_source_offset_block_lookup() {
        let doc = ChapterDocument {
            chapter_index: 0,
            title: "第一章".into(),
            blocks: vec![
                paragraph("【广告：关注公众号】", 0),
                paragraph("真正的关键正文段落。", 120),
            ],
        };
        let rule = rule(r"【广告：[^】]+】", "", true, None);
        let cleaned = apply_replace_rules(&doc, &[rule], "rf1:1:x").unwrap();
        assert_eq!(cleaned.blocks.len(), 1);
        assert_eq!(cleaned.blocks[0].source_offset(), 120);
        assert_eq!(locate_block_by_source_offset(&doc, 120), Some(1));
        assert_eq!(locate_block_by_source_offset(&cleaned, 120), Some(0));
    }

    #[test]
    fn literal_rules_and_scope_filtering_work() {
        let doc = ChapterDocument {
            chapter_index: 0,
            title: "t".into(),
            blocks: vec![paragraph("本站域名 example.com 欢迎阅读", 0)],
        };
        let global = rule("本站域名 example.com", "", false, None);
        let scoped_other = rule("欢迎", "", false, Some("rf1:other"));

        let cleaned = apply_replace_rules(&doc, &[global, scoped_other], "rf1:mine").unwrap();
        let ContentBlock::Paragraph { runs, .. } = &cleaned.blocks[0] else {
            panic!("expected paragraph");
        };
        let text = runs.iter().map(|run| run.text()).collect::<String>();
        assert_eq!(text.trim(), "欢迎阅读");
    }

    #[test]
    fn disabled_and_deleted_rules_are_ignored() {
        let doc = ChapterDocument {
            chapter_index: 0,
            title: "t".into(),
            blocks: vec![paragraph("保留这段文字", 0)],
        };
        let mut disabled = rule("保留", "", false, None);
        disabled.enabled = false;
        let mut deleted = rule("这段", "", false, None);
        deleted.id = "r2".into();
        deleted.deleted_at = Some(200);

        let cleaned = apply_replace_rules(&doc, &[disabled, deleted], "rf1:x").unwrap();
        assert_eq!(cleaned.blocks.len(), 1);
        let ContentBlock::Paragraph { runs, .. } = &cleaned.blocks[0] else {
            panic!("expected paragraph");
        };
        assert_eq!(runs[0].text(), "保留这段文字");
    }

    #[test]
    fn regex_rules_support_capture_groups() {
        let doc = ChapterDocument {
            chapter_index: 0,
            title: "t".into(),
            blocks: vec![paragraph("第12章 风起", 0)],
        };
        let rule = rule(r"第(\d+)章", "第${1}节", true, None);
        let cleaned = apply_replace_rules(&doc, &[rule], "rf1:x").unwrap();
        let ContentBlock::Paragraph { runs, .. } = &cleaned.blocks[0] else {
            panic!("expected paragraph");
        };
        assert_eq!(runs[0].text(), "第12节 风起");
    }

    #[test]
    fn invalid_regex_is_reported() {
        let doc = ChapterDocument {
            chapter_index: 0,
            title: "t".into(),
            blocks: vec![],
        };
        let rule = rule("([", "", true, None);
        assert!(apply_replace_rules(&doc, &[rule], "rf1:x").is_err());
    }
}
