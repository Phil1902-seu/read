use super::*;

use axum::body::to_bytes;
use axum::http::Request;
use std::sync::atomic::{AtomicUsize, Ordering};

static TEST_ID: AtomicUsize = AtomicUsize::new(0);

struct TestApp {
    router: Router,
    dir: PathBuf,
    db: Database,
}

impl TestApp {
    fn new(name: &str) -> Self {
        Self::with_token(name, None)
    }

    fn with_token(name: &str, auth_token: Option<&str>) -> Self {
        let id = TEST_ID.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!(
            "read_api_test_{name}_{}_{}",
            std::process::id(),
            id
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let books_dir = dir.join("books");
        let uploads_dir = dir.join("uploads");
        let covers_dir = dir.join("covers");
        std::fs::create_dir_all(&books_dir).unwrap();
        std::fs::create_dir_all(&uploads_dir).unwrap();
        std::fs::create_dir_all(&covers_dir).unwrap();

        let db = Database::open(&dir.join("read.db")).unwrap();
        let state = Arc::new(AppState {
            db: db.clone(),
            books_dir,
            uploads_dir,
            covers_dir,
            auth_token: auth_token.map(str::to_string),
            scan: Arc::new(ScanState::default()),
        });
        Self {
            router: build_router(state),
            dir,
            db,
        }
    }

    async fn call(&self, request: Request<Body>) -> Response {
        self.router.clone().oneshot(request).await.unwrap()
    }

    async fn upload(&self, name: &str, content: &[u8]) -> Response {
        let boundary = "----readtestboundary";
        let mut body = Vec::new();
        body.extend_from_slice(
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{name}\"\r\nContent-Type: application/octet-stream\r\n\r\n"
            )
            .as_bytes(),
        );
        body.extend_from_slice(content);
        body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());

        let request = Request::builder()
            .method("POST")
            .uri("/api/v1/books/upload")
            .header(
                header::CONTENT_TYPE,
                format!("multipart/form-data; boundary={boundary}"),
            )
            .body(Body::from(body))
            .unwrap();
        self.call(request).await
    }
}

impl Drop for TestApp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

