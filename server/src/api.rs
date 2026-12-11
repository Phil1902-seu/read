use std::path::{Path as FsPath, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Mutex};

use axum::body::{Body, Bytes};
use axum::extract::{DefaultBodyLimit, Multipart, Path, Query, Request, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use read_core::model::BookFormat;
use read_core::parser::comic::read_comic_page;
use read_core::parser::txt::{detect_txt_chapters_with_rule, validate_txt_rule, DEFAULT_TXT_CHAPTER_RULE};
use read_core::parser::{parse_book_file_with_rule, read_book_chapter_with_rule};
use serde::{Deserialize, Serialize};
use tower::ServiceExt;
use tower_http::cors::CorsLayer;
use tower_http::services::ServeFile;
use tower_http::trace::{DefaultMakeSpan, DefaultOnResponse, TraceLayer};
use tracing::Level;

use crate::db::{
    BookQuery, BookSort, BookSourceFilter, BookSourceKind, BookSummary, BookUpdatePatch, Database,
    DeleteOutcome, ShelfAssignment,
};
use crate::scanner::{now_millis, scan_libraries_tracked, ScanProgress, ScanReport};

mod sync_api;

use sync_api::{pull_sync, push_sync};

const WEB_INDEX_HTML: &str = include_str!("../web/index.html");
const WEB_STYLES_CSS: &str = include_str!("../web/styles.css");
const WEB_APP_JS: &str = include_str!("../web/app.js");

pub const MAX_UPLOAD_BYTES: usize = 512 * 1024 * 1024;
pub const MAX_COVER_BYTES: usize = 32 * 1024 * 1024;

/// Shared status of the background library scan.
pub struct ScanState {
    running: AtomicBool,
    started_at: AtomicI64,
    finished_at: AtomicI64,
    progress: ScanProgress,
    last_report: Mutex<Option<ScanReport>>,
    error: Mutex<Option<String>>,
}

impl Default for ScanState {
    fn default() -> Self {
        Self {
            running: AtomicBool::new(false),
            started_at: AtomicI64::new(0),
            finished_at: AtomicI64::new(0),
            progress: ScanProgress::default(),
            last_report: Mutex::new(None),
            error: Mutex::new(None),
        }
    }
}

impl ScanState {
    /// Claims the scan slot; returns `false` when a scan is already running.
    fn begin(&self) -> bool {
        if self
            .running
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return false;
        }
        self.progress.reset();
        self.started_at.store(now_millis(), Ordering::SeqCst);
        self.finished_at.store(0, Ordering::SeqCst);
        *self.last_report.lock().unwrap() = None;
        *self.error.lock().unwrap() = None;
        true
    }

    fn finish(&self, result: Result<ScanReport, String>) {
        match result {
            Ok(report) => *self.last_report.lock().unwrap() = Some(report),
            Err(err) => *self.error.lock().unwrap() = Some(err),
        }
        self.finished_at.store(now_millis(), Ordering::SeqCst);
        self.running.store(false, Ordering::SeqCst);
    }

    fn status(&self) -> ScanStatusResponse {
        let started_at = timestamp(self.started_at.load(Ordering::SeqCst));
        let finished_at = timestamp(self.finished_at.load(Ordering::SeqCst));
        ScanStatusResponse {
            running: self.running.load(Ordering::SeqCst),
            started_at,
            finished_at,
            progress: self.progress.snapshot(),
            last_report: self.last_report.lock().unwrap().clone(),
            error: self.error.lock().unwrap().clone(),
        }
    }
}

fn timestamp(value: i64) -> Option<i64> {
    (value > 0).then_some(value)
}

#[derive(Clone)]
pub struct AppState {
    pub db: Database,
    pub books_dir: PathBuf,
    pub uploads_dir: PathBuf,
    pub covers_dir: PathBuf,
    pub auth_token: Option<String>,
    pub scan: Arc<ScanState>,
}

