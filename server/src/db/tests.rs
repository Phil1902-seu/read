    use super::*;
    use read_core::model::{BookFormat, BookMetadata, PositionAnchor};
    use read_core::sync::{ReadingProgress, ReadingSession, ShelfFolder, ShelfItem, SyncPayload};

    #[test]
    fn sync_push_and_pull_respects_timestamps() {
        let tmp = std::env::temp_dir().join("read_server_test_sync.db");
        let _ = std::fs::remove_file(&tmp);
        let db = Database::open(&tmp).unwrap();

        let p1 = ReadingProgress {
            book_fingerprint: "rf1:10:abc".into(),
            device_id: "phone".into(),
            device_name: Some("Pixel".into()),
            anchor: PositionAnchor::Txt {
                byte_offset: 200,
                chapter_index: Some(1),
                chapter_title: None,
                progress: 0.5,
            },
            updated_at: 2000,
        };
        let p_stale = ReadingProgress {
            updated_at: 1000,
            ..p1.clone()
        };

        let stats = db
            .push_sync(&SyncPayload {
                progress: vec![p1.clone()],
                ..Default::default()
            })
            .unwrap();
        assert_eq!(stats.progress, 1);

        let stats = db
            .push_sync(&SyncPayload {
                progress: vec![p_stale],
                ..Default::default()
            })
            .unwrap();
        assert_eq!(stats.progress, 0);

        let pulled = db.pull_sync(1500).unwrap();
        assert_eq!(pulled.progress.len(), 1);
        assert_eq!(pulled.progress[0].updated_at, 2000);
        let _ = std::fs::remove_file(&tmp);
    }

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
        assert_eq!(stats.daily.len(), 30);
        assert_eq!(stats.recent.len(), 2);
        assert_eq!(stats.recent[0].id, "s-loc");
        assert!(stats.recent[0].is_local_only);

        let pulled = db.pull_sync(0).unwrap();
        let local = pulled
            .reading_sessions
            .iter()
            .find(|session| session.id == "s-loc")
            .unwrap();
        assert_eq!(local.book_fingerprint, None);

        let _ = std::fs::remove_file(&tmp);
    }

    #[test]
    fn delete_ro_book_excludes_it_and_restore_brings_it_back() {
        let tmp = std::env::temp_dir().join("read_test_excluded.db");
        let _ = std::fs::remove_file(&tmp);
        let db = Database::open(&tmp).unwrap();

        let meta = BookMetadata {
            fingerprint: "rf1:5:abc".into(),
            format: BookFormat::Txt,
            title: "只读书".into(),
            author: None,
            description: None,
            language: None,
            file_size: 5,
            has_cover: false,
            chapters: vec![],
        };
        db.upsert_book(&meta, "/books/a.txt", None, BookSourceKind::BooksRo, 10)
            .unwrap();

        assert_eq!(
            db.delete_book("rf1:5:abc", false).unwrap(),
            DeleteOutcome::ExcludedFromRo
        );
        assert!(db.get_book("rf1:5:abc").unwrap().is_none());
        assert!(db.is_excluded("rf1:5:abc", "/books/a.txt").unwrap());
        assert_eq!(db.list_excluded_books().unwrap().len(), 1);

        assert!(db.restore_excluded_book("rf1:5:abc").unwrap());
        assert!(!db.is_excluded("rf1:5:abc", "/books/a.txt").unwrap());
        assert!(!db.restore_excluded_book("rf1:5:abc").unwrap());
        let _ = std::fs::remove_file(&tmp);
    }

    #[test]
    fn delete_upload_can_remove_disk_file() {
        let tmp_dir = std::env::temp_dir().join("read_test_upload_delete");
        let _ = std::fs::remove_dir_all(&tmp_dir);
        std::fs::create_dir_all(&tmp_dir).unwrap();
        let db = Database::open(&tmp_dir.join("read.db")).unwrap();
        let file_path = tmp_dir.join("book.txt");
        std::fs::write(&file_path, "内容").unwrap();

        let meta = BookMetadata {
            fingerprint: "rf1:6:def".into(),
            format: BookFormat::Txt,
            title: "上传书".into(),
            author: None,
            description: None,
            language: None,
            file_size: 6,
            has_cover: false,
            chapters: vec![],
        };
        let path_str = file_path.to_string_lossy().into_owned();
        db.upsert_book(&meta, &path_str, None, BookSourceKind::Upload, 10)
            .unwrap();

        assert_eq!(
            db.delete_book("rf1:6:def", true).unwrap(),
            DeleteOutcome::DeletedUpload { removed_file: true }
        );
        assert!(!file_path.exists());
        assert_eq!(
            db.delete_book("rf1:6:def", true).unwrap(),
            DeleteOutcome::NotFound
        );
        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn update_metadata_and_cover_patch_only_provided_fields() {
        let tmp = std::env::temp_dir().join("read_test_metadata.db");
        let _ = std::fs::remove_file(&tmp);
        let db = Database::open(&tmp).unwrap();
        let meta = BookMetadata {
            fingerprint: "rf1:7:ghi".into(),
            format: BookFormat::Txt,
            title: "原名".into(),
            author: Some("作者".into()),
            description: None,
            language: None,
            file_size: 7,
            has_cover: false,
            chapters: vec![],
        };
        db.upsert_book(&meta, "/books/b.txt", None, BookSourceKind::BooksRo, 10)
            .unwrap();

        let updated = db
            .update_book_metadata(
                "rf1:7:ghi",
                &BookUpdatePatch {
                    title: Some("新名".into()),
                    description: Some("简介".into()),
                    ..Default::default()
                },
            )
            .unwrap()
            .unwrap();
        assert_eq!(updated.title, "新名");
        assert_eq!(updated.author.as_deref(), Some("作者"));
        assert_eq!(updated.description.as_deref(), Some("简介"));

        assert!(db.update_book_cover("rf1:7:ghi", "image/png").unwrap());
        assert_eq!(
            db.get_cover_mime("rf1:7:ghi").unwrap().as_deref(),
            Some("image/png")
        );
        assert!(db
            .update_book_metadata(
                "missing",
                &BookUpdatePatch {
                    title: Some("x".into()),
                    ..Default::default()
                }
            )
            .unwrap()
            .is_none());
        let _ = std::fs::remove_file(&tmp);
    }

    #[test]
    fn push_shelf_folders_breaks_cycles_across_sessions() {
        let tmp = std::env::temp_dir().join("read_test_shelf_cycle.db");
        let _ = std::fs::remove_file(&tmp);
        let db = Database::open(&tmp).unwrap();

        let folder_a = ShelfFolder {
            id: "fA".into(),
            shelf_id: "s1".into(),
            parent_folder_id: Some("fB".into()),
            name: "A".into(),
            sort_order: 0,
            updated_at: 2000,
            deleted_at: None,
        };
        let folder_b = ShelfFolder {
            id: "fB".into(),
            shelf_id: "s1".into(),
            parent_folder_id: Some("fA".into()),
            name: "B".into(),
            sort_order: 1,
            updated_at: 1000,
            deleted_at: None,
        };
        db.push_sync(&SyncPayload {
            shelf_folders: vec![folder_a, folder_b],
            ..Default::default()
        })
        .unwrap();

        let pulled = db.pull_sync(0).unwrap();
        let a = pulled.shelf_folders.iter().find(|f| f.id == "fA").unwrap();
        let b = pulled.shelf_folders.iter().find(|f| f.id == "fB").unwrap();
        assert_eq!(a.parent_folder_id.as_deref(), Some("fB"));
        assert_eq!(b.parent_folder_id, None);
        let _ = std::fs::remove_file(&tmp);
    }

    #[test]
    fn shelf_item_move_across_shelves_and_folders_applies_last_write_wins() {
        let tmp = std::env::temp_dir().join("read_test_shelf_item_move.db");
        let _ = std::fs::remove_file(&tmp);
        let db = Database::open(&tmp).unwrap();

        let item = ShelfItem {
            id: "i1".into(),
            shelf_id: "s1".into(),
            folder_id: None,
            book_fingerprint: "rf1:10:aaa".into(),
            sort_order: 0,
            created_at: 100,
            updated_at: 100,
            deleted_at: None,
        };
        db.push_sync(&SyncPayload {
            shelf_items: vec![item.clone()],
            ..Default::default()
        })
        .unwrap();

        // Dragging the book to another shelf/folder pushes a newer revision.
        let moved = ShelfItem {
            shelf_id: "s2".into(),
            folder_id: Some("f2".into()),
            sort_order: 3,
            updated_at: 200,
            ..item.clone()
        };
        db.push_sync(&SyncPayload {
            shelf_items: vec![moved],
            ..Default::default()
        })
        .unwrap();

        // A stale revision must not undo the move.
        let stale = ShelfItem {
            updated_at: 150,
            ..item
        };
        db.push_sync(&SyncPayload {
            shelf_items: vec![stale],
            ..Default::default()
        })
        .unwrap();

        let pulled = db.pull_sync(0).unwrap();
        let stored = pulled
            .shelf_items
            .iter()
            .find(|stored| stored.id == "i1")
            .unwrap();
        assert_eq!(stored.shelf_id, "s2");
        assert_eq!(stored.folder_id.as_deref(), Some("f2"));
        assert_eq!(stored.sort_order, 3);
        let _ = std::fs::remove_file(&tmp);
    }

    #[test]
    fn book_query_supports_sort_source_and_unassigned_counts() {
        let tmp = std::env::temp_dir().join("read_test_book_query.db");
        let _ = std::fs::remove_file(&tmp);
        let db = Database::open(&tmp).unwrap();

        fn meta(
            fingerprint: &str,
            title: &str,
            author: &str,
            size: u64,
        ) -> BookMetadata {
            BookMetadata {
                fingerprint: fingerprint.into(),
                format: BookFormat::Txt,
                title: title.into(),
                author: Some(author.into()),
                description: None,
                language: None,
                file_size: size,
                has_cover: false,
                chapters: vec![],
            }
        }

        db.upsert_book(
            &meta("rf1:10:aaa", "Alpha", "Amy", 10),
            "/books/alpha.txt",
            None,
            BookSourceKind::BooksRo,
            100,
        )
        .unwrap();
        db.upsert_book(
            &meta("rf1:20:bbb", "Bravo", "Zed", 20),
            "/uploads/bravo.txt",
            None,
            BookSourceKind::Upload,
            300,
        )
        .unwrap();
        db.upsert_book(
            &meta("rf1:30:ccc", "Charlie", "Bob", 30),
            "/books/charlie.txt",
            None,
            BookSourceKind::BooksRo,
            200,
        )
        .unwrap();

        db.push_sync(&SyncPayload {
            shelf_items: vec![ShelfItem {
                id: "item-bravo".into(),
                shelf_id: "shelf-1".into(),
                folder_id: None,
                book_fingerprint: "rf1:20:bbb".into(),
                sort_order: 0,
                created_at: 300,
                updated_at: 300,
                deleted_at: None,
            }],
            ..Default::default()
        })
        .unwrap();

        let query = |sort, descending, source, shelf| BookQuery {
            text: None,
            format: None,
            source,
            shelf,
            sort,
            descending,
            limit: 20,
            offset: 0,
        };

        let by_title = db
            .query_books(&query(
                BookSort::Title,
                false,
                BookSourceFilter::All,
                ShelfAssignment::All,
            ))
            .unwrap();
        let titles: Vec<&str> = by_title.iter().map(|book| book.title.as_str()).collect();
        assert_eq!(titles, ["Alpha", "Bravo", "Charlie"]);

        let by_author = db
            .query_books(&query(
                BookSort::Author,
                false,
                BookSourceFilter::All,
                ShelfAssignment::All,
            ))
            .unwrap();
        let authors: Vec<&str> = by_author
            .iter()
            .map(|book| book.author.as_deref().unwrap_or(""))
            .collect();
        assert_eq!(authors, ["Amy", "Bob", "Zed"]);

        let uploads = db
            .query_books(&query(
                BookSort::Recent,
                true,
                BookSourceFilter::Upload,
                ShelfAssignment::All,
            ))
            .unwrap();
        assert_eq!(uploads.len(), 1);
        assert_eq!(uploads[0].title, "Bravo");

        let unassigned = db
            .query_books(&query(
                BookSort::Recent,
                true,
                BookSourceFilter::All,
                ShelfAssignment::Unassigned,
            ))
            .unwrap();
        let unassigned_titles: Vec<&str> =
            unassigned.iter().map(|book| book.title.as_str()).collect();
        assert_eq!(unassigned_titles, ["Charlie", "Alpha"]);

        let assigned = db
            .query_books(&query(
                BookSort::Recent,
                true,
                BookSourceFilter::All,
                ShelfAssignment::Assigned,
            ))
            .unwrap();
        let assigned_titles: Vec<&str> = assigned.iter().map(|book| book.title.as_str()).collect();
        assert_eq!(assigned_titles, ["Bravo"]);

        assert_eq!(
            db.count_books(&query(
                BookSort::Recent,
                true,
                BookSourceFilter::All,
                ShelfAssignment::All
            ))
            .unwrap(),
            3
        );
        assert_eq!(
            db.count_books(&query(
                BookSort::Recent,
                true,
                BookSourceFilter::All,
                ShelfAssignment::Unassigned
            ))
            .unwrap(),
            2
        );
        assert_eq!(
            db.count_books(&query(
                BookSort::Recent,
                true,
                BookSourceFilter::All,
                ShelfAssignment::Assigned
            ))
            .unwrap(),
            1
        );

        let _ = std::fs::remove_file(&tmp);
    }