async fn json_body<T: serde::de::DeserializeOwned>(response: Response) -> T {
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

#[tokio::test]
async fn upload_rejects_invalid_extension_and_path_traversal_and_dedups_rf1() {
    let app = TestApp::new("upload");

    let bad_ext = app.upload("malware.exe", b"not a book").await;
    assert_eq!(bad_ext.status(), StatusCode::BAD_REQUEST);

    let traversal = app.upload("../evil.txt", b"chapter").await;
    assert_eq!(traversal.status(), StatusCode::BAD_REQUEST);

    let created = app
        .upload("novel.txt", "第一章\n正文内容".as_bytes())
        .await;
    assert_eq!(created.status(), StatusCode::CREATED);
    let created: UploadResponse = json_body(created).await;
    assert!(!created.deduplicated);
    assert_eq!(created.book.source_kind, BookSourceKind::Upload);
    assert_eq!(created.book.title, "novel");

    let duplicate = app
        .upload("novel_copy.txt", "第一章\n正文内容".as_bytes())
        .await;
    assert_eq!(duplicate.status(), StatusCode::OK);
    let duplicate: UploadResponse = json_body(duplicate).await;
    assert!(duplicate.deduplicated);
    assert_eq!(duplicate.book.fingerprint, created.book.fingerprint);
}

#[tokio::test]
async fn metadata_patch_cover_put_and_delete_restore_flow() {
    let app = TestApp::new("metadata");

    let created = app.upload("novel.txt", "第一章\n正文内容".as_bytes()).await;
    assert_eq!(created.status(), StatusCode::CREATED);
    let created: UploadResponse = json_body(created).await;
    let fingerprint = created.book.fingerprint.clone();

    let patch = Request::builder()
        .method("PATCH")
        .uri(format!("/api/v1/books/{fingerprint}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            serde_json::json!({ "title": "新书名", "description": "新简介" }).to_string(),
        ))
        .unwrap();
    let patched = app.call(patch).await;
    assert_eq!(patched.status(), StatusCode::OK);
    let patched: BookSummary = json_body(patched).await;
    assert_eq!(patched.title, "新书名");
    assert_eq!(patched.description.as_deref(), Some("新简介"));

    let png = b"\x89PNG\r\n\x1a\ncover".to_vec();
    let cover = Request::builder()
        .method("PUT")
        .uri(format!("/api/v1/books/{fingerprint}/cover"))
        .header(header::CONTENT_TYPE, "image/png")
        .body(Body::from(png))
        .unwrap();
    let cover_res = app.call(cover).await;
    assert_eq!(cover_res.status(), StatusCode::OK);

    let read_cover = Request::builder()
        .method("GET")
        .uri(format!("/api/v1/books/{fingerprint}/cover"))
        .body(Body::empty())
        .unwrap();
    let read_cover = app.call(read_cover).await;
    assert_eq!(read_cover.status(), StatusCode::OK);
    assert_eq!(
        read_cover
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok()),
        Some("image/png")
    );

    // Index a read-only book, then delete it: it must land in the excluded list.
    let ro_path = app.dir.join("books").join("ro.txt");
    std::fs::write(&ro_path, "第一章 只读\n内容").unwrap();
    let parsed = read_core::parser::parse_book_file(&ro_path).unwrap();
    app.db
        .upsert_book(
            &parsed.metadata,
            &ro_path.to_string_lossy(),
            None,
            BookSourceKind::BooksRo,
            now_millis(),
        )
        .unwrap();
    let ro_fingerprint = parsed.metadata.fingerprint.clone();

    let delete = Request::builder()
        .method("DELETE")
        .uri(format!("/api/v1/books/{ro_fingerprint}"))
        .body(Body::empty())
        .unwrap();
    assert_eq!(app.call(delete).await.status(), StatusCode::OK);

    let excluded = Request::builder()
        .method("GET")
        .uri("/api/v1/excluded")
        .body(Body::empty())
        .unwrap();
    let excluded = app.call(excluded).await;
    assert_eq!(excluded.status(), StatusCode::OK);
    let excluded: Vec<serde_json::Value> = json_body(excluded).await;
    assert_eq!(excluded.len(), 1);
    assert_eq!(excluded[0]["fingerprint"], ro_fingerprint.as_str());

    let restore = Request::builder()
        .method("POST")
        .uri(format!("/api/v1/books/{ro_fingerprint}/restore"))
        .body(Body::empty())
        .unwrap();
    assert_eq!(app.call(restore).await.status(), StatusCode::OK);
}

#[tokio::test]
async fn stats_endpoint_reports_reading_time() {
    let app = TestApp::new("stats");
    let payload = read_core::sync::SyncPayload {
        reading_sessions: vec![read_core::sync::ReadingSession {
            id: "s1".into(),
            book_fingerprint: None,
            is_local_only: true,
            device_id: "phone".into(),
            started_at: now_millis() - 1_000,
            ended_at: now_millis(),
            duration_ms: 42_000,
            updated_at: now_millis(),
        }],
        ..Default::default()
    };
    let push = Request::builder()
        .method("POST")
        .uri("/api/v1/sync/push")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(serde_json::to_vec(&payload).unwrap()))
        .unwrap();
    assert_eq!(app.call(push).await.status(), StatusCode::OK);

    let stats = Request::builder()
        .method("GET")
        .uri("/api/v1/stats?days=30")
        .body(Body::empty())
        .unwrap();
    let stats = app.call(stats).await;
    assert_eq!(stats.status(), StatusCode::OK);
    let stats: serde_json::Value = json_body(stats).await;
    assert_eq!(stats["total_duration_ms"], 42_000);
    assert_eq!(stats["session_count"], 1);
    assert_eq!(stats["by_book"].as_array().unwrap().len(), 0);
    assert_eq!(stats["recent"].as_array().unwrap().len(), 1);
    assert_eq!(stats["daily"].as_array().unwrap().len(), 30);

    // The web console switches between 7/30/90/365-day windows.
    let weekly = Request::builder()
        .method("GET")
        .uri("/api/v1/stats?days=7")
        .body(Body::empty())
        .unwrap();
    let weekly = app.call(weekly).await;
    assert_eq!(weekly.status(), StatusCode::OK);
    let weekly: serde_json::Value = json_body(weekly).await;
    assert_eq!(weekly["daily"].as_array().unwrap().len(), 7);
    assert_eq!(weekly["total_duration_ms"], 42_000);
}

