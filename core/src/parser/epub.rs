use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::path::Path;

use quick_xml::events::Event;
use quick_xml::Reader;
use zip::ZipArchive;

use crate::model::{BookFormat, BookMetadata, ChapterDocument, ChapterInfo};
use crate::parser::content::{parse_epub_chapter_xhtml, resolve_path};
use crate::parser::ParsedBook;
use crate::{CoreError, Result};

fn default_dir(path: &str) -> String {
    path.rsplit_once('/')
        .map(|(dir, _)| dir.to_string())
        .unwrap_or_default()
}

struct ManifestItem {
    href: String,
    media_type: String,
    properties: Option<String>,
}

pub fn parse_epub(
    path: &Path,
    fingerprint: String,
    file_size: u64,
    fallback_title: String,
) -> Result<ParsedBook> {
    let file = File::open(path)?;
    let mut archive = ZipArchive::new(file)?;

    let (opf_dir, parsed) = read_package(&mut archive)?;
    let titles = read_toc_titles(&mut archive, &opf_dir, &parsed);

    let cover_href = parsed.cover_id.as_ref().and_then(|id| parsed.manifest.get(id)).or_else(|| {
        parsed
            .manifest
            .values()
            .find(|item| {
                item.properties
                    .as_deref()
                    .map(|p| p.split_whitespace().any(|t| t == "cover-image"))
                    .unwrap_or(false)
            })
    });

    let cover_bytes = if let Some(item) = cover_href {
        let full_path = join_epub_path(&opf_dir, &item.href);
        read_zip_bytes(&mut archive, &full_path)
            .ok()
            .map(|bytes| (bytes, item.media_type.clone()))
    } else {
        None
    };

    let chapters = spine_chapters(&parsed, &opf_dir, &titles);

    Ok(ParsedBook {
        metadata: BookMetadata {
            fingerprint,
            format: BookFormat::Epub,
            title: parsed.title.unwrap_or(fallback_title),
            author: parsed.author,
            description: parsed.description,
            language: parsed.language,
            file_size,
            has_cover: cover_bytes.is_some(),
            chapters,
        },
        cover_bytes,
    })
}

struct OpfData {
    title: Option<String>,
    author: Option<String>,
    description: Option<String>,
    language: Option<String>,
    cover_id: Option<String>,
    spine_toc: Option<String>,
    manifest: HashMap<String, ManifestItem>,
    spine_ids: Vec<String>,
}

pub fn read_chapter(path: &Path, chapter_index: usize) -> Result<ChapterDocument> {
    let file = File::open(path)?;
    let mut archive = ZipArchive::new(file)?;
    let (opf_dir, data) = read_package(&mut archive)?;
    let titles = read_toc_titles(&mut archive, &opf_dir, &data);
    let chapters = spine_chapters(&data, &opf_dir, &titles);

    let chapter = chapters.get(chapter_index).ok_or_else(|| {
        CoreError::InvalidFormat(format!("chapter index {chapter_index} is out of range"))
    })?;
    let xhtml = read_zip_string(&mut archive, &chapter.locator)?;
    let spine_dir = default_dir(&chapter.locator);
    parse_epub_chapter_xhtml(&xhtml, &spine_dir, chapter_index, &chapter.title)
}

fn read_package(archive: &mut ZipArchive<File>) -> Result<(String, OpfData)> {
    let container_xml = read_zip_string(archive, "META-INF/container.xml")?;
    let opf_path = extract_rootfile_path(&container_xml)
        .ok_or_else(|| CoreError::InvalidFormat("missing OPF rootfile in container.xml".into()))?;
    let opf_xml = read_zip_string(archive, &opf_path)?;
    let opf_dir = default_dir(&opf_path);
    let data = parse_opf(&opf_xml)?;
    Ok((opf_dir, data))
}

fn spine_chapters(
    data: &OpfData,
    opf_dir: &str,
    titles: &HashMap<String, String>,
) -> Vec<ChapterInfo> {
    data.spine_ids
        .iter()
        .enumerate()
        .filter_map(|(idx, idref)| {
            data.manifest.get(idref).map(|item| {
                let locator = join_epub_path(opf_dir, &item.href);
                let title = titles
                    .get(&locator)
                    .cloned()
                    .unwrap_or_else(|| format!("Section {}", idx + 1));
                ChapterInfo {
                    index: idx,
                    title,
                    locator,
                    byte_offset: None,
                }
            })
        })
        .collect()
}

