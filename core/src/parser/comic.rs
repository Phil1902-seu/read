use std::cmp::Ordering;
use std::fs::File;
use std::io::Read;
use std::path::Path;

use zip::ZipArchive;

use crate::model::{BookFormat, BookMetadata, ChapterDocument, ChapterInfo, ContentBlock};
use crate::parser::ParsedBook;
use crate::{CoreError, Result};

const IMAGE_EXTENSIONS: &[&str] = &["jpg", "jpeg", "png", "webp", "gif", "bmp", "avif"];

pub fn parse_comic(
    path: &Path,
    fingerprint: String,
    file_size: u64,
    fallback_title: String,
) -> Result<ParsedBook> {
    let mut archive = open_archive(path)?;
    let pages = collect_pages(&mut archive)?;
    if pages.is_empty() {
        return Err(CoreError::InvalidFormat(
            "漫画压缩包中没有图片页面".to_string(),
        ));
    }

    let chapters = pages
        .iter()
        .enumerate()
        .map(|(index, name)| ChapterInfo {
            index,
            title: page_title(name, index),
            locator: name.clone(),
            byte_offset: None,
        })
        .collect();

    let cover_bytes = read_entry(&mut archive, &pages[0])
        .ok()
        .map(|bytes| (bytes, page_mime(&pages[0])));

    Ok(ParsedBook {
        metadata: BookMetadata {
            fingerprint,
            format: BookFormat::Comic,
            title: fallback_title,
            author: None,
            description: None,
            language: None,
            file_size,
            has_cover: cover_bytes.is_some(),
            chapters,
        },
        cover_bytes,
    })
}

/// Reads one comic page as raw image bytes plus its MIME type.
pub fn read_comic_page(path: &Path, page_index: usize) -> Result<(Vec<u8>, String)> {
    let mut archive = open_archive(path)?;
    let pages = collect_pages(&mut archive)?;
    let name = pages.get(page_index).ok_or_else(|| {
        CoreError::InvalidFormat(format!("comic page {page_index} is out of range"))
    })?;
    let bytes = read_entry(&mut archive, name)?;
    Ok((bytes, page_mime(name)))
}

pub fn read_comic_page_doc(path: &Path, page_index: usize) -> Result<ChapterDocument> {
    let mut archive = open_archive(path)?;
    let pages = collect_pages(&mut archive)?;
    let name = pages.get(page_index).ok_or_else(|| {
        CoreError::InvalidFormat(format!("comic page {page_index} is out of range"))
    })?;
    Ok(ChapterDocument {
        chapter_index: page_index,
        title: page_title(name, page_index),
        blocks: vec![ContentBlock::Image {
            resource_path: name.clone(),
            alt: Some(page_title(name, page_index)),
            source_offset: 0,
        }],
    })
}

fn open_archive(path: &Path) -> Result<ZipArchive<File>> {
    let file = File::open(path)?;
    Ok(ZipArchive::new(file)?)
}

fn collect_pages(archive: &mut ZipArchive<File>) -> Result<Vec<String>> {
    let mut pages = Vec::new();
    for index in 0..archive.len() {
        let entry = archive.by_index(index)?;
        if entry.is_dir() {
            continue;
        }
        let name = entry.name().to_string();
        if is_page_entry(&name) {
            pages.push(name);
        }
    }
    pages.sort_by(|a, b| natural_cmp(a, b));
    Ok(pages)
}

fn is_page_entry(name: &str) -> bool {
    if name.starts_with("__MACOSX/") {
        return false;
    }
    let file_name = name.rsplit('/').next().unwrap_or(name);
    if file_name.is_empty() || file_name.starts_with('.') {
        return false;
    }
    let Some(ext) = file_name.rsplit_once('.').map(|(_, ext)| ext) else {
        return false;
    };
    IMAGE_EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str())
}

fn read_entry(archive: &mut ZipArchive<File>, name: &str) -> Result<Vec<u8>> {
    let mut entry = archive.by_name(name)?;
    let mut buf = Vec::with_capacity(entry.size() as usize);
    entry.read_to_end(&mut buf)?;
    Ok(buf)
}

