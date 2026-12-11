use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;

use crate::model::{ChapterDocument, ChapterInfo, ContentBlock, InlineRun};
use crate::{CoreError, Result};

/// Parses one chapter of a decoded TXT book into structured blocks.
///
/// Chapter ranges come from [`crate::parser::txt::detect_txt_chapters`]; every
/// block keeps the byte offset it had in the decoded source text so that
/// progress anchors survive cleaning rules and re-layout.
pub fn parse_txt_chapter(
    text: &str,
    chapters: &[ChapterInfo],
    chapter_index: usize,
) -> Result<ChapterDocument> {
    let chapter = chapters.get(chapter_index).ok_or_else(|| {
        CoreError::InvalidFormat(format!("chapter index {chapter_index} is out of range"))
    })?;

    let start = chapter.byte_offset.unwrap_or(0) as usize;
    let end = chapters
        .get(chapter_index + 1)
        .and_then(|next| next.byte_offset)
        .map(|offset| offset as usize)
        .unwrap_or(text.len());

    if start > end
        || end > text.len()
        || !text.is_char_boundary(start)
        || !text.is_char_boundary(end)
    {
        return Err(CoreError::InvalidFormat(
            "chapter byte range does not align with decoded text".into(),
        ));
    }

    let slice = &text[start..end];
    let mut blocks = vec![ContentBlock::Heading {
        level: 1,
        text: chapter.title.clone(),
        source_offset: start as u64,
    }];

    let mut line_offset = 0usize;
    for line in slice.split_inclusive('\n') {
        let raw = line.trim_end_matches(['\n', '\r']);
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            line_offset += line.len();
            continue;
        }
        // The first line of a detected chapter is the heading itself.
        if line_offset == 0 && trimmed == chapter.title {
            line_offset += line.len();
            continue;
        }
        let leading_ws = raw.len() - raw.trim_start().len();
        blocks.push(ContentBlock::Paragraph {
            runs: vec![InlineRun::Text(trimmed.to_string())],
            source_offset: (start + line_offset + leading_ws) as u64,
        });
        line_offset += line.len();
    }

    Ok(ChapterDocument {
        chapter_index,
        title: chapter.title.clone(),
        blocks,
    })
}