pub fn build_router(state: Arc<AppState>) -> Router {
    let api = Router::new()
        .route("/health", get(health))
        .route("/books", get(list_books))
        .route("/books/count", get(count_books))
        .route("/books/scan", post(trigger_scan))
        .route("/books/scan/status", get(scan_status))
        .route(
            "/books/upload",
            post(upload_book).layer(DefaultBodyLimit::max(MAX_UPLOAD_BYTES)),
        )
        .route("/excluded", get(list_excluded))
        .route("/books/excluded", get(list_excluded))
        .route(
            "/books/:fingerprint",
            get(get_book).patch(patch_book).delete(delete_book),
        )
        .route("/books/:fingerprint/file", get(download_book))
        .route(
            "/books/:fingerprint/chapters/:index",
            get(get_chapter),
        )
        .route(
            "/books/:fingerprint/pages/:index",
            get(get_comic_page),
        )
        .route(
            "/books/:fingerprint/cover",
            get(get_cover)
                .put(put_cover)
                .layer(DefaultBodyLimit::max(MAX_COVER_BYTES)),
        )
        .route("/books/:fingerprint/restore", post(restore_book))
        .route("/settings", get(get_settings).put(update_settings))
        .route("/settings/txt-rule/preview", post(preview_txt_rule))
        .route("/stats", get(get_stats))
        .route("/sync/pull", get(pull_sync))
        .route("/sync/push", post(push_sync))
        .layer(middleware::from_fn_with_state(state.clone(), auth_guard));

    Router::new()
        .route("/", get(web_ui))
        .route("/assets/styles.css", get(web_styles))
        .route("/assets/app.js", get(web_app))
        .nest("/api/v1", api)
        .layer(
            TraceLayer::new_for_http()
                .make_span_with(DefaultMakeSpan::new().level(Level::INFO))
                .on_response(DefaultOnResponse::new().level(Level::INFO)),
        )
        .layer(CorsLayer::permissive())
        .with_state(state)
}

async fn auth_guard(
    State(state): State<Arc<AppState>>,
    req: Request,
    next: Next,
) -> Result<Response, Response> {
    if req.uri().path().ends_with("/health") {
        return Ok(next.run(req).await);
    }
    let Some(expected) = state.auth_token.as_deref() else {
        return Ok(next.run(req).await);
    };
    let provided = req
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "));

    if provided == Some(expected) {
        Ok(next.run(req).await)
    } else {
        Err((
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "未授权：请填写访问令牌" })),
        )
            .into_response())
    }
}

async fn web_ui() -> Html<&'static str> {
    Html(WEB_INDEX_HTML)
}

async fn web_styles() -> Response {
    static_asset("text/css; charset=utf-8", WEB_STYLES_CSS)
}

async fn web_app() -> Response {
    static_asset("text/javascript; charset=utf-8", WEB_APP_JS)
}

fn static_asset(content_type: &'static str, body: &'static str) -> Response {
    let mut res = Response::new(Body::from(body));
    res.headers_mut()
        .insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type));
    res
}

#[derive(Serialize)]
struct HealthResponse {
    status: &'static str,
    version: &'static str,
    auth_required: bool,
}

async fn health(State(state): State<Arc<AppState>>) -> Json<HealthResponse> {
    Json(HealthResponse {
        status: "ok",
        version: env!("CARGO_PKG_VERSION"),
        auth_required: state.auth_token.is_some(),
    })
}

#[derive(Deserialize)]
struct ListBooksQuery {
    q: Option<String>,
    format: Option<String>,
    source: Option<String>,
    sort: Option<String>,
    order: Option<String>,
    unassigned: Option<bool>,
    assigned: Option<bool>,
    limit: Option<usize>,
    offset: Option<usize>,
}

impl ListBooksQuery {
    fn to_book_query(&self) -> BookQuery {
        let format = self.format.as_deref().and_then(BookFormat::from_extension);
        let source = match self.source.as_deref() {
            Some("upload") => BookSourceFilter::Upload,
            Some("books_ro") | Some("ro") => BookSourceFilter::BooksRo,
            _ => BookSourceFilter::All,
        };
        let sort = match self.sort.as_deref() {
            Some("title") => BookSort::Title,
            Some("author") => BookSort::Author,
            Some("size") => BookSort::Size,
            _ => BookSort::Recent,
        };
        let descending = match self.order.as_deref() {
            Some("asc") => false,
            Some("desc") => true,
            _ => !matches!(sort, BookSort::Title | BookSort::Author),
        };

        let shelf = if self.unassigned.unwrap_or(false) {
            ShelfAssignment::Unassigned
        } else if self.assigned.unwrap_or(false) {
            ShelfAssignment::Assigned
        } else {
            ShelfAssignment::All
        };

        BookQuery {
            text: self.q.clone(),
            format,
            source,
            shelf,
            sort,
            descending,
            limit: self.limit.unwrap_or(50).clamp(1, 500),
            offset: self.offset.unwrap_or(0),
        }
    }
}