#[tokio::test]
async fn book_listing_supports_filters_and_counts() {
    let app = TestApp::new("book_listing");

    let alpha = app
        .upload("alpha.txt", "第一章\nAlpha 内容".as_bytes())
        .await;
    let alpha: UploadResponse = json_body(alpha).await;
    let beta = app.upload("beta.txt", "第一章\nBeta 内容".as_bytes()).await;
    let beta: UploadResponse = json_body(beta).await;

    let list = Request::builder()
        .method("GET")
        .uri("/api/v1/books?sort=title&order=asc")
        .body(Body::empty())
        .unwrap();
    let list = app.call(list).await;
    assert_eq!(list.status(), StatusCode::OK);
    let list: Vec<BookSummary> = json_body(list).await;
    let titles: Vec<&str> = list.iter().map(|book| book.title.as_str()).collect();
    assert_eq!(titles, ["alpha", "beta"]);

    let count = Request::builder()
        .method("GET")
        .uri("/api/v1/books/count")
        .body(Body::empty())
        .unwrap();
    let count = app.call(count).await;
    assert_eq!(count.status(), StatusCode::OK);
    let count: serde_json::Value = json_body(count).await;
    assert_eq!(count["total"], 2);

    app.db
        .push_sync(&read_core::sync::SyncPayload {
            shelf_items: vec![read_core::sync::ShelfItem {
                id: "item-alpha".into(),
                shelf_id: "shelf-1".into(),
                folder_id: None,
                book_fingerprint: alpha.book.fingerprint.clone(),
                sort_order: 0,
                created_at: now_millis(),
                updated_at: now_millis(),
                deleted_at: None,
            }],
            ..Default::default()
        })
        .unwrap();

    let unassigned = Request::builder()
        .method("GET")
        .uri("/api/v1/books?unassigned=true")
        .body(Body::empty())
        .unwrap();
    let unassigned = app.call(unassigned).await;
    assert_eq!(unassigned.status(), StatusCode::OK);
    let unassigned: Vec<BookSummary> = json_body(unassigned).await;
    assert_eq!(unassigned.len(), 1);
    assert_eq!(unassigned[0].fingerprint, beta.book.fingerprint);

    let unassigned_count = Request::builder()
        .method("GET")
        .uri("/api/v1/books/count?unassigned=true")
        .body(Body::empty())
        .unwrap();
    let unassigned_count = app.call(unassigned_count).await;
    assert_eq!(unassigned_count.status(), StatusCode::OK);
    let unassigned_count: serde_json::Value = json_body(unassigned_count).await;
    assert_eq!(unassigned_count["total"], 1);

    let assigned = Request::builder()
        .method("GET")
        .uri("/api/v1/books?assigned=true")
        .body(Body::empty())
        .unwrap();
    let assigned = app.call(assigned).await;
    assert_eq!(assigned.status(), StatusCode::OK);
    let assigned: Vec<BookSummary> = json_body(assigned).await;
    assert_eq!(assigned.len(), 1);
    assert_eq!(assigned[0].fingerprint, alpha.book.fingerprint);

    let assigned_count = Request::builder()
        .method("GET")
        .uri("/api/v1/books/count?assigned=true")
        .body(Body::empty())
        .unwrap();
    let assigned_count = app.call(assigned_count).await;
    assert_eq!(assigned_count.status(), StatusCode::OK);
    let assigned_count: serde_json::Value = json_body(assigned_count).await;
    assert_eq!(assigned_count["total"], 1);
}

