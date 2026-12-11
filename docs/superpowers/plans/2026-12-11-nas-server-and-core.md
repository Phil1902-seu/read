# Read NAS 服务端与共享核心实施计划（Plan 1）

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 完成 `read-core`（结构化正文管线、正文净化替换、全书全文搜索、虚拟书架与阅读时长同步模型）与 `read-server`（飞牛 NAS 网页上传、封面/简介编辑、虚拟书架管理、阅读统计与双向同步接口），并同步清理过时文档，交付可通过 Docker Compose 部署的完整 NAS 端与共享核心。

**Architecture:** `read-core` 作为纯 Rust 库承载书籍指纹、EPUB/TXT 结构化内容块解析、正则净化替换、全文检索及虚拟书架/阅读会话的冲突合并；`read-server` 作为同一 Cargo Workspace 成员直接复用 `read-core`，通过 Axum + SQLite（WAL）提供 REST API 与内嵌 Web 管理台，并严格保持 `/books` 只读与 `/data/uploads` 可写隔离。本计划完成后，Android 客户端（UniFFI + Jetpack Compose 阅读器）将作为独立子系统计划（Plan 2）推进。

**Tech Stack:** Rust (Workspace), `read-core` (`sha2`, `zip`, `quick-xml`, `encoding_rs`, `regex`, `serde`, `thiserror`), `read-server` (`axum` + `multipart`, `tokio`, `tower-http`, `rusqlite` bundled, `walkdir`, `tracing`), Docker Compose (fnOS).