async fn list_books(
    State(state): State<Arc<AppState>>,
    Query(params): Query<ListBooksQuery>,
) -> Result<impl IntoResponse, StatusCode> {
    let db = state.db.clone();
    let query = params.to_book_query();

    let books = tokio::task::spawn_blocking(move || db.query_books(&query))
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    Ok(Json(books))
}

#[derive(Serialize)]
struct BookCountResponse {
    total: usize,
}

async fn count_books(
    State(state): State<Arc<AppState>>,
    Query(params): Query<ListBooksQuery>,
) -> Result<impl IntoResponse, StatusCode> {
    let db = state.db.clone();
    let query = params.to_book_query();

    let total = tokio::task::spawn_blocking(move || db.count_books(&query))
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    Ok(Json(BookCountResponse { total }))
}

#[derive(Serialize)]
struct ScanStartResponse {
    started: bool,
    running: bool,
}

#[derive(Serialize)]
struct ScanStatusResponse {
    running: bool,
    started_at: Option<i64>,
    finished_at: Option<i64>,
    progress: ScanReport,
    last_report: Option<ScanReport>,
    error: Option<String>,
}

async fn trigger_scan(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    if !state.scan.begin() {
        return (
            StatusCode::ACCEPTED,
            Json(ScanStartResponse {
                started: false,
                running: true,
            }),
        );
    }

    let scan_state = state.clone();
    tokio::spawn(async move {
        let worker = scan_state.clone();
        let join = tokio::task::spawn_blocking(move || {
            scan_libraries_tracked(
                &worker.books_dir,
                &worker.uploads_dir,
                &worker.covers_dir,
                &worker.db,
                &worker.scan.progress,
            )
        })
        .await;

        match join {
            Ok(report) => scan_state.scan.finish(Ok(report)),
            Err(err) => scan_state
                .scan
                .finish(Err(format!("扫描线程异常终止：{err}"))),
        }
    });

    (
        StatusCode::ACCEPTED,
        Json(ScanStartResponse {
            started: true,
            running: true,
        }),
    )
}

async fn scan_status(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    Json(state.scan.status())
}

async fn get_book(
    State(state): State<Arc<AppState>>,
    Path(fingerprint): Path<String>,
) -> Result<impl IntoResponse, StatusCode> {
    let db = state.db.clone();
    let book = tokio::task::spawn_blocking(move || db.get_book(&fingerprint))
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    match book {
        Some(b) => Ok(Json(b)),
        None => Err(StatusCode::NOT_FOUND),
    }
}

async fn download_book(
    State(state): State<Arc<AppState>>,
    Path(fingerprint): Path<String>,
    req: Request<Body>,
) -> Result<Response, StatusCode> {
    let db = state.db.clone();
    let book = tokio::task::spawn_blocking(move || db.get_book(&fingerprint))
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .ok_or(StatusCode::NOT_FOUND)?;

    let file_path = PathBuf::from(&book.summary.file_path);
    if !file_path.exists() {
        return Err(StatusCode::NOT_FOUND);
    }

    let service = ServeFile::new(file_path);
    service
        .oneshot(req)
        .await
        .map(|res| res.into_response())
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
}

async fn get_chapter(
    State(state): State<Arc<AppState>>,
    Path((fingerprint, index)): Path<(String, usize)>,
) -> Result<impl IntoResponse, StatusCode> {
    let db = state.db.clone();
    let book = tokio::task::spawn_blocking(move || db.get_book(&fingerprint))
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .ok_or(StatusCode::NOT_FOUND)?;

    let file_path = PathBuf::from(&book.summary.file_path);
    if !file_path.exists() {
        return Err(StatusCode::NOT_FOUND);
    }

    let chapter = {
        let db = state.db.clone();
        let is_txt = book.summary.format == BookFormat::Txt;
        tokio::task::spawn_blocking(move || {
            let rule = if is_txt {
                db.get_setting("txt_chapter_rule").ok().flatten()
            } else {
                None
            };
            read_book_chapter_with_rule(&file_path, index, rule.as_deref())
        })
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
    };

    match chapter {
        Ok(chapter) => Ok(Json(chapter)),
        Err(_) => Err(StatusCode::UNPROCESSABLE_ENTITY),
    }
}