/// Parses one EPUB spine document (XHTML) into structured blocks.
///
/// `spine_dir` is the directory of the XHTML file inside the EPUB archive;
/// relative resource paths (covers, figures) are resolved against it.
pub fn parse_epub_chapter_xhtml(
    xhtml: &str,
    spine_dir: &str,
    chapter_index: usize,
    title: &str,
) -> Result<ChapterDocument> {
    let mut reader = Reader::from_str(xhtml);
    let mut buf = Vec::new();

    #[derive(Debug, Clone, PartialEq)]
    enum BlockKind {
        Heading(u8),
        Paragraph,
    }

    struct OpenBlock {
        tag: String,
        kind: BlockKind,
        start_offset: u64,
        runs: Vec<InlineRun>,
    }

    struct LinkFrame {
        runs_start: usize,
        href: String,
    }

    let mut blocks: Vec<ContentBlock> = Vec::new();
    let mut open: Vec<OpenBlock> = Vec::new();
    let mut styles: Vec<InlineRun> = Vec::new();
    let mut links: Vec<LinkFrame> = Vec::new();

    fn flush(open: &mut Vec<OpenBlock>, blocks: &mut Vec<ContentBlock>) {
        let Some(mut block) = open.pop() else {
            return;
        };
        trim_trailing_space(&mut block.runs);
        match block.kind {
            BlockKind::Paragraph => {
                if !block.runs.is_empty() {
                    blocks.push(ContentBlock::Paragraph {
                        runs: block.runs,
                        source_offset: block.start_offset,
                    });
                }
            }
            BlockKind::Heading(level) => {
                let text = runs_text(&block.runs).trim().to_string();
                if !text.is_empty() {
                    blocks.push(ContentBlock::Heading {
                        level,
                        text,
                        source_offset: block.start_offset,
                    });
                }
            }
        }
    }

    fn flush_if_tag(
        tag: &[u8],
        open: &mut Vec<OpenBlock>,
        blocks: &mut Vec<ContentBlock>,
    ) {
        let tag = String::from_utf8_lossy(tag);
        if open.last().map(|block| block.tag.as_str()) == Some(tag.as_ref()) {
            flush(open, blocks);
        }
    }

    fn flush_open(open: &mut Vec<OpenBlock>, blocks: &mut Vec<ContentBlock>) {
        while !open.is_empty() {
            flush(open, blocks);
        }
    }

    loop {
        let position = reader.buffer_position();
        let event = reader
            .read_event_into(&mut buf)
            .map_err(|err| CoreError::Xml(err.to_string()))?;

        match event {
            Event::Start(e) => {
                let local = e.local_name();
                let name = local.as_ref();
                match name {
                    b"h1" | b"h2" | b"h3" | b"h4" | b"h5" | b"h6" => {
                        let level = name[1] - b'0';
                        open.push(OpenBlock {
                            tag: format!("h{level}"),
                            kind: BlockKind::Heading(level),
                            start_offset: position,
                            runs: Vec::new(),
                        });
                    }
                    b"p" | b"div" => {
                        open.push(OpenBlock {
                            tag: String::from_utf8_lossy(name).into_owned(),
                            kind: BlockKind::Paragraph,
                            start_offset: position,
                            runs: Vec::new(),
                        });
                    }
                    b"b" | b"strong" => styles.push(InlineRun::Bold(String::new())),
                    b"i" | b"em" => styles.push(InlineRun::Italic(String::new())),
                    b"a" => {
                        let href = attr_value(&e, b"href").unwrap_or_default();
                        let runs_start = open.last().map(|block| block.runs.len()).unwrap_or(0);
                        links.push(LinkFrame { runs_start, href });
                    }
                    _ => {}
                }
            }
            Event::Empty(e) => {
                let local = e.local_name();
                match local.as_ref() {
                    b"img" => {
                        let src = attr_value(&e, b"src").unwrap_or_default();
                        let alt = attr_value(&e, b"alt");
                        flush_open(&mut open, &mut blocks);
                        blocks.push(ContentBlock::Image {
                            resource_path: resolve_path(spine_dir, &src),
                            alt,
                            source_offset: position,
                        });
                    }
                    b"hr" => {
                        flush_open(&mut open, &mut blocks);
                        blocks.push(ContentBlock::Separator {
                            source_offset: position,
                        });
                    }
                    _ => {}
                }
            }
            Event::Text(e) => {
                if open.is_empty() {
                    continue;
                }
                let text = e
                    .unescape()
                    .map_err(|err| CoreError::Xml(err.to_string()))?;
                let style = styles.last();
                if let Some(block) = open.last_mut() {
                    push_text(&mut block.runs, style, &text, !links.is_empty());
                }
            }
            Event::End(e) => {
                let local = e.local_name();
                let name = local.as_ref().to_vec();
                match name.as_slice() {
                    b"b" | b"strong" | b"i" | b"em" => {
                        styles.pop();
                    }
                    b"a" => {
                        if let Some(frame) = links.pop() {
                            if let Some(block) = open.last_mut() {
                                let start = frame.runs_start.min(block.runs.len());
                                let inner: Vec<InlineRun> = block.runs.split_off(start);
                                let text = runs_text(&inner).trim().to_string();
                                if !text.is_empty() {
                                    block.runs.push(InlineRun::Link {
                                        text,
                                        href: frame.href,
                                    });
                                }
                            }
                        }
                    }
                    _ => flush_if_tag(&name, &mut open, &mut blocks),
                }
            }
            Event::Eof => break,
            _ => {}
        }
        buf.clear();
    }

    flush_open(&mut open, &mut blocks);

    Ok(ChapterDocument {
        chapter_index,
        title: title.to_string(),
        blocks,
    })
}

/// Resolves a relative `..`/`.` href against a directory inside a book archive.
pub(crate) fn resolve_path(base_dir: &str, href: &str) -> String {
    if href.starts_with('/') {
        return href.trim_start_matches('/').to_string();
    }
    let mut parts: Vec<&str> = base_dir
        .split('/')
        .filter(|segment| !segment.is_empty())
        .collect();
    for segment in href.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    parts.join("/")
}

pub(crate) fn runs_text(runs: &[InlineRun]) -> String {
    let mut out = String::new();
    for run in runs {
        out.push_str(run.text());
    }
    out
}

fn trim_trailing_space(runs: &mut Vec<InlineRun>) {
    if let Some(last) = runs.last_mut() {
        match last {
            InlineRun::Text(text) | InlineRun::Bold(text) | InlineRun::Italic(text) => {
                let trimmed = text.trim_end();
                text.truncate(trimmed.len());
            }
            InlineRun::Link { text, .. } => {
                let trimmed = text.trim_end();
                text.truncate(trimmed.len());
            }
        }
    }
    runs.retain(|run| !run.text().is_empty());
}