fn parse_opf(xml: &str) -> Result<OpfData> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(true);

    let mut data = OpfData {
        title: None,
        author: None,
        description: None,
        language: None,
        cover_id: None,
        spine_toc: None,
        manifest: HashMap::new(),
        spine_ids: Vec::new(),
    };

    let mut buf = Vec::new();
    let mut current_tag: Option<String> = None;

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let local = local_name_string(e.local_name().as_ref());
                match local.as_str() {
                    "title" | "creator" | "description" | "language" => {
                        current_tag = Some(local);
                    }
                    "item" => {
                        parse_manifest_item(&e, &mut data.manifest);
                    }
                    "itemref" => {
                        if let Some(idref) = attr_value(&e, b"idref") {
                            data.spine_ids.push(idref);
                        }
                    }
                    "spine" => {
                        if let Some(toc) = attr_value(&e, b"toc") {
                            data.spine_toc = Some(toc);
                        }
                    }
                    "meta" => {
                        if attr_value(&e, b"name").as_deref() == Some("cover") {
                            if let Some(content) = attr_value(&e, b"content") {
                                data.cover_id = Some(content);
                            }
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Empty(e)) => {
                let local = local_name_string(e.local_name().as_ref());
                match local.as_str() {
                    "item" => parse_manifest_item(&e, &mut data.manifest),
                    "itemref" => {
                        if let Some(idref) = attr_value(&e, b"idref") {
                            data.spine_ids.push(idref);
                        }
                    }
                    "spine" => {
                        if let Some(toc) = attr_value(&e, b"toc") {
                            data.spine_toc = Some(toc);
                        }
                    }
                    "meta" => {
                        if attr_value(&e, b"name").as_deref() == Some("cover") {
                            if let Some(content) = attr_value(&e, b"content") {
                                data.cover_id = Some(content);
                            }
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Text(e)) => {
                if let Some(tag) = current_tag.as_deref() {
                    let text = e
                        .unescape()
                        .map_err(|err| CoreError::Xml(err.to_string()))?
                        .trim()
                        .to_string();
                    if !text.is_empty() {
                        match tag {
                            "title" if data.title.is_none() => data.title = Some(text),
                            "creator" if data.author.is_none() => data.author = Some(text),
                            "description" if data.description.is_none() => {
                                data.description = Some(text)
                            }
                            "language" if data.language.is_none() => data.language = Some(text),
                            _ => {}
                        }
                    }
                }
            }
            Ok(Event::End(_)) => {
                current_tag = None;
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(CoreError::Xml(e.to_string())),
            _ => {}
        }
        buf.clear();
    }

    Ok(data)
}

fn parse_manifest_item(
    e: &quick_xml::events::BytesStart<'_>,
    manifest: &mut HashMap<String, ManifestItem>,
) {
    if let (Some(id), Some(href)) = (attr_value(e, b"id"), attr_value(e, b"href")) {
        let media_type =
            attr_value(e, b"media-type").unwrap_or_else(|| "application/octet-stream".into());
        let properties = attr_value(e, b"properties");
        manifest.insert(
            id,
            ManifestItem {
                href,
                media_type,
                properties,
            },
        );
    }
}

fn extract_rootfile_path(container_xml: &str) -> Option<String> {
    let mut reader = Reader::from_str(container_xml);
    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Empty(e)) | Ok(Event::Start(e)) => {
                if e.local_name().as_ref() == b"rootfile" {
                    if let Some(path) = attr_value(&e, b"full-path") {
                        return Some(path);
                    }
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
    None
}

fn attr_value(e: &quick_xml::events::BytesStart<'_>, key: &[u8]) -> Option<String> {
    for attr in e.attributes().flatten() {
        if attr.key.as_ref() == key {
            return String::from_utf8(attr.value.into_owned()).ok();
        }
    }
    None
}

fn local_name_string(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn join_epub_path(dir: &str, href: &str) -> String {
    if dir.is_empty() {
        href.to_string()
    } else {
        format!("{}/{}", dir.trim_end_matches('/'), href.trim_start_matches('/'))
    }
}

fn read_zip_string(archive: &mut ZipArchive<File>, name: &str) -> Result<String> {
    let bytes = read_zip_bytes(archive, name)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn read_zip_bytes(archive: &mut ZipArchive<File>, name: &str) -> Result<Vec<u8>> {
    let mut entry = archive.by_name(name)?;
    let mut buf = Vec::with_capacity(entry.size() as usize);
    entry.read_to_end(&mut buf)?;
    Ok(buf)
}

fn has_token(properties: Option<&str>, token: &str) -> bool {
    properties
        .map(|value| value.split_whitespace().any(|part| part == token))
        .unwrap_or(false)
}

/// Reads chapter titles from the EPUB2 NCX (`toc.ncx`) or the EPUB3 nav document.
fn read_toc_titles(
    archive: &mut ZipArchive<File>,
    opf_dir: &str,
    data: &OpfData,
) -> HashMap<String, String> {
    let mut titles = HashMap::new();

    if let Some(item) = data.spine_toc.as_ref().and_then(|id| data.manifest.get(id)) {
        let path = join_epub_path(opf_dir, &item.href);
        if let Ok(xml) = read_zip_string(archive, &path) {
            titles.extend(parse_ncx_titles(&xml, &default_dir(&path)));
        }
    }

    if titles.is_empty() {
        if let Some(item) = data
            .manifest
            .values()
            .find(|item| has_token(item.properties.as_deref(), "nav"))
        {
            let path = join_epub_path(opf_dir, &item.href);
            if let Ok(xml) = read_zip_string(archive, &path) {
                titles.extend(parse_nav_titles(&xml, &default_dir(&path)));
            }
        }
    }

    titles
}

fn record_toc_entry(
    e: &quick_xml::events::BytesStart<'_>,
    base_dir: &str,
    pending_title: &mut Option<String>,
    titles: &mut HashMap<String, String>,
) {
    let Some(src) = attr_value(e, b"src") else {
        return;
    };
    let href = src.split('#').next().unwrap_or(src.as_str());
    if href.is_empty() {
        return;
    }
    let path = resolve_path(base_dir, href);
    if let Some(title) = pending_title.take().filter(|title| !title.is_empty()) {
        titles.entry(path).or_insert(title);
    } else {
        titles.entry(path).or_insert_with(|| String::new());
    }
}

fn parse_ncx_titles(xml: &str, base_dir: &str) -> HashMap<String, String> {
    let mut reader = Reader::from_str(xml);
    let mut buf = Vec::new();
    let mut titles = HashMap::new();
    let mut in_label = false;
    let mut in_text = false;
    let mut text = String::new();
    let mut pending_title: Option<String> = None;

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => match e.local_name().as_ref() {
                b"navLabel" => in_label = true,
                b"text" if in_label => {
                    in_text = true;
                    text.clear();
                }
                b"content" => record_toc_entry(&e, base_dir, &mut pending_title, &mut titles),
                _ => {}
            },
            Ok(Event::Empty(e)) if e.local_name().as_ref() == b"content" => {
                record_toc_entry(&e, base_dir, &mut pending_title, &mut titles);
            }
            Ok(Event::Text(e)) if in_text => {
                if let Ok(value) = e.unescape() {
                    text.push_str(&value);
                }
            }
            Ok(Event::End(e)) => match e.local_name().as_ref() {
                b"text" => {
                    in_text = false;
                    let trimmed = text.trim();
                    if !trimmed.is_empty() {
                        pending_title = Some(trimmed.to_string());
                    }
                }
                b"navLabel" => in_label = false,
                _ => {}
            },
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }

    titles.retain(|_, title| !title.is_empty());
    titles
}

fn parse_nav_titles(xml: &str, base_dir: &str) -> HashMap<String, String> {
    let mut reader = Reader::from_str(xml);
    let mut buf = Vec::new();
    let mut titles = HashMap::new();
    let mut current_href: Option<String> = None;
    let mut text = String::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) if e.local_name().as_ref() == b"a" => {
                current_href = attr_value(&e, b"href");
                text.clear();
            }
            Ok(Event::Text(e)) if current_href.is_some() => {
                if let Ok(value) = e.unescape() {
                    text.push_str(&value);
                }
            }
            Ok(Event::End(e)) if e.local_name().as_ref() == b"a" => {
                if let Some(href) = current_href.take() {
                    let href = href.split('#').next().unwrap_or("");
                    let label = text.trim();
                    if !href.is_empty() && !label.is_empty() {
                        titles
                            .entry(resolve_path(base_dir, href))
                            .or_insert_with(|| label.to_string());
                    }
                }
                text.clear();
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }

    titles
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn parses_minimal_epub() {
        let tmp = std::env::temp_dir().join("read_core_test_book.epub");
        {
            let f = File::create(&tmp).unwrap();
            let mut zip = zip::ZipWriter::new(f);
            let opts = zip::write::SimpleFileOptions::default();

            zip.start_file("META-INF/container.xml", opts).unwrap();
            zip.write_all(
                br#"<?xml version="1.0"?>
                <container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
                  <rootfiles>
                    <rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/>
                  </rootfiles>
                </container>"#,
            )
            .unwrap();

            zip.start_file("OEBPS/content.opf", opts).unwrap();
            zip.write_all(
                br#"<?xml version="1.0" encoding="utf-8"?>
                <package xmlns="http://www.idpf.org/2007/opf" version="3.0">
                  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
                    <dc:title>Test Novel</dc:title>
                    <dc:creator>Author A</dc:creator>
                    <dc:language>zh-CN</dc:language>
                  </metadata>
                  <manifest>
                    <item id="c1" href="ch1.xhtml" media-type="application/xhtml+xml"/>
                    <item id="cov" href="cover.png" media-type="image/png" properties="cover-image"/>
                  </manifest>
                  <spine>
                    <itemref idref="c1"/>
                  </spine>
                </package>"#,
            )
            .unwrap();

            zip.start_file("OEBPS/cover.png", opts).unwrap();
            zip.write_all(b"PNGDATA").unwrap();
            zip.finish().unwrap();
        }

        let parsed = parse_epub(&tmp, "rf1:1:abc".into(), 100, "Fallback".into()).unwrap();
        let _ = std::fs::remove_file(&tmp);

        assert_eq!(parsed.metadata.title, "Test Novel");
        assert_eq!(parsed.metadata.author.as_deref(), Some("Author A"));
        assert_eq!(parsed.metadata.chapters.len(), 1);
        assert_eq!(parsed.metadata.chapters[0].locator, "OEBPS/ch1.xhtml");
        assert!(parsed.metadata.has_cover);
        assert_eq!(parsed.cover_bytes.unwrap().0, b"PNGDATA");
    }

    fn write_test_epub(path: &Path) {
        let f = File::create(path).unwrap();
        let mut zip = zip::ZipWriter::new(f);
        let opts = zip::write::SimpleFileOptions::default();

        zip.start_file("META-INF/container.xml", opts).unwrap();
        zip.write_all(
            br#"<?xml version="1.0"?>
            <container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
              <rootfiles>
                <rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/>
              </rootfiles>
            </container>"#,
        )
        .unwrap();

        zip.start_file("OEBPS/content.opf", opts).unwrap();
        zip.write_all(
            br#"<?xml version="1.0" encoding="utf-8"?>
            <package xmlns="http://www.idpf.org/2007/opf" version="2.0">
              <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
                <dc:title>Toc Novel</dc:title>
              </metadata>
              <manifest>
                <item id="ncx" href="toc.ncx" media-type="application/x-dtbncx+xml"/>
                <item id="c1" href="ch1.xhtml" media-type="application/xhtml+xml"/>
              </manifest>
              <spine toc="ncx">
                <itemref idref="c1"/>
              </spine>
            </package>"#,
        )
        .unwrap();

        let ncx = r#"<?xml version="1.0" encoding="utf-8"?>
        <ncx xmlns="http://www.daisy.org/z3986/2005/ncx/" version="2005-1">
          <navMap>
            <navPoint id="n1" playOrder="1">
              <navLabel><text>第一章 起点</text></navLabel>
              <content src="ch1.xhtml"/>
            </navPoint>
          </navMap>
        </ncx>"#;
        zip.start_file("OEBPS/toc.ncx", opts).unwrap();
        zip.write_all(ncx.as_bytes()).unwrap();

        let chapter = r#"<html><body><h1>第一章 起点</h1><p>正文内容。</p><img src="Images/f.png" alt="f"/></body></html>"#;
        zip.start_file("OEBPS/ch1.xhtml", opts).unwrap();
        zip.write_all(chapter.as_bytes()).unwrap();
        zip.finish().unwrap();
    }

    #[test]
    fn reads_chapter_titles_from_ncx_and_structured_blocks() {
        let tmp = std::env::temp_dir().join("read_core_test_ncx.epub");
        write_test_epub(&tmp);

        let parsed = parse_epub(&tmp, "rf1:2:def".into(), 200, "Fallback".into()).unwrap();
        assert_eq!(parsed.metadata.chapters.len(), 1);
        assert_eq!(parsed.metadata.chapters[0].title, "第一章 起点");

        let doc = read_chapter(&tmp, 0).unwrap();
        let _ = std::fs::remove_file(&tmp);

        assert_eq!(doc.title, "第一章 起点");
        assert_eq!(doc.blocks.len(), 3);
        assert!(matches!(&doc.blocks[0], crate::model::ContentBlock::Heading { text, .. } if text == "第一章 起点"));
        assert!(matches!(&doc.blocks[2], crate::model::ContentBlock::Image { resource_path, .. } if resource_path == "OEBPS/Images/f.png"));
    }
}