#[derive(Serialize, Deserialize)]
struct SettingsResponse {
    txt_chapter_rule: String,
    default_txt_chapter_rule: String,
}

#[derive(Deserialize)]
struct UpdateSettingsRequest {
    txt_chapter_rule: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct UpdateSettingsResponse {
    txt_chapter_rule: String,
    reparsed: usize,
}

#[derive(Deserialize)]
struct TxtRulePreviewRequest {
    rule: Option<String>,
    fingerprint: String,
}

#[derive(Serialize, Deserialize)]
struct TxtRulePreviewResponse {
    total: usize,
    chapters: Vec<String>,
}

fn api_error(status: StatusCode, message: impl Into<String>) -> Response {
    (
        status,
        Json(serde_json::json!({ "error": message.into() })),
    )
        .into_response()
}

async fn get_settings(State(state): State<Arc<AppState>>) -> Result<Json<SettingsResponse>, StatusCode> {
    let db = state.db.clone();
    let rule = tokio::task::spawn_blocking(move || db.get_setting("txt_chapter_rule"))
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .unwrap_or_default();
    Ok(Json(SettingsResponse {
        txt_chapter_rule: rule,
        default_txt_chapter_rule: DEFAULT_TXT_CHAPTER_RULE.to_string(),
    }))
}

/// Saves the custom TXT chapter rule, then re-parses every TXT book so stored
/// chapter lists match subsequent chapter reads.
async fn update_settings(
    State(state): State<Arc<AppState>>,
    Json(req): Json<UpdateSettingsRequest>,
) -> Result<Json<UpdateSettingsResponse>, Response> {
    let rule = req.txt_chapter_rule.unwrap_or_default().trim().to_string();
    if let Err(err) = validate_txt_rule(&rule) {
        return Err(api_error(StatusCode::UNPROCESSABLE_ENTITY, err.to_string()));
    }

    let db = state.db.clone();
    let rule_for_task = rule.clone();
    let reparsed = tokio::task::spawn_blocking(move || -> Result<usize, Response> {
        db.set_setting("txt_chapter_rule", &rule_for_task)
            .map_err(|_| api_error(StatusCode::INTERNAL_SERVER_ERROR, "保存设置失败"))?;

        let rule_opt = if rule_for_task.is_empty() {
            None
        } else {
            Some(rule_for_task.as_str())
        };
        let files = db
            .txt_book_files()
            .map_err(|_| api_error(StatusCode::INTERNAL_SERVER_ERROR, "读取书库失败"))?;
        let mut reparsed = 0;
        for (file_path, source_str) in files {
            let path = PathBuf::from(&file_path);
            if !path.exists() {
                continue;
            }
            let Ok(parsed) = parse_book_file_with_rule(&path, rule_opt) else {
                continue;
            };
            let kind = if source_str == "upload" {
                BookSourceKind::Upload
            } else {
                BookSourceKind::BooksRo
            };
            if db
                .upsert_book(&parsed.metadata, &file_path, None, kind, now_millis())
                .is_ok()
            {
                reparsed += 1;
            }
        }
        Ok(reparsed)
    })
    .await
    .map_err(|_| api_error(StatusCode::INTERNAL_SERVER_ERROR, "设置任务失败"))??;

    Ok(Json(UpdateSettingsResponse {
        txt_chapter_rule: rule,
        reparsed,
    }))
}

/// Dry-run a TXT chapter rule against one book without touching stored data.
async fn preview_txt_rule(
    State(state): State<Arc<AppState>>,
    Json(req): Json<TxtRulePreviewRequest>,
) -> Result<Json<TxtRulePreviewResponse>, Response> {
    let rule = req.rule.unwrap_or_default().trim().to_string();
    if let Err(err) = validate_txt_rule(&rule) {
        return Err(api_error(StatusCode::UNPROCESSABLE_ENTITY, err.to_string()));
    }

    let db = state.db.clone();
    let book = tokio::task::spawn_blocking(move || db.get_book(&req.fingerprint))
        .await
        .map_err(|_| api_error(StatusCode::INTERNAL_SERVER_ERROR, "查询书籍失败"))?
        .map_err(|_| api_error(StatusCode::INTERNAL_SERVER_ERROR, "查询书籍失败"))?
        .ok_or_else(|| api_error(StatusCode::NOT_FOUND, "书籍不存在"))?;

    if book.summary.format != BookFormat::Txt {
        return Err(api_error(StatusCode::BAD_REQUEST, "仅支持 TXT 书籍"));
    }
    let file_path = PathBuf::from(&book.summary.file_path);
    if !file_path.exists() {
        return Err(api_error(StatusCode::NOT_FOUND, "书籍文件不存在"));
    }

    let chapters = tokio::task::spawn_blocking(move || -> Result<Vec<String>, Response> {
        let raw = std::fs::read(&file_path)
            .map_err(|_| api_error(StatusCode::INTERNAL_SERVER_ERROR, "读取文件失败"))?;
        let text = read_core::parser::txt::decode_txt_bytes(&raw);
        let rule_opt = if rule.is_empty() { None } else { Some(rule.as_str()) };
        let chapters = detect_txt_chapters_with_rule(&text, rule_opt)
            .map_err(|e| api_error(StatusCode::UNPROCESSABLE_ENTITY, e.to_string()))?;
        Ok(chapters.into_iter().map(|c| c.title).collect())
    })
    .await
    .map_err(|_| api_error(StatusCode::INTERNAL_SERVER_ERROR, "预览任务失败"))??;

    let total = chapters.len();
    Ok(Json(TxtRulePreviewResponse {
        total,
        chapters: chapters.into_iter().take(30).collect(),
    }))
}

async fn get_comic_page(
    State(state): State<Arc<AppState>>,
    Path((fingerprint, index)): Path<(String, usize)>,
) -> Result<Response, StatusCode> {
    let db = state.db.clone();
    let book = tokio::task::spawn_blocking(move || db.get_book(&fingerprint))
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .ok_or(StatusCode::NOT_FOUND)?;

    if book.summary.format != BookFormat::Comic {
        return Err(StatusCode::NOT_FOUND);
    }

    let file_path = PathBuf::from(&book.summary.file_path);
    if !file_path.exists() {
        return Err(StatusCode::NOT_FOUND);
    }

    let (bytes, mime) = tokio::task::spawn_blocking(move || read_comic_page(&file_path, index))
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .map_err(|_| StatusCode::NOT_FOUND)?;

    let mut res = Response::new(Body::from(bytes));
    if let Ok(value) = HeaderValue::from_str(&mime) {
        res.headers_mut().insert(header::CONTENT_TYPE, value);
    }
    Ok(res)
}

async fn get_cover(
    State(state): State<Arc<AppState>>,
    Path(fingerprint): Path<String>,
) -> Result<Response, StatusCode> {
    let cover_path = state.covers_dir.join(&fingerprint);
    if !cover_path.exists() {
        return Err(StatusCode::NOT_FOUND);
    }

    let db = state.db.clone();
    let mime = tokio::task::spawn_blocking(move || db.get_cover_mime(&fingerprint))
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .unwrap_or_else(|| "image/jpeg".to_string());

    let bytes = std::fs::read(cover_path).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let mut res = Response::new(Body::from(bytes));
    if let Ok(val) = HeaderValue::from_str(&mime) {
        res.headers_mut().insert(header::CONTENT_TYPE, val);
    }
    Ok(res)
}

#[derive(Serialize, Deserialize)]
struct UploadResponse {
    book: BookSummary,
    deduplicated: bool,
}

fn sanitized_upload_name(file_name: &str) -> Result<(String, String), StatusCode> {
    if file_name.is_empty()
        || file_name.contains('\0')
        || file_name.contains('/')
        || file_name.contains('\\')
        || file_name.contains("..")
    {
        return Err(StatusCode::BAD_REQUEST);
    }
    let Some(ext) = FsPath::new(file_name)
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.to_ascii_lowercase())
    else {
        return Err(StatusCode::BAD_REQUEST);
    };
    if BookFormat::from_extension(&ext).is_none() {
        return Err(StatusCode::BAD_REQUEST);
    }
    let stem = FsPath::new(file_name)
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if stem.is_empty() {
        return Err(StatusCode::BAD_REQUEST);
    }
    Ok((stem, ext))
}