fn push_text(runs: &mut Vec<InlineRun>, style: Option<&InlineRun>, raw: &str, force_new: bool) {
    let mut text = collapse_whitespace(raw);
    if text.is_empty() {
        return;
    }
    if runs.is_empty() {
        let trimmed = text.trim_start();
        if trimmed.len() != text.len() {
            text = trimmed.to_string();
        }
    }
    if text.is_empty() {
        return;
    }
    if force_new && style.is_none() {
        runs.push(InlineRun::Text(text));
        return;
    }
    match (runs.last_mut(), style) {
        (Some(InlineRun::Bold(last)), Some(InlineRun::Bold(_))) => last.push_str(&text),
        (Some(InlineRun::Italic(last)), Some(InlineRun::Italic(_))) => last.push_str(&text),
        (_, Some(InlineRun::Bold(_))) => runs.push(InlineRun::Bold(text)),
        (_, Some(InlineRun::Italic(_))) => runs.push(InlineRun::Italic(text)),
        _ => match runs.last_mut() {
            Some(InlineRun::Text(last)) if style.is_none() => last.push_str(&text),
            _ => runs.push(InlineRun::Text(text)),
        },
    }
}

fn collapse_whitespace(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut last_space = false;
    for ch in input.chars() {
        if ch.is_whitespace() {
            if !last_space {
                out.push(' ');
                last_space = true;
            }
        } else {
            out.push(ch);
            last_space = false;
        }
    }
    out
}

fn attr_value(e: &BytesStart<'_>, key: &[u8]) -> Option<String> {
    for attr in e.attributes().flatten() {
        if attr.key.as_ref() == key {
            return String::from_utf8(attr.value.into_owned()).ok();
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_txt_chapter_with_accurate_source_offsets() {
        let text = "第一章 开始\n第一段正文。\n\n第二段正文。\n第二章 继续\n结尾。";
        let chapters = crate::parser::txt::detect_txt_chapters(text);
        let doc = parse_txt_chapter(text, &chapters, 0).unwrap();
        assert_eq!(doc.title, "第一章 开始");
        assert!(matches!(&doc.blocks[0], ContentBlock::Heading { text, source_offset: 0, .. } if text == "第一章 开始"));
        assert!(matches!(&doc.blocks[1], ContentBlock::Paragraph { source_offset, .. } if *source_offset > 0));
        assert_eq!(doc.blocks.len(), 3);
    }

    #[test]
    fn parses_epub_xhtml_blocks_and_inline_styles() {
        let xhtml = r#"<html><body>
            <h1>Chapter One</h1>
            <p>Hello <b>world</b> and <em>rust</em>.</p>
            <img src="../Images/fig1.png" alt="Fig 1"/>
            <hr/>
        </body></html>"#;
        let doc = parse_epub_chapter_xhtml(xhtml, "OEBPS/Text", 0, "Chapter One").unwrap();
        assert_eq!(doc.blocks.len(), 4);
        assert!(matches!(&doc.blocks[0], ContentBlock::Heading { level: 1, text, .. } if text == "Chapter One"));
        assert!(matches!(&doc.blocks[2], ContentBlock::Image { resource_path, .. } if resource_path == "OEBPS/Images/fig1.png"));
        assert!(matches!(&doc.blocks[3], ContentBlock::Separator { .. }));
    }

    #[test]
    fn keeps_inline_styles_and_links() {
        let xhtml = r#"<div><p>普通<b>加粗</b>与<a href="https://example.com">链接</a>文本</p><p/><p>   </p></div>"#;
        let doc = parse_epub_chapter_xhtml(xhtml, "", 0, "t").unwrap();
        assert_eq!(doc.blocks.len(), 1);
        let ContentBlock::Paragraph { runs, .. } = &doc.blocks[0] else {
            panic!("expected paragraph");
        };
        assert!(runs.iter().any(|run| matches!(run, InlineRun::Bold(t) if t == "加粗")));
        assert!(runs.iter().any(
            |run| matches!(run, InlineRun::Link { text, href } if text == "链接" && href == "https://example.com")
        ));
    }

    #[test]
    fn resolves_relative_resource_paths() {
        assert_eq!(resolve_path("OEBPS/Text", "../Images/a.png"), "OEBPS/Images/a.png");
        assert_eq!(resolve_path("", "Images/a.png"), "Images/a.png");
        assert_eq!(resolve_path("OEBPS", "./a.png"), "OEBPS/a.png");
    }
}