#[tokio::test]
async fn sync_push_accepts_shelf_only_payload() {
    let app = TestApp::new("shelf_only_push");
    let body = serde_json::json!({
        "shelves": [{
            "id": "s1",
            "name": "测试书架",
            "sort_order": 0,
            "updated_at": 1000,
            "deleted_at": null
        }],
        "shelf_folders": [{
            "id": "f1",
            "shelf_id": "s1",
            "parent_folder_id": null,
            "name": "目录",
            "sort_order": 0,
            "updated_at": 1000,
            "deleted_at": null
        }],
        "shelf_items": []
    });
    let push = Request::builder()
        .method("POST")
        .uri("/api/v1/sync/push")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_string()))
        .unwrap();
    assert_eq!(app.call(push).await.status(), StatusCode::OK);

    let pull = Request::builder()
        .method("GET")
        .uri("/api/v1/sync/pull?since=0")
        .body(Body::empty())
        .unwrap();
    let pull = app.call(pull).await;
    assert_eq!(pull.status(), StatusCode::OK);
    let pull: serde_json::Value = json_body(pull).await;
    assert_eq!(pull["shelves"].as_array().unwrap().len(), 1);
    assert_eq!(pull["shelf_folders"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn auth_guard_rejects_missing_token_with_json_error() {
    let app = TestApp::with_token("auth", Some("secret"));

    let unauthenticated = Request::builder()
        .method("GET")
        .uri("/api/v1/books")
        .body(Body::empty())
        .unwrap();
    let response = app.call(unauthenticated).await;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    let body: serde_json::Value = json_body(response).await;
    assert_eq!(body["error"], "未授权：请填写访问令牌");

    // Health checks stay public so NAS/Docker probes keep working.
    let health = Request::builder()
        .method("GET")
        .uri("/api/v1/health")
        .body(Body::empty())
        .unwrap();
    assert_eq!(app.call(health).await.status(), StatusCode::OK);

    let authenticated = Request::builder()
        .method("GET")
        .uri("/api/v1/books")
        .header(header::AUTHORIZATION, "Bearer secret")
        .body(Body::empty())
        .unwrap();
    assert_eq!(app.call(authenticated).await.status(), StatusCode::OK);
}

#[tokio::test]
async fn async_scan_indexes_books_and_reports_status() {
    let app = TestApp::new("async_scan");
    std::fs::write(
        app.dir.join("books").join("scan.txt"),
        "第一章 扫描\n正文内容",
    )
    .unwrap();

    let start = Request::builder()
        .method("POST")
        .uri("/api/v1/books/scan")
        .body(Body::empty())
        .unwrap();
    let start = app.call(start).await;
    assert_eq!(start.status(), StatusCode::ACCEPTED);
    let start: serde_json::Value = json_body(start).await;
    assert_eq!(start["started"], true);

    let mut finished = None;
    for _ in 0..100 {
        let status = Request::builder()
            .method("GET")
            .uri("/api/v1/books/scan/status")
            .body(Body::empty())
            .unwrap();
        let status = app.call(status).await;
        assert_eq!(status.status(), StatusCode::OK);
        let status: serde_json::Value = json_body(status).await;
        if status["running"] == false && status["last_report"].is_object() {
            finished = Some(status);
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }

    let status = finished.expect("scan did not finish in time");
    assert_eq!(status["last_report"]["indexed"], 1);
    assert_eq!(status["last_report"]["failed"], 0);
    assert!(status["started_at"].is_number());
    assert!(status["finished_at"].is_number());
    assert!(status["error"].is_null());
}

#[tokio::test]
async fn chapter_endpoint_returns_structured_content() {
    let app = TestApp::new("chapter");
    let created = app
        .upload(
            "novel.txt",
            "第一章 开始\n正文第一段。\n\n正文第二段。".as_bytes(),
        )
        .await;
    let created: UploadResponse = json_body(created).await;
    let fingerprint = created.book.fingerprint;

    let chapter = Request::builder()
        .method("GET")
        .uri(format!("/api/v1/books/{fingerprint}/chapters/0"))
        .body(Body::empty())
        .unwrap();
    let chapter = app.call(chapter).await;
    assert_eq!(chapter.status(), StatusCode::OK);
    let chapter: serde_json::Value = json_body(chapter).await;
    assert_eq!(chapter["chapter_index"], 0);
    assert!(chapter["title"].as_str().unwrap().contains("第一章"));
    assert!(chapter["blocks"].as_array().unwrap().len() >= 2);

    let missing = Request::builder()
        .method("GET")
        .uri(format!("/api/v1/books/{fingerprint}/chapters/99"))
        .body(Body::empty())
        .unwrap();
    assert_eq!(
        app.call(missing).await.status(),
        StatusCode::UNPROCESSABLE_ENTITY
    );
}

#[tokio::test]
async fn comic_upload_lists_pages_and_serves_page_bytes() {
    use std::io::Write;

    let app = TestApp::new("comic");

    let mut cursor = std::io::Cursor::new(Vec::new());
    {
        let mut zip = zip::ZipWriter::new(&mut cursor);
        let opts = zip::write::SimpleFileOptions::default();
        zip.start_file("10.png", opts).unwrap();
        zip.write_all(b"TEN").unwrap();
        zip.start_file("2.png", opts).unwrap();
        zip.write_all(b"TWO").unwrap();
        zip.finish().unwrap();
    }
    let bytes = cursor.into_inner();

    let uploaded = app.upload("comic.cbz", &bytes).await;
    assert_eq!(uploaded.status(), StatusCode::CREATED);
    let uploaded: UploadResponse = json_body(uploaded).await;
    assert_eq!(uploaded.book.format, BookFormat::Comic);
    assert!(uploaded.book.has_cover);
    let fingerprint = uploaded.book.fingerprint;

    let detail = Request::builder()
        .method("GET")
        .uri(format!("/api/v1/books/{fingerprint}"))
        .body(Body::empty())
        .unwrap();
    let detail = app.call(detail).await;
    assert_eq!(detail.status(), StatusCode::OK);
    let detail: serde_json::Value = json_body(detail).await;
    let chapters = detail["chapters"].as_array().unwrap();
    assert_eq!(chapters.len(), 2);
    assert_eq!(chapters[0]["locator"], "2.png");
    assert_eq!(chapters[0]["title"], "第 1 页");

    let page = Request::builder()
        .method("GET")
        .uri(format!("/api/v1/books/{fingerprint}/pages/1"))
        .body(Body::empty())
        .unwrap();
    let page = app.call(page).await;
    assert_eq!(page.status(), StatusCode::OK);
    assert_eq!(page.headers()[header::CONTENT_TYPE], "image/png");
    let body = to_bytes(page.into_body(), usize::MAX).await.unwrap();
    assert_eq!(&body[..], b"TEN");

    let missing = Request::builder()
        .method("GET")
        .uri(format!("/api/v1/books/{fingerprint}/pages/99"))
        .body(Body::empty())
        .unwrap();
    assert_eq!(app.call(missing).await.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn txt_chapter_rule_settings_preview_and_reparse() {
    let app = TestApp::new("txtrule");

    // 默认规则为空
    let res = app
        .call(Request::builder().uri("/api/v1/settings").body(Body::empty()).unwrap())
        .await;
    assert_eq!(res.status(), StatusCode::OK);
    let settings: SettingsResponse = json_body(res).await;
    assert_eq!(settings.txt_chapter_rule, "");

    let created = app
        .upload(
            "novel.txt",
            "第一章 默认\n正文一\n卷一 风起\n正文二\n卷二 落幕\n正文三".as_bytes(),
        )
        .await;
    let created: UploadResponse = json_body(created).await;
    let fp = created.book.fingerprint.clone();

    let detail_uri = format!("/api/v1/books/{fp}");
    let detail: serde_json::Value = json_body(
        app.call(Request::builder().uri(&detail_uri).body(Body::empty()).unwrap())
            .await,
    )
    .await;
    // 内置启发式只命中“第一章”，不命中“卷一/卷二”
    assert_eq!(detail["chapters"].as_array().unwrap().len(), 1);

    // 非法正则 → 422，且不修改设置
    let bad = Request::builder()
        .method("PUT")
        .uri("/api/v1/settings")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(serde_json::json!({ "txt_chapter_rule": "[" }).to_string()))
        .unwrap();
    assert_eq!(app.call(bad).await.status(), StatusCode::UNPROCESSABLE_ENTITY);

    // 预览规则：命中 2 章，但不写库
    let preview = Request::builder()
        .method("POST")
        .uri("/api/v1/settings/txt-rule/preview")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            serde_json::json!({ "rule": "^卷[一二三四五六七八九十]+", "fingerprint": fp }).to_string(),
        ))
        .unwrap();
    let preview: TxtRulePreviewResponse = json_body(app.call(preview).await).await;
    assert_eq!(preview.total, 2);
    assert_eq!(preview.chapters[0], "卷一 风起");
    let detail: serde_json::Value = json_body(
        app.call(Request::builder().uri(&detail_uri).body(Body::empty()).unwrap())
            .await,
    )
    .await;
    assert_eq!(detail["chapters"].as_array().unwrap().len(), 1);

    // 保存规则 → 重解析所有 TXT，章节列表与章节内容都按新规则
    let put = Request::builder()
        .method("PUT")
        .uri("/api/v1/settings")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            serde_json::json!({ "txt_chapter_rule": "^卷[一二三四五六七八九十]+" }).to_string(),
        ))
        .unwrap();
    let updated: UpdateSettingsResponse = json_body(app.call(put).await).await;
    assert_eq!(updated.reparsed, 1);

    let detail: serde_json::Value = json_body(
        app.call(Request::builder().uri(&detail_uri).body(Body::empty()).unwrap())
            .await,
    )
    .await;
    assert_eq!(detail["chapters"].as_array().unwrap().len(), 2);
    assert_eq!(detail["chapters"][0]["title"], "卷一 风起");

    let chapter: serde_json::Value = json_body(
        app.call(
            Request::builder()
                .uri(format!("/api/v1/books/{fp}/chapters/1"))
                .body(Body::empty())
                .unwrap(),
        )
        .await,
    )
    .await;
    assert_eq!(chapter["title"], "卷二 落幕");
    let text = serde_json::to_string(&chapter["blocks"]).unwrap();
    assert!(text.contains("正文三"));
    assert!(!text.contains("正文二"));

    // 恢复默认规则 → 回到 1 章
    let put = Request::builder()
        .method("PUT")
        .uri("/api/v1/settings")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(serde_json::json!({ "txt_chapter_rule": "" }).to_string()))
        .unwrap();
    let updated: UpdateSettingsResponse = json_body(app.call(put).await).await;
    assert_eq!(updated.reparsed, 1);
    assert_eq!(updated.txt_chapter_rule, "");
}