fn safe_cover_key(fingerprint: &str) -> String {
    fingerprint.replace(':', "_")
}

async fn upload_book(
    State(state): State<Arc<AppState>>,
    mut multipart: Multipart,
) -> Result<Response, StatusCode> {
    let mut file_name: Option<String> = None;
    let mut data: Option<Bytes> = None;

    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|_| StatusCode::BAD_REQUEST)?
    {
        if field.name() != Some("file") {
            continue;
        }
        file_name = Some(field.file_name().unwrap_or("").to_string());
        data = Some(
            field
                .bytes()
                .await
                .map_err(|_| StatusCode::PAYLOAD_TOO_LARGE)?,
        );
        break;
    }

    let file_name = file_name.ok_or(StatusCode::BAD_REQUEST)?;
    let data = data.ok_or(StatusCode::BAD_REQUEST)?;
    let (stem, ext) = sanitized_upload_name(&file_name)?;

    let uploads_dir = state.uploads_dir.clone();
    std::fs::create_dir_all(&uploads_dir).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let temp_stem = format!(".upload-{}", now_millis());
    let temp_path = uploads_dir.join(format!("{temp_stem}.{ext}"));

    let temp_for_parse = temp_path.clone();
    let txt_rule = state
        .db
        .get_setting("txt_chapter_rule")
        .ok()
        .flatten()
        .filter(|r| !r.trim().is_empty());
    let parsed = tokio::task::spawn_blocking(move || {
        std::fs::write(&temp_for_parse, &data)?;
        parse_book_file_with_rule(&temp_for_parse, txt_rule.as_deref())
    })
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
    .map_err(|err| {
        let _ = std::fs::remove_file(&temp_path);
        match err {
            read_core::CoreError::Io(_) => StatusCode::INTERNAL_SERVER_ERROR,
            _ => StatusCode::BAD_REQUEST,
        }
    })?;

    // TXT/EPUB without metadata falls back to the file stem; use the original
    // upload name instead of the temporary ".upload-<ts>" name.
    let mut parsed = parsed;
    if parsed.metadata.title == temp_stem {
        parsed.metadata.title = stem.clone();
    }

    let fingerprint = parsed.metadata.fingerprint.clone();
    let covers_dir = state.covers_dir.clone();
    let db = state.db.clone();
    std::fs::create_dir_all(&covers_dir).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let result = tokio::task::spawn_blocking({
        let fingerprint = fingerprint.clone();
        let uploads_dir = uploads_dir.clone();
        move || -> Result<UploadResponse, StatusCode> {
            if let Some(existing) = db
                .get_book(&fingerprint)
                .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
            {
                let _ = std::fs::remove_file(&temp_path);
                return Ok(UploadResponse {
                    book: existing.summary,
                    deduplicated: true,
                });
            }

            let final_path = uploads_dir.join(format!("{}.{ext}", safe_cover_key(&fingerprint)));
            std::fs::rename(&temp_path, &final_path)
                .or_else(|_| std::fs::copy(&temp_path, &final_path).map(|_| ()))
                .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
            let _ = std::fs::remove_file(&temp_path);

            let mut cover_mime = None;
            if let Some((bytes, mime)) = parsed.cover_bytes.clone() {
                let cover_path = covers_dir.join(&fingerprint);
                if std::fs::write(cover_path, bytes).is_ok() {
                    cover_mime = Some(mime);
                }
            }

            let path_str = final_path.to_string_lossy().into_owned();
            db.upsert_book(
                &parsed.metadata,
                &path_str,
                cover_mime.as_deref(),
                BookSourceKind::Upload,
                now_millis(),
            )
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

            let book = db
                .get_book(&fingerprint)
                .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
                .ok_or(StatusCode::INTERNAL_SERVER_ERROR)?
                .summary;

            Ok(UploadResponse {
                book,
                deduplicated: false,
            })
        }
    })
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    match result {
        Ok(response) => {
            let status = if response.deduplicated {
                StatusCode::OK
            } else {
                StatusCode::CREATED
            };
            Ok((status, Json(response)).into_response())
        }
        Err(status) => Err(status),
    }
}