fn page_title(name: &str, index: usize) -> String {
    let file_name = name.rsplit('/').next().unwrap_or(name);
    let stem = file_name
        .rsplit_once('.')
        .map(|(stem, _)| stem)
        .unwrap_or(file_name)
        .trim();
    if stem.is_empty() || stem.chars().all(|c| c.is_ascii_digit()) {
        format!("第 {} 页", index + 1)
    } else {
        stem.to_string()
    }
}

fn page_mime(name: &str) -> String {
    let ext = name
        .rsplit_once('.')
        .map(|(_, ext)| ext.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "png" => "image/png",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        "avif" => "image/avif",
        _ => "image/jpeg",
    }
    .to_string()
}

/// Case-insensitive natural ordering so `2.jpg` sorts before `10.jpg`.
fn natural_cmp(a: &str, b: &str) -> Ordering {
    let a: Vec<char> = a.to_lowercase().chars().collect();
    let b: Vec<char> = b.to_lowercase().chars().collect();
    let (mut i, mut j) = (0, 0);

    while i < a.len() && j < b.len() {
        if a[i].is_ascii_digit() && b[j].is_ascii_digit() {
            let start_a = i;
            while i < a.len() && a[i].is_ascii_digit() {
                i += 1;
            }
            let start_b = j;
            while j < b.len() && b[j].is_ascii_digit() {
                j += 1;
            }
            let num_a: String = a[start_a..i].iter().collect();
            let num_b: String = b[start_b..j].iter().collect();
            let trimmed_a = num_a.trim_start_matches('0');
            let trimmed_b = num_b.trim_start_matches('0');
            let ord = trimmed_a
                .len()
                .cmp(&trimmed_b.len())
                .then_with(|| trimmed_a.cmp(trimmed_b));
            if ord != Ordering::Equal {
                return ord;
            }
        } else {
            if a[i] != b[j] {
                return a[i].cmp(&b[j]);
            }
            i += 1;
            j += 1;
        }
    }

    a.len().cmp(&b.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn write_test_cbz(path: &Path) {
        let file = File::create(path).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let opts = zip::write::SimpleFileOptions::default();

        zip.start_file("10.jpg", opts).unwrap();
        zip.write_all(b"TEN").unwrap();
        zip.start_file("2.png", opts).unwrap();
        zip.write_all(b"TWO").unwrap();
        zip.start_file("__MACOSX/._2.png", opts).unwrap();
        zip.write_all(b"JUNK").unwrap();
        zip.start_file("notes.txt", opts).unwrap();
        zip.write_all(b"NOT A PAGE").unwrap();
        zip.finish().unwrap();
    }

    #[test]
    fn parses_cbz_pages_in_natural_order() {
        let tmp = std::env::temp_dir().join("read_core_test_comic.cbz");
        write_test_cbz(&tmp);

        let parsed = parse_comic(&tmp, "rf1:9:abc".into(), 9, "My Comic".into()).unwrap();
        let _ = std::fs::remove_file(&tmp);

        assert_eq!(parsed.metadata.format, BookFormat::Comic);
        assert_eq!(parsed.metadata.title, "My Comic");
        assert_eq!(parsed.metadata.chapters.len(), 2);
        assert_eq!(parsed.metadata.chapters[0].locator, "2.png");
        assert_eq!(parsed.metadata.chapters[0].title, "第 1 页");
        assert_eq!(parsed.metadata.chapters[1].locator, "10.jpg");
        assert_eq!(parsed.metadata.chapters[1].title, "第 2 页");
        assert!(parsed.metadata.has_cover);
        assert_eq!(parsed.cover_bytes.unwrap().0, b"TWO");
    }

    #[test]
    fn reads_comic_page_bytes_and_mime() {
        let tmp = std::env::temp_dir().join("read_core_test_comic_page.cbz");
        write_test_cbz(&tmp);

        let (bytes, mime) = read_comic_page(&tmp, 1).unwrap();
        assert_eq!(bytes, b"TEN");
        assert_eq!(mime, "image/jpeg");

        let doc = read_comic_page_doc(&tmp, 0).unwrap();
        assert_eq!(doc.title, "第 1 页");
        assert!(matches!(
            &doc.blocks[0],
            ContentBlock::Image { resource_path, .. } if resource_path == "2.png"
        ));

        assert!(read_comic_page(&tmp, 5).is_err());
        let _ = std::fs::remove_file(&tmp);
    }
}