**Spec:** [2026-12-11-read-system-design.md](file:///home/phil/Work/read/docs/superpowers/specs/2026-12-11-read-system-design.md)

## Global Constraints

- `read-core` 必须保持纯 Rust、零 C/C++ 原生库依赖，确保可交叉编译至 Android (`aarch64-linux-android`) 与未来鸿蒙 (`aarch64-unknown-linux-ohos`)。
- 禁止引入 SMB / WebDAV 客户端或服务端拉取逻辑，所有 NAS 资源管理与同步统一走 `read-server` `/api/v1`。
- 飞牛 NAS 挂载卷 `/books` 必须保持 `:ro` 只读；网页上传书籍统一写入 `/data/uploads/`。
- 所有书籍以 `rf1:<file_size_decimal>:<sha256_hex_lowercase>` 为唯一主键；同步实体使用客户端 UUID + UTC 毫秒时间戳 `updated_at` + 软删除 `deleted_at`。
- 服务端默认单用户模式，通过可选环境变量 `READ_AUTH_TOKEN` 进行 Bearer Token 鉴权；禁止使用硬编码密钥或绕过 `/health` 之外的鉴权中间件。
- Android 端（`android/`）与 HarmonyOS 端（`harmony/`）代码不在本计划实施范围内（另起 Plan 2）。

## Review Focus

1. **网页上传非法文件与路径穿越防护**：上传非 `.epub`/`.txt` 文件或包含 `../` 的文件名时，接口必须返回 `400 Bad Request` 且绝不写到 `/data/uploads` 之外；重复上传同一 `rf1` 书籍时去重返回已有书籍信息而非覆盖损坏（Task 5 测试覆盖）。
2. **双端并发移动远程文件夹成环（Cycle Breaking）**：并发将文件夹 A 移至 B 下、同时将 B 移至 A 下时，合并函数必须按最新 `updated_at` 胜出并自动打断成环引用（回退 `parent_folder_id = None`），禁止死循环（Task 3 测试覆盖）。
3. **开关正文净化替换规则后锚点稳定**：在开启和关闭一条删除或缩短前置广告文本的 `ReplaceRule` 时，通过 `source_offset` 定位目标正文块依然命中同一段原文（Task 2 测试覆盖）。
4. **只读区 `/books` 删除后重扫防复现与手动恢复**：对 `/books` 内书籍调用删除接口写入 `excluded_books` 后，再次执行扫描不得重新入库，调用 `/restore` 后恢复可扫描入库（Task 4、Task 5 测试覆盖）。
5. **纯本地书阅读会话统计隐私隔离与幂等**：`reading_sessions` 上报 `is_local_only = true` 且 `book_fingerprint = None` 时，必须计入每日与总阅读时长且不出现在按书统计列表；重复推送同一 `id` 不重复累加（Task 4、Task 5 测试覆盖）。

---

### Task 1: `read-core` 结构化正文管线（TXT & EPUB -> `ChapterDocument`）

**Files:**
- Modify: `core/src/model.rs`
- Create: `core/src/parser/content.rs`
- Modify: `core/src/parser/epub.rs`
- Modify: `core/src/parser/txt.rs`
- Modify: `core/src/parser/mod.rs`

**Interfaces:**
- Consumes: `core/src/parser/txt.rs` (`decode_txt_bytes`, `detect_txt_chapters`), `core/src/parser/epub.rs` (`parse_epub`)
- Produces:
  - `model::InlineRun` (`Text(String)`, `Bold(String)`, `Italic(String)`, `Link { text: String, href: String }`)
  - `model::ContentBlock` (`Heading { level: u8, text: String, source_offset: u64 }`, `Paragraph { runs: Vec<InlineRun>, source_offset: u64 }`, `Image { resource_path: String, alt: Option<String>, source_offset: u64 }`, `Separator { source_offset: u64 }`)
  - `model::ChapterDocument` (`chapter_index: usize`, `title: String`, `blocks: Vec<ContentBlock>`)
  - `parser::content::parse_txt_chapter(text: &str, chapters: &[ChapterInfo], chapter_index: usize) -> Result<ChapterDocument>`
  - `parser::content::parse_epub_chapter_xhtml(xhtml: &str, spine_dir: &str, chapter_index: usize, title: &str) -> Result<ChapterDocument>`
  - `parser::read_book_chapter(path: &Path, chapter_index: usize) -> Result<ChapterDocument>`

- [ ] **Step 1: Write failing tests for `parse_txt_chapter` and `parse_epub_chapter_xhtml`**

In `core/src/parser/content.rs` (`#[cfg(test)] mod tests`):
```rust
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
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test --manifest-path /home/phil/Work/read/Cargo.toml -p read-core content`
Expected: FAIL with module `content` not found.

- [ ] **Step 3: Define `InlineRun`, `ContentBlock`, `ChapterDocument` in `core/src/model.rs` and implement `core/src/parser/content.rs`**

1. Add `InlineRun`, `ContentBlock`, and `ChapterDocument` (deriving `Debug, Clone, Serialize, Deserialize, PartialEq`) to `core/src/model.rs`.
2. In `core/src/parser/content.rs`:
   - Implement `parse_txt_chapter` slicing the UTF-8 string from `chapters[chapter_index].byte_offset` up to the next chapter's `byte_offset` (or `text.len()`), keeping exact byte offsets from the start of the decoded text as `source_offset`.
   - Implement `parse_epub_chapter_xhtml` using `quick-xml` to walk `h1..h6`, `p`/`div` text with `b`/`strong`/`i`/`em`/`a` inline runs, `img`, and `hr`, resolving relative `../` paths against `spine_dir`, and assigning monotonic byte offsets within the XHTML source as `source_offset`.
3. Enhance `core/src/parser/epub.rs` to read NCX (`toc.ncx`) or EPUB3 Nav (`properties="nav"`) titles when available to populate real chapter titles instead of `"Section N"`.
4. Export `pub mod content;` and `pub fn read_book_chapter(path: &Path, chapter_index: usize) -> Result<ChapterDocument>` in `core/src/parser/mod.rs`.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test --manifest-path /home/phil/Work/read/Cargo.toml -p read-core --offline`
Expected: PASS (all existing 7 tests + new `content` and NCX title tests).

- [ ] **Step 5: Commit**

```bash
git add core/src/model.rs core/src/parser/
git commit -m "feat(core): add unified ChapterDocument pipeline for TXT and EPUB"
```

---

### Task 2: `read-core` 正文净化替换（`ReplaceRule`）与全文搜索

**Files:**
- Modify: `core/Cargo.toml`
- Create: `core/src/cleaning.rs`
- Create: `core/src/search.rs`
- Modify: `core/src/lib.rs`

**Interfaces:**
- Consumes: `model::{ChapterDocument, ContentBlock, InlineRun}`, `parser::read_book_chapter`
- Produces:
  - `cleaning::ReplaceRule` (`id`, `name`, `pattern`, `replacement`, `is_regex`, `scope_fingerprint: Option<String>`, `enabled`, `sort_order`, `updated_at`, `deleted_at`)
  - `cleaning::apply_replace_rules(doc: &ChapterDocument, rules: &[ReplaceRule], book_fingerprint: &str) -> Result<ChapterDocument>`
  - `cleaning::locate_block_by_source_offset(doc: &ChapterDocument, target_offset: u64) -> Option<usize>`
  - `search::SearchHit` (`chapter_index`, `chapter_title`, `source_offset`, `snippet`)
  - `search::search_book_chapters(chapters: &[ChapterDocument], query: &str) -> Vec<SearchHit>`

- [ ] **Step 1: Write failing tests for rule application, `source_offset` anchor stability, and full-text search**

In `core/src/cleaning.rs` and `core/src/search.rs`:
```rust
#[test]
fn toggling_cleaning_rule_preserves_source_offset_block_lookup() {
    let doc = ChapterDocument {
        chapter_index: 0,
        title: "第一章".into(),
        blocks: vec![
            ContentBlock::Paragraph {
                runs: vec![InlineRun::Text("【广告：关注公众号】".into())],
                source_offset: 0,
            },
            ContentBlock::Paragraph {
                runs: vec![InlineRun::Text("真正的关键正文段落。".into())],
                source_offset: 120,
            },
        ],
    };
    let rule = ReplaceRule {
        id: "r1".into(),
        name: "去广告".into(),
        pattern: r"【广告：[^】]+】".into(),
        replacement: "".into(),
        is_regex: true,
        scope_fingerprint: None,
        enabled: true,
        sort_order: 0,
        updated_at: 100,
        deleted_at: None,
    };
    let cleaned = apply_replace_rules(&doc, &[rule], "rf1:1:x").unwrap();
    // Cleaned empty paragraph is dropped, yet target source_offset 120 resolves to block 0 in cleaned!
    let idx_raw = locate_block_by_source_offset(&doc, 120);
    let idx_clean = locate_block_by_source_offset(&cleaned, 120);
    assert_eq!(idx_raw, Some(1));
    assert_eq!(idx_clean, Some(0));
}

#[test]
fn search_chapters_finds_hits_with_source_offset_and_snippet() {
    let doc = ChapterDocument {
        chapter_index: 2,
        title: "第三章".into(),
        blocks: vec![ContentBlock::Paragraph {
            runs: vec![InlineRun::Text("黑暗森林法则是宇宙的真相。".into())],
            source_offset: 450,
        }],
    };
    let hits = search_book_chapters(&[doc], "黑暗森林");
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].chapter_index, 2);
    assert_eq!(hits[0].source_offset, 450);
    assert!(hits[0].snippet.contains("黑暗森林"));
}
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test --manifest-path /home/phil/Work/read/Cargo.toml -p read-core`
Expected: FAIL because `cleaning` and `search` modules do not exist.

- [ ] **Step 3: Add `regex = "1"` (with `default-features = false, features = ["std", "unicode-case", "unicode-perl"]` to stay pure Rust) to `core/Cargo.toml` and implement `cleaning.rs` + `search.rs`**

1. In `cleaning.rs`: filter active rules (`enabled && deleted_at.is_none()` and `scope_fingerprint` is `None` or matches `book_fingerprint`), sort by `sort_order`, apply literal or `regex::Regex` replacement to `Heading` and `Paragraph` runs while keeping each block's original `source_offset`; drop paragraphs that become whitespace-only after cleaning. Implement `locate_block_by_source_offset` finding the last block whose `source_offset <= target_offset`.
2. In `search.rs`: perform case-insensitive substring match over `ChapterDocument` blocks, extracting a surrounding window snippet (~40 chars around match) and `source_offset`.
3. Export `pub mod cleaning;` and `pub mod search;` in `core/src/lib.rs`.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test --manifest-path /home/phil/Work/read/Cargo.toml -p read-core`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add core/Cargo.toml core/src/lib.rs core/src/cleaning.rs core/src/search.rs Cargo.lock
git commit -m "feat(core): add regex replace rules with stable source_offset and book search"
```

---

### Task 3: `read-core` 虚拟书架、文件夹、净化规则与阅读会话同步模型

**Files:**
- Modify: `core/src/sync.rs`

**Interfaces:**
- Consumes: `cleaning::ReplaceRule`, `model::PositionAnchor`
- Produces:
  - `sync::VirtualShelf` (`id`, `name`, `sort_order`, `updated_at`, `deleted_at`)
  - `sync::ShelfFolder` (`id`, `shelf_id`, `parent_folder_id: Option<String>`, `name`, `sort_order`, `updated_at`, `deleted_at`)
  - `sync::ShelfItem` (`id`, `shelf_id`, `folder_id: Option<String>`, `book_fingerprint`, `sort_order`, `created_at`, `updated_at`, `deleted_at`)
  - `sync::ReadingSession` (`id`, `book_fingerprint: Option<String>`, `is_local_only: bool`, `device_id`, `started_at`, `ended_at`, `duration_ms`, `updated_at`)
  - Updated `sync::SyncPayload` & `sync::SyncPullResponse` (including `shelves`, `shelf_folders`, `shelf_items`, `replace_rules`, `reading_sessions` alongside `progress` and `annotations`)
  - `sync::merge_shelves`, `sync::merge_shelf_folders`, `sync::merge_shelf_items`, `sync::merge_replace_rules`, `sync::break_folder_cycles(folders: &mut [ShelfFolder])`

- [ ] **Step 1: Write failing tests for folder cycle breaking and new sync entity merges**

In `core/src/sync.rs`:
```rust
#[test]
fn break_folder_cycles_resolves_concurrent_reparenting_by_updated_at() {
    let mut folders = vec![
        ShelfFolder {
            id: "fA".into(),
            shelf_id: "s1".into(),
            parent_folder_id: Some("fB".into()),
            name: "A".into(),
            sort_order: 0,
            updated_at: 2000, // newer wins
            deleted_at: None,
        },
        ShelfFolder {
            id: "fB".into(),
            shelf_id: "s1".into(),
            parent_folder_id: Some("fA".into()),
            name: "B".into(),
            sort_order: 1,
            updated_at: 1000, // older gets broken to root
            deleted_at: None,
        },
    ];
    break_folder_cycles(&mut folders);
    let a = folders.iter().find(|f| f.id == "fA").unwrap();
    let b = folders.iter().find(|f| f.id == "fB").unwrap();
    assert_eq!(a.parent_folder_id.as_deref(), Some("fB"));
    assert_eq!(b.parent_folder_id, None);
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test --manifest-path /home/phil/Work/read/Cargo.toml -p read-core --offline break_folder_cycles`
Expected: FAIL (`ShelfFolder`, `break_folder_cycles` not defined).

- [ ] **Step 3: Implement virtual shelf, folder, item, replace rule, and reading session structs + LWW merge & cycle-breaking in `core/src/sync.rs`**

1. Define `VirtualShelf`, `ShelfFolder`, `ShelfItem`, `ReadingSession`, and extend `SyncPayload` / `SyncPullResponse` (using `#[serde(default)]` on new fields so older payloads deserialize cleanly).
2. Implement generic LWW-by-`id` merge helper (`merge_by_lww`) used for shelves, folders, items, replace rules, and annotations (no duplicated merge loops).
3. Implement `break_folder_cycles`: detect cycles in `parent_folder_id` among non-deleted folders; for each cycle found, reset `parent_folder_id = None` on the cycle member with the smallest `updated_at` (tie-breaking by lexicographical `id`).

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test --manifest-path /home/phil/Work/read/Cargo.toml -p read-core --offline`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add core/src/sync.rs
git commit -m "feat(core): add virtual shelf, folder cycle-breaking, rule, and session sync models"
```

---

### Task 4: `read-server` 数据库扩展、双目录扫描与 `excluded_books`

**Files:**
- Modify: `server/src/db.rs`
- Modify: `server/src/scanner.rs`
- Modify: `server/src/main.rs`
- Modify: `server/src/api.rs` (add `uploads_dir: PathBuf` to `AppState` and pass to `scan_libraries`)

**Interfaces:**
- Consumes: `read_core::sync::{VirtualShelf, ShelfFolder, ShelfItem, ReadingSession, SyncPayload}`, `read_core::cleaning::ReplaceRule`, `read_core::parser::parse_book_file`
- Produces:
  - `db::BookSourceKind` (`BooksRo`, `Upload`)
  - `db::BookUpdatePatch` (`title`, `author`, `description`, `language`)
  - `db::StatsSummary`, `db::DailyStat`, `db::BookStat`
  - `db::Database` methods: `update_book_metadata`, `update_book_cover`, `delete_book(fingerprint, delete_disk_file) -> rusqlite::Result<DeleteOutcome>`, `restore_excluded_book(fingerprint)`, `list_excluded_books`, `is_excluded(fingerprint, file_path)`, `get_stats(days)`, extended `pull_sync` & `push_sync`
  - `scanner::scan_libraries(books_dir, uploads_dir, covers_dir, db) -> ScanReport`

- [ ] **Step 1: Write failing tests in `server/src/db.rs` and `server/src/scanner.rs`**

In `server/src/scanner.rs`:
```rust
#[test]
fn excluded_books_survive_rescan_until_restored() {
    let dir = std::env::temp_dir().join("read_test_excluded_scan");
    let _ = std::fs::remove_dir_all(&dir);
    let books_dir = dir.join("books");
    let uploads_dir = dir.join("uploads");
    let covers_dir = dir.join("covers");
    std::fs::create_dir_all(&books_dir).unwrap();
    std::fs::write(books_dir.join("sample.txt"), "第一章 开头\n内容").unwrap();
    let db = Database::open(&dir.join("read.db")).unwrap();

    let r1 = scan_libraries(&books_dir, &uploads_dir, &covers_dir, &db);
    assert_eq!(r1.indexed, 1);
    let fp = db.list_books(None, None, 10, 0).unwrap()[0].fingerprint.clone();

    assert_eq!(db.delete_book(&fp, false).unwrap(), DeleteOutcome::ExcludedFromRo);
    let r2 = scan_libraries(&books_dir, &uploads_dir, &covers_dir, &db);
    assert_eq!(r2.indexed, 0);
    assert!(db.list_books(None, None, 10, 0).unwrap().is_empty());

    assert!(db.restore_excluded_book(&fp).unwrap());
    let r3 = scan_libraries(&books_dir, &uploads_dir, &covers_dir, &db);
    assert_eq!(r3.indexed, 1);
    let _ = std::fs::remove_dir_all(&dir);
}
```

In `server/src/db.rs`:
```rust
#[test]
fn stats_include_anonymous_local_sessions_in_totals_and_are_idempotent() {
    let tmp = std::env::temp_dir().join("read_test_stats.db");
    let _ = std::fs::remove_file(&tmp);
    let db = Database::open(&tmp).unwrap();
    let remote_session = ReadingSession {
        id: "s-rem".into(),
        book_fingerprint: Some("rf1:10:abc".into()),
        is_local_only: false,
        device_id: "phone".into(),
        started_at: 1_797_000_000_000,
        ended_at: 1_797_000_060_000,
        duration_ms: 60_000,
        updated_at: 1_797_000_060_000,
    };
    let local_session = ReadingSession {
        id: "s-loc".into(),
        book_fingerprint: Some("should-be-cleared".into()),
        is_local_only: true,
        device_id: "phone".into(),
        started_at: 1_797_000_100_000,
        ended_at: 1_797_000_130_000,
        duration_ms: 30_000,
        updated_at: 1_797_000_130_000,
    };
    let payload = SyncPayload {
        reading_sessions: vec![remote_session.clone(), local_session.clone()],
        ..Default::default()
    };
    db.push_sync(&payload).unwrap();
    db.push_sync(&payload).unwrap(); // idempotent duplicate push

    let stats = db.get_stats(30).unwrap();
    assert_eq!(stats.total_duration_ms, 90_000);
    assert_eq!(stats.by_book.len(), 1);
    assert_eq!(stats.by_book[0].duration_ms, 60_000);
    let _ = std::fs::remove_file(&tmp);
}
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test --manifest-path /home/phil/Work/read/Cargo.toml -p read-server --offline`
Expected: FAIL (missing methods/tables).

- [ ] **Step 3: Extend `server/src/db.rs`, `server/src/scanner.rs`, and `server/src/main.rs`**

1. In `db.rs`:
   - Add `source_kind TEXT NOT NULL DEFAULT 'books_ro'` column (idempotent `ALTER TABLE` check on existing DBs) to `books`.
   - Create tables `excluded_books (fingerprint TEXT PRIMARY KEY, file_path TEXT NOT NULL, title TEXT NOT NULL, excluded_at INTEGER NOT NULL)`, `shelves`, `shelf_folders`, `shelf_items`, `replace_rules`, `reading_sessions`.
   - Implement `update_book_metadata`, `update_book_cover`, `delete_book` (returning `NotFound` / `ExcludedFromRo` / `DeletedUpload { removed_file }`), `restore_excluded_book`, `list_excluded_books`, `get_stats`.
   - Extend `push_sync` / `pull_sync` to persist and return shelves, folders (running `break_folder_cycles` after merge), shelf items, replace rules, and `reading_sessions` (enforcing `ON CONFLICT(id) DO UPDATE ... WHERE excluded.updated_at > reading_sessions.updated_at`, and clearing `book_fingerprint = None` whenever `is_local_only == true`).
2. In `scanner.rs`: update to `scan_libraries(books_dir, uploads_dir, covers_dir, db)`, checking `db.is_excluded` before indexing files from `books_dir`, and tagging `source_kind`.
3. In `main.rs`: compute `uploads_dir = data_dir.join("uploads")`, create it, store it in `AppState`, and invoke `scan_libraries`.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test --manifest-path /home/phil/Work/read/Cargo.toml -p read-server --offline`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add server/src/db.rs server/src/scanner.rs server/src/main.rs server/src/api.rs
git commit -m "feat(server): add virtual shelves, excluded_books, reading stats, and dual-root scanning"
```

---

### Task 5: NAS REST API 扩展（网页上传、封面/简介编辑、统计与同步）与 HTTP 测试

**Files:**
- Modify: `server/Cargo.toml`
- Modify: `server/src/api.rs`

**Interfaces:**
- Consumes: `db::Database` methods & `scanner::scan_libraries` from Task 4, `read_core::parser::parse_book_file`
- Produces:
  - `POST /api/v1/books/upload`
  - `PATCH /api/v1/books/:fingerprint`
  - `PUT /api/v1/books/:fingerprint/cover`
  - `DELETE /api/v1/books/:fingerprint`
  - `POST /api/v1/books/:fingerprint/restore`
  - `GET /api/v1/excluded`
  - `GET /api/v1/stats`
  - Extended `GET /api/v1/sync/pull` & `POST /api/v1/sync/push`

- [ ] **Step 1: Write failing HTTP router tests in `server/src/api.rs`**

Using `axum` + `tower::ServiceExt::oneshot`:
```rust
#[tokio::test]
async fn upload_rejects_invalid_extension_and_path_traversal_and_dedups_rf1() {
    // Build test AppState + build_router(state)
    // 1. Multipart upload filename "../evil.txt" or "malware.exe" -> assert_eq!(res.status(), StatusCode::BAD_REQUEST)
    // 2. Multipart upload valid "novel.txt" ("第一章\n正文") -> assert_eq!(res.status(), StatusCode::CREATED)
    // 3. Multipart upload duplicate content as "novel_copy.txt" -> assert_eq!(res.status(), StatusCode::OK), JSON deduplicated == true
}

#[tokio::test]
async fn metadata_patch_cover_put_and_delete_restore_flow() {
    // 1. PATCH /api/v1/books/{fp} with {"title": "新书名", "description": "新简介"} -> 200 OK, GET /api/v1/books/{fp} returns updated fields
    // 2. PUT /api/v1/books/{fp}/cover with PNG bytes -> 200 OK, GET /api/v1/books/{fp}/cover returns 200 OK + image/png
    // 3. DELETE /api/v1/books/{fp} on books_ro item -> 200 OK, GET /api/v1/excluded lists {fp}
    // 4. POST /api/v1/books/{fp}/restore -> 200 OK
}
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test --manifest-path /home/phil/Work/read/Cargo.toml -p read-server`
Expected: FAIL (missing routes / `multipart` feature).

- [ ] **Step 3: Enable `axum = { version = "0.7", features = ["multipart"] }` (and `http-body-util` in `[dev-dependencies]`) in `server/Cargo.toml` and implement handlers in `server/src/api.rs`**

1. `upload_book`: parse multipart field `file`; sanitize filename (strip directory components, reject `..` or empty stem, allow only `.epub`/`.txt`); stream to a temp file in `uploads_dir`, compute `rf1` / `parse_book_file`:
   - If `fingerprint` already exists in `books`, delete temp file and return `200 OK` with existing `BookSummary` (`deduplicated: true`).
   - Otherwise rename to `<uploads_dir>/<fingerprint>.<ext>` and upsert with `BookSourceKind::Upload`, returning `201 Created`.
2. `patch_book_metadata` & `put_book_cover`: update title/author/description/language or write new cover bytes + MIME into `covers_dir` and update DB (`has_cover = 1`).
3. `delete_book` & `restore_book` & `list_excluded`: expose delete (`?delete_file=true`), restore, and list excluded endpoints.
4. `get_stats`: expose `db.get_stats(days.unwrap_or(30))`.
5. Update `trigger_scan` to pass `state.uploads_dir` and `pull_sync` / `push_sync` to return/accept full `SyncPullResponse` & `SyncPayload`.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test --manifest-path /home/phil/Work/read/Cargo.toml --workspace`
Expected: PASS across both `read-core` and `read-server`.

- [ ] **Step 5: Commit**

```bash
git add server/Cargo.toml server/src/api.rs Cargo.lock
git commit -m "feat(server): add multipart upload, metadata/cover editing, stats, and shelf sync APIs"
```

---

### Task 6: NAS Web 管理台（上传/改封面简介/虚拟书架/统计）与文档对齐

**Files:**
- Modify: `server/web/index.html`
- Modify: `server/docker-compose.yml`
- Modify: `docs/ARCHITECTURE.md`
- Modify: `docs/SYNC_PROTOCOL.md`
- Modify: `README.md`

**Interfaces:**
- Consumes: All `/api/v1` endpoints from Task 5.
- Produces: Complete self-contained Web Admin UI in `server/web/index.html`, accurate fnOS `docker-compose.yml`, and updated docs with zero SMB/WebDAV references.

- [ ] **Step 1: Upgrade `server/web/index.html` with 3 functional views**

1. **书库管理**：支持可选 Bearer Token 输入（存 `localStorage`）、拖拽/按钮上传 `.epub`/`.txt`、搜索过滤、点击书籍弹出编辑抽屉（修改书名/作者/简介、上传更换封面、删除书籍）、查看/恢复“已忽略书籍”。
2. **虚拟书架**：展示书架与嵌套文件夹树，支持新建/重命名/删除书架与文件夹、将书籍加入或移出指定书架/文件夹（通过 `/api/v1/sync/push` 推送变更）。
3. **阅读统计**：调用 `GET /api/v1/stats`，展示总阅读时长、近 30 天每日阅读时长条形列表与远程书籍阅读排行。

- [ ] **Step 2: Clean up stale SMB/WebDAV references in `docs/ARCHITECTURE.md`, `docs/SYNC_PROTOCOL.md`, and `README.md`**

Align `ARCHITECTURE.md` and `SYNC_PROTOCOL.md` with [2026-12-11-read-system-design.md](file:///home/phil/Work/read/docs/superpowers/specs/2026-12-11-read-system-design.md) (remove SMB/WebDAV sections, document `/api/v1/books/upload`, metadata/cover endpoints, virtual shelf sync entities, and `reading_sessions`).

- [ ] **Step 3: Verify workspace tests and Docker Compose configuration**

Run:
1. `cargo test --manifest-path /home/phil/Work/read/Cargo.toml --workspace --offline` -> Expected: all tests PASS with 0 warnings.
2. `docker compose -f /home/phil/Work/read/server/docker-compose.yml config` -> Expected: exit code 0, valid compose YAML with `/books:ro` and `/data`.
3. `rg -n "WebDAV|SMB|webdav|smb" /home/phil/Work/read/docs/ARCHITECTURE.md /home/phil/Work/read/docs/SYNC_PROTOCOL.md /home/phil/Work/read/README.md` -> Expected: no matches.

- [ ] **Step 4: Commit**

```bash
git add server/web/index.html server/docker-compose.yml docs/ARCHITECTURE.md docs/SYNC_PROTOCOL.md README.md
git commit -m "feat(web): add library upload, metadata editor, virtual shelves, and stats UI; update docs"
```