async fn patch_book(
    State(state): State<Arc<AppState>>,
    Path(fingerprint): Path<String>,
    Json(patch): Json<BookUpdatePatch>,
) -> Result<impl IntoResponse, StatusCode> {
    let db = state.db.clone();
    let updated = tokio::task::spawn_blocking(move || db.update_book_metadata(&fingerprint, &patch))
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    match updated {
        Some(summary) => Ok(Json(summary)),
        None => Err(StatusCode::NOT_FOUND),
    }
}

async fn put_cover(
    State(state): State<Arc<AppState>>,
    Path(fingerprint): Path<String>,
    headers: axum::http::HeaderMap,
    body: Bytes,
) -> Result<impl IntoResponse, StatusCode> {
    let mime = headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .map(str::to_string)
        .ok_or(StatusCode::UNSUPPORTED_MEDIA_TYPE)?;
    if !mime.starts_with("image/") {
        return Err(StatusCode::UNSUPPORTED_MEDIA_TYPE);
    }
    if body.is_empty() {
        return Err(StatusCode::BAD_REQUEST);
    }

    let db = state.db.clone();
    let fingerprint_check = fingerprint.clone();
    let exists = tokio::task::spawn_blocking(move || db.get_book(&fingerprint_check))
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .is_some();
    if !exists {
        return Err(StatusCode::NOT_FOUND);
    }

    let cover_path = state.covers_dir.join(&fingerprint);
    std::fs::create_dir_all(&state.covers_dir).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    std::fs::write(cover_path, body).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let fingerprint = fingerprint.clone();
    let db = state.db.clone();
    let mime = mime.clone();
    tokio::task::spawn_blocking(move || db.update_book_cover(&fingerprint, &mime))
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    Ok(StatusCode::OK)
}