#[tokio::test]
async fn txt_rule_error_paths_and_upload_follows_saved_rule() {
    let app = TestApp::new("txtrule2");

    // 预览非法规则 → 422（规则校验先于书籍查询）
    let bad_preview = Request::builder()
        .method("POST")
        .uri("/api/v1/settings/txt-rule/preview")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            serde_json::json!({ "rule": "[", "fingerprint": "rf1:none" }).to_string(),
        ))
        .unwrap();
    assert_eq!(app.call(bad_preview).await.status(), StatusCode::UNPROCESSABLE_ENTITY);

    // 预览不存在的书籍 → 404
    let missing = Request::builder()
        .method("POST")
        .uri("/api/v1/settings/txt-rule/preview")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            serde_json::json!({ "rule": "", "fingerprint": "rf1:none" }).to_string(),
        ))
        .unwrap();
    assert_eq!(app.call(missing).await.status(), StatusCode::NOT_FOUND);

    // 保存自定义规则后，新上传的 TXT 也按该规则解析（上传路径覆盖）
    let put = Request::builder()
        .method("PUT")
        .uri("/api/v1/settings")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            serde_json::json!({ "txt_chapter_rule": "^第[0-9]+章" }).to_string(),
        ))
        .unwrap();
    assert_eq!(app.call(put).await.status(), StatusCode::OK);

    let created = app
        .upload(
            "novel2.txt",
            "前言\n开头\n第1章 起\n内容一\n第2章 终\n内容二\n第10章 番外\n内容三".as_bytes(),
        )
        .await;
    assert_eq!(created.status(), StatusCode::CREATED);
    let created: UploadResponse = json_body(created).await;
    let fp = created.book.fingerprint.clone();

    let detail: serde_json::Value = json_body(
        app.call(
            Request::builder()
                .uri(format!("/api/v1/books/{fp}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await,
    )
    .await;
    let chapters = detail["chapters"].as_array().unwrap();
    // 内置规则会把“前言”识别为章节；自定义规则替换后只命中三个数字章节
    assert_eq!(chapters.len(), 3);
    assert_eq!(chapters[0]["title"], "第1章 起");
    assert_eq!(chapters[2]["title"], "第10章 番外");

    // 设置可读回
    let settings: SettingsResponse = json_body(
        app.call(Request::builder().uri("/api/v1/settings").body(Body::empty()).unwrap())
            .await,
    )
    .await;
    assert_eq!(settings.txt_chapter_rule, "^第[0-9]+章");

    // 上传后的章节内容与自定义规则一致：第1章不包含“前言”之前的正文
    let chapter: serde_json::Value = json_body(
        app.call(
            Request::builder()
                .uri(format!("/api/v1/books/{fp}/chapters/0"))
                .body(Body::empty())
                .unwrap(),
        )
        .await,
    )
    .await;
    assert_eq!(chapter["title"], "第1章 起");
    let text = serde_json::to_string(&chapter["blocks"]).unwrap();
    assert!(text.contains("内容一"));
    assert!(!text.contains("前言"));
}
