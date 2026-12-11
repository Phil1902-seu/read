use serde::{Deserialize, Serialize};

use crate::model::{ChapterDocument, ContentBlock};

/// One full text search hit inside a chapter.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SearchHit {
    pub chapter_index: usize,
    pub chapter_title: String,
    pub source_offset: u64,
    pub snippet: String,
}

const SNIPPET_CONTEXT_CHARS: usize = 20;

/// Case-insensitive substring search across cleaned chapter documents.
pub fn search_book_chapters(chapters: &[ChapterDocument], query: &str) -> Vec<SearchHit> {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return Vec::new();
    }

    let mut hits = Vec::new();
    for chapter in chapters {
        for block in &chapter.blocks {
            let Some(text) = block_text(block) else {
                continue;
            };
            if let Some(snippet) = find_snippet(&text, &needle) {
                hits.push(SearchHit {
                    chapter_index: chapter.chapter_index,
                    chapter_title: chapter.title.clone(),
                    source_offset: block.source_offset(),
                    snippet,
                });
            }
        }
    }
    hits
}

fn block_text(block: &ContentBlock) -> Option<String> {
    match block {
        ContentBlock::Heading { text, .. } => Some(text.clone()),
        ContentBlock::Paragraph { runs, .. } => {
            Some(runs.iter().map(|run| run.text()).collect::<String>())
        }
        ContentBlock::Image { alt, .. } => alt.clone(),
        ContentBlock::Separator { .. } => None,
    }
}

fn find_snippet(text: &str, needle: &str) -> Option<String> {
    let lower = text.to_lowercase();
    let byte_index = lower.find(needle)?;
    let char_index = lower[..byte_index].chars().count();
    let needle_len = needle.chars().count();
    let chars: Vec<char> = text.chars().collect();

    let start = char_index.saturating_sub(SNIPPET_CONTEXT_CHARS);
    let end = (char_index + needle_len + SNIPPET_CONTEXT_CHARS).min(chars.len());

    let mut snippet: String = chars[start..end].iter().collect();
    if start > 0 {
        snippet.insert(0, '…');
    }
    if end < chars.len() {
        snippet.push('…');
    }
    Some(snippet)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::InlineRun;

    fn doc(index: usize, title: &str, text: &str, offset: u64) -> ChapterDocument {
        ChapterDocument {
            chapter_index: index,
            title: title.into(),
            blocks: vec![ContentBlock::Paragraph {
                runs: vec![InlineRun::Text(text.into())],
                source_offset: offset,
            }],
        }
    }

    #[test]
    fn search_chapters_finds_hits_with_source_offset_and_snippet() {
        let doc = doc(2, "第三章", "黑暗森林法则是宇宙的真相。", 450);
        let hits = search_book_chapters(&[doc], "黑暗森林");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].chapter_index, 2);
        assert_eq!(hits[0].source_offset, 450);
        assert!(hits[0].snippet.contains("黑暗森林"));
    }

    #[test]
    fn search_is_case_insensitive_and_searches_headings() {
        let chapters = vec![ChapterDocument {
            chapter_index: 0,
            title: "Chapter One".into(),
            blocks: vec![
                ContentBlock::Heading {
                    level: 1,
                    text: "Chapter One".into(),
                    source_offset: 0,
                },
                ContentBlock::Paragraph {
                    runs: vec![InlineRun::Text("The Dark Forest answers.".into())],
                    source_offset: 12,
                },
            ],
        }];
        let hits = search_book_chapters(&chapters, "chapter one");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].source_offset, 0);

        let hits = search_book_chapters(&chapters, "DARK FOREST");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].source_offset, 12);
    }

    #[test]
    fn empty_query_and_no_match_return_nothing() {
        let doc = doc(0, "t", "内容", 0);
        assert!(search_book_chapters(&[doc.clone()], "   ").is_empty());
        assert!(search_book_chapters(&[doc], "不存在").is_empty());
    }

    #[test]
    fn snippet_is_windowed_around_the_match() {
        let long = format!("{}关键字{}", "前".repeat(60), "后".repeat(60));
        let hits = search_book_chapters(&[doc(0, "t", &long, 0)], "关键字");
        assert_eq!(hits.len(), 1);
        assert!(hits[0].snippet.starts_with('…'));
        assert!(hits[0].snippet.ends_with('…'));
    }
}