#[derive(Deserialize)]
struct DeleteBookQuery {
    delete_file: Option<bool>,
}

async fn delete_book(
    State(state): State<Arc<AppState>>,
    Path(fingerprint): Path<String>,
    Query(query): Query<DeleteBookQuery>,
) -> Result<impl IntoResponse, StatusCode> {
    let db = state.db.clone();
    let covers_dir = state.covers_dir.clone();
    let delete_file = query.delete_file.unwrap_or(false);

    let outcome = tokio::task::spawn_blocking(move || {
        let outcome = db.delete_book(&fingerprint, delete_file)?;
        if !matches!(outcome, DeleteOutcome::NotFound) {
            let _ = std::fs::remove_file(covers_dir.join(&fingerprint));
        }
        Ok::<_, rusqlite::Error>(outcome)
    })
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    match outcome {
        DeleteOutcome::NotFound => Err(StatusCode::NOT_FOUND),
        DeleteOutcome::ExcludedFromRo => Ok(Json(serde_json::json!({
            "deleted": true,
            "source_kind": "books_ro",
            "excluded": true,
        }))),
        DeleteOutcome::DeletedUpload { removed_file } => Ok(Json(serde_json::json!({
            "deleted": true,
            "source_kind": "upload",
            "removed_file": removed_file,
        }))),
    }
}

async fn restore_book(
    State(state): State<Arc<AppState>>,
    Path(fingerprint): Path<String>,
) -> Result<impl IntoResponse, StatusCode> {
    let db = state.db.clone();
    let restored = tokio::task::spawn_blocking(move || db.restore_excluded_book(&fingerprint))
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    if restored {
        Ok(Json(serde_json::json!({ "restored": true })))
    } else {
        Err(StatusCode::NOT_FOUND)
    }
}

async fn list_excluded(State(state): State<Arc<AppState>>) -> Result<impl IntoResponse, StatusCode> {
    let db = state.db.clone();
    let excluded = tokio::task::spawn_blocking(move || db.list_excluded_books())
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Json(excluded))
}

#[derive(Deserialize)]
struct StatsQuery {
    days: Option<u32>,
}

async fn get_stats(
    State(state): State<Arc<AppState>>,
    Query(query): Query<StatsQuery>,
) -> Result<impl IntoResponse, StatusCode> {
    let db = state.db.clone();
    let days = query.days.unwrap_or(30).clamp(1, 365);
    let stats = tokio::task::spawn_blocking(move || db.get_stats(days))
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Json(stats))
}

#[cfg(test)]
mod tests;
