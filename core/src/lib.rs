pub mod cleaning;
pub mod fingerprint;
pub mod mobile;
pub mod model;
pub mod parser;
pub mod search;
pub mod sync;

use thiserror::Error;

uniffi::setup_scaffolding!();

#[derive(Debug, Error)]
pub enum CoreError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("invalid book format: {0}")]
    InvalidFormat(String),
    #[error("zip archive error: {0}")]
    Zip(#[from] zip::result::ZipError),
    #[error("invalid replacement rule regex: {0}")]
    Regex(String),
    #[error("xml parse error: {0}")]
    Xml(String),
}

pub type Result<T> = std::result::Result<T, CoreError>;

#[cfg(test)]
mod mobile_tests {
    use super::mobile::MobileBook;

    fn write_temp_txt(name: &str, content: &str) -> std::path::PathBuf {
        let path = std::env::temp_dir().join(format!("read-mobile-{}-{name}.txt", std::process::id()));
        std::fs::write(&path, content).expect("write temp txt");
        path
    }

    #[test]
    fn exports_rf1_fingerprint_for_android() {
        assert_eq!(
            crate::mobile::fingerprint_bytes(b"Read M0".to_vec()),
            "rf1:7:e05a9be7d221df7dfb08b274acc7cbc63d96c15b7b0674df55b8e4bb86433a50"
        );
    }

    #[test]
    fn mobile_book_exposes_chapters_and_structured_blocks() {
        let path = write_temp_txt(
            "chapters",
            "第一章 启程\n第一段正文。\n\n第二章 归途\n第二段正文。\n",
        );

        let book = MobileBook::open_file(path.to_string_lossy().into_owned()).expect("open txt book");

        assert_eq!(2, book.chapter_count());
        assert_eq!(None, book.author());
        let chapters = book.chapters_json().expect("chapters json");
        assert!(chapters.contains("第一章 启程"), "unexpected chapters: {chapters}");

        let chapter = book.chapter_json(1).expect("chapter json");
        assert!(chapter.contains("第二段正文"), "unexpected chapter: {chapter}");
        assert!(chapter.contains("\"kind\":\"paragraph\""), "missing blocks: {chapter}");

        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn mobile_search_and_cleaning_rules_are_exposed() {
        let path = write_temp_txt(
            "search",
            "第一章 启程\n黑暗森林就在眼前。\n\n第二章 归途\n广告推广 真正的正文。\n",
        );
        let book = MobileBook::open_file(path.to_string_lossy().into_owned()).expect("open txt book");

        let hits = book
            .search_json("黑暗森林".to_string(), None, None)
            .expect("search json");
        assert!(hits.contains("\"chapter_index\":0"), "unexpected hits: {hits}");
        assert!(hits.contains("黑暗森林"), "unexpected hits: {hits}");

        let rules = r#"[{"id":"r1","name":"去广告","pattern":"广告推广 ","replacement":"","is_regex":false,"scope_fingerprint":null,"enabled":true,"sort_order":0,"updated_at":1,"deleted_at":null}]"#;
        let cleaned_hits = book
            .search_json(
                "广告推广".to_string(),
                Some(rules.to_string()),
                Some("rf1:x".to_string()),
            )
            .expect("search with rules");
        assert_eq!("[]", cleaned_hits);

        let chapter = book
            .chapter_json_with_rules(1, rules.to_string(), "rf1:x".to_string())
            .expect("chapter with rules");
        assert!(!chapter.contains("广告推广"), "rule was not applied: {chapter}");
        assert!(chapter.contains("真正的正文"), "unexpected chapter: {chapter}");

        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn mobile_search_rejects_malformed_rules() {
        let path = write_temp_txt("bad-rules", "第一章 启程\n正文。\n");
        let book = MobileBook::open_file(path.to_string_lossy().into_owned()).expect("open txt book");

        let error = book
            .search_json("正文".to_string(), Some("{not json".to_string()), None)
            .err()
            .expect("malformed rules must fail");

        assert!(error.to_string().contains("replace rules"), "unexpected error: {error}");

        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn mobile_book_reports_missing_file() {
        let error = MobileBook::open_file("/nonexistent/read/missing.txt".to_string())
            .err()
            .expect("missing file must fail");

        assert!(error.to_string().contains("I/O"), "unexpected error: {error}");
    }
}
