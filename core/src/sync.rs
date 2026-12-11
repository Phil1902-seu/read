use std::collections::{BTreeMap, HashMap};

use serde::{Deserialize, Serialize};

use crate::cleaning::ReplaceRule;
use crate::model::PositionAnchor;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ReadingProgress {
    pub book_fingerprint: String,
    pub device_id: String,
    pub device_name: Option<String>,
    pub anchor: PositionAnchor,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum AnnotationKind {
    Bookmark,
    Highlight,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Annotation {
    pub id: String,
    pub book_fingerprint: String,
    pub kind: AnnotationKind,
    pub anchor_start: PositionAnchor,
    pub anchor_end: Option<PositionAnchor>,
    pub quote: Option<String>,
    pub note: Option<String>,
    pub color: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
    pub deleted_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct VirtualShelf {
    pub id: String,
    pub name: String,
    pub sort_order: i64,
    pub updated_at: i64,
    pub deleted_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ShelfFolder {
    pub id: String,
    pub shelf_id: String,
    pub parent_folder_id: Option<String>,
    pub name: String,
    pub sort_order: i64,
    pub updated_at: i64,
    pub deleted_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ShelfItem {
    pub id: String,
    pub shelf_id: String,
    pub folder_id: Option<String>,
    pub book_fingerprint: String,
    pub sort_order: i64,
    pub created_at: i64,
    pub updated_at: i64,
    pub deleted_at: Option<i64>,
}

/// One active reading session reported by a device.
///
/// Sessions for books that only exist on the phone (`is_local_only == true`)
/// are uploaded with `book_fingerprint = None` so total reading time stays in
/// sync without leaking local book titles to the NAS.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ReadingSession {
    pub id: String,
    pub book_fingerprint: Option<String>,
    pub is_local_only: bool,
    pub device_id: String,
    pub started_at: i64,
    pub ended_at: i64,
    pub duration_ms: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SyncPayload {
    #[serde(default)]
    pub progress: Vec<ReadingProgress>,
    #[serde(default)]
    pub annotations: Vec<Annotation>,
    #[serde(default)]
    pub shelves: Vec<VirtualShelf>,
    #[serde(default)]
    pub shelf_folders: Vec<ShelfFolder>,
    #[serde(default)]
    pub shelf_items: Vec<ShelfItem>,
    #[serde(default)]
    pub replace_rules: Vec<ReplaceRule>,
    #[serde(default)]
    pub reading_sessions: Vec<ReadingSession>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncPullResponse {
    pub server_time: i64,
    pub progress: Vec<ReadingProgress>,
    pub annotations: Vec<Annotation>,
    pub shelves: Vec<VirtualShelf>,
    pub shelf_folders: Vec<ShelfFolder>,
    pub shelf_items: Vec<ShelfItem>,
    pub replace_rules: Vec<ReplaceRule>,
    pub reading_sessions: Vec<ReadingSession>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProgressMergeDecision {
    KeepLocal,
    ApplyRemote,
    PromptUser,
}

/// Decides how to reconcile a local and remote `ReadingProgress` for the same book.
pub fn reconcile_progress(
    local: &ReadingProgress,
    remote: &ReadingProgress,
    is_actively_reading: bool,
) -> ProgressMergeDecision {
    if remote.updated_at <= local.updated_at {
        return ProgressMergeDecision::KeepLocal;
    }

    let delta = (remote.anchor.progress() - local.anchor.progress()).abs();
    if is_actively_reading && delta > 0.005 {
        ProgressMergeDecision::PromptUser
    } else {
        ProgressMergeDecision::ApplyRemote
    }
}

/// Merges two entity slices by id, keeping the newer `updated_at` (including tombstones).
pub fn merge_by_lww<T, IdOf, TimeOf>(local: &[T], remote: &[T], id_of: IdOf, time_of: TimeOf) -> Vec<T>
where
    T: Clone,
    IdOf: Fn(&T) -> String,
    TimeOf: Fn(&T) -> i64,
{
    let mut by_id: BTreeMap<String, T> = BTreeMap::new();
    for item in local.iter().chain(remote.iter()) {
        let id = id_of(item);
        match by_id.get(&id) {
            Some(existing) if time_of(existing) >= time_of(item) => {}
            _ => {
                by_id.insert(id, item.clone());
            }
        }
    }
    by_id.into_values().collect()
}

/// Merges two annotation slices by UUID `id`, keeping the newer `updated_at` (including tombstones).
pub fn merge_annotations(local: &[Annotation], remote: &[Annotation]) -> Vec<Annotation> {
    let mut merged = merge_by_lww(local, remote, |a| a.id.clone(), |a| a.updated_at);
    merged.sort_by_key(|a| a.created_at);
    merged
}

pub fn merge_shelves(local: &[VirtualShelf], remote: &[VirtualShelf]) -> Vec<VirtualShelf> {
    merge_by_lww(local, remote, |s| s.id.clone(), |s| s.updated_at)
}

pub fn merge_shelf_folders(local: &[ShelfFolder], remote: &[ShelfFolder]) -> Vec<ShelfFolder> {
    let mut merged = merge_by_lww(local, remote, |f| f.id.clone(), |f| f.updated_at);
    break_folder_cycles(&mut merged);
    merged
}

pub fn merge_shelf_items(local: &[ShelfItem], remote: &[ShelfItem]) -> Vec<ShelfItem> {
    merge_by_lww(local, remote, |i| i.id.clone(), |i| i.updated_at)
}

pub fn merge_replace_rules(local: &[ReplaceRule], remote: &[ReplaceRule]) -> Vec<ReplaceRule> {
    merge_by_lww(local, remote, |r| r.id.clone(), |r| r.updated_at)
}

pub fn merge_reading_sessions(
    local: &[ReadingSession],
    remote: &[ReadingSession],
) -> Vec<ReadingSession> {
    merge_by_lww(local, remote, |s| s.id.clone(), |s| s.updated_at)
}

/// Breaks cyclic `parent_folder_id` references after concurrent re-parenting.
///
/// When two devices move folder A under B and B under A at the same time, the
/// member of every cycle with the oldest `updated_at` (ties broken by `id`) is
/// detached back to the shelf root, so clients never render an infinite tree.
pub fn break_folder_cycles(folders: &mut [ShelfFolder]) {
    loop {
        let index_by_id: HashMap<String, usize> = folders
            .iter()
            .enumerate()
            .filter(|(_, folder)| folder.deleted_at.is_none())
            .map(|(index, folder)| (folder.id.clone(), index))
            .collect();

        let mut cycle: Option<Vec<usize>> = None;
        for start in index_by_id.values().copied() {
            let mut path: Vec<usize> = Vec::new();
            let mut positions: HashMap<usize, usize> = HashMap::new();
            let mut current = Some(start);

            while let Some(index) = current {
                if let Some(&seen) = positions.get(&index) {
                    cycle = Some(path[seen..].to_vec());
                    break;
                }
                positions.insert(index, path.len());
                path.push(index);
                current = folders[index]
                    .parent_folder_id
                    .as_ref()
                    .and_then(|parent| index_by_id.get(parent))
                    .copied();
                if path.len() > folders.len() + 1 {
                    break;
                }
            }

            if cycle.is_some() {
                break;
            }
        }

        let Some(cycle) = cycle else {
            break;
        };

        let victim = cycle
            .iter()
            .copied()
            .min_by(|left, right| {
                let left = &folders[*left];
                let right = &folders[*right];
                left.updated_at
                    .cmp(&right.updated_at)
                    .then_with(|| left.id.cmp(&right.id))
            })
            .expect("cycle is never empty");
        folders[victim].parent_folder_id = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn txt_progress(updated_at: i64, progress: f64) -> ReadingProgress {
        ReadingProgress {
            book_fingerprint: "rf1:100:abc".into(),
            device_id: "dev1".into(),
            device_name: None,
            anchor: PositionAnchor::Txt {
                byte_offset: 10,
                chapter_index: Some(0),
                chapter_title: None,
                progress,
            },
            updated_at,
        }
    }

    #[test]
    fn reconcile_prompts_when_actively_reading_large_jump() {
        let local = txt_progress(1000, 0.20);
        let remote = txt_progress(2000, 0.35);
        assert_eq!(
            reconcile_progress(&local, &remote, true),
            ProgressMergeDecision::PromptUser
        );
        assert_eq!(
            reconcile_progress(&local, &remote, false),
            ProgressMergeDecision::ApplyRemote
        );
    }

    #[test]
    fn merge_annotations_prefers_newer_tombstone() {
        let a1 = Annotation {
            id: "1".into(),
            book_fingerprint: "rf1:1:a".into(),
            kind: AnnotationKind::Bookmark,
            anchor_start: PositionAnchor::Txt {
                byte_offset: 1,
                chapter_index: None,
                chapter_title: None,
                progress: 0.1,
            },
            anchor_end: None,
            quote: None,
            note: Some("old".into()),
            color: None,
            created_at: 100,
            updated_at: 100,
            deleted_at: None,
        };
        let mut a1_deleted = a1.clone();
        a1_deleted.updated_at = 200;
        a1_deleted.deleted_at = Some(200);

        let merged = merge_annotations(&[a1], &[a1_deleted]);
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].deleted_at, Some(200));
    }

    fn folder(id: &str, parent: Option<&str>, updated_at: i64) -> ShelfFolder {
        ShelfFolder {
            id: id.into(),
            shelf_id: "s1".into(),
            parent_folder_id: parent.map(str::to_string),
            name: id.into(),
            sort_order: 0,
            updated_at,
            deleted_at: None,
        }
    }

    #[test]
    fn break_folder_cycles_resolves_concurrent_reparenting_by_updated_at() {
        let mut folders = vec![
            folder("fA", Some("fB"), 2000),
            folder("fB", Some("fA"), 1000),
        ];
        break_folder_cycles(&mut folders);
        let a = folders.iter().find(|f| f.id == "fA").unwrap();
        let b = folders.iter().find(|f| f.id == "fB").unwrap();
        assert_eq!(a.parent_folder_id.as_deref(), Some("fB"));
        assert_eq!(b.parent_folder_id, None);
    }

    #[test]
    fn break_folder_cycles_breaks_self_parent_and_three_folder_loop() {
        let mut self_parent = vec![folder("fA", Some("fA"), 10)];
        break_folder_cycles(&mut self_parent);
        assert_eq!(self_parent[0].parent_folder_id, None);

        let mut looped = vec![
            folder("a", Some("b"), 30),
            folder("b", Some("c"), 20),
            folder("c", Some("a"), 10),
        ];
        break_folder_cycles(&mut looped);
        assert!(looped.iter().all(|f| f.parent_folder_id.is_none() || f.parent_folder_id.as_deref() != Some(f.id.as_str())));
        assert_eq!(
            looped.iter().find(|f| f.id == "c").unwrap().parent_folder_id,
            None
        );
        // a -> b and b -> c remain a valid tree.
        assert_eq!(
            looped.iter().find(|f| f.id == "a").unwrap().parent_folder_id.as_deref(),
            Some("b")
        );
    }

    #[test]
    fn deleted_folders_do_not_create_cycles() {
        let mut deleted_parent = folder("gone", Some("child"), 500);
        deleted_parent.deleted_at = Some(600);
        let mut folders = vec![deleted_parent, folder("child", Some("gone"), 100)];
        break_folder_cycles(&mut folders);
        assert_eq!(
            folders.iter().find(|f| f.id == "child").unwrap().parent_folder_id,
            Some("gone".to_string())
        );
        assert_eq!(
            folders.iter().find(|f| f.id == "gone").unwrap().parent_folder_id,
            Some("child".to_string())
        );
    }

    #[test]
    fn merge_shelves_and_folders_apply_last_write_wins() {
        let local = vec![VirtualShelf {
            id: "s1".into(),
            name: "旧名".into(),
            sort_order: 0,
            updated_at: 100,
            deleted_at: None,
        }];
        let remote = vec![VirtualShelf {
            name: "新名".into(),
            updated_at: 200,
            ..local[0].clone()
        }];
        let merged = merge_shelves(&local, &remote);
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].name, "新名");

        let folders = merge_shelf_folders(
            &[folder("fA", Some("fB"), 2000)],
            &[folder("fB", Some("fA"), 1000)],
        );
        assert_eq!(folders.len(), 2);
        assert_eq!(
            folders.iter().find(|f| f.id == "fB").unwrap().parent_folder_id,
            None
        );
    }

    #[test]
    fn merge_shelf_items_and_sessions_keep_tombstones() {
        let item = ShelfItem {
            id: "i1".into(),
            shelf_id: "s1".into(),
            folder_id: None,
            book_fingerprint: "rf1:1:a".into(),
            sort_order: 0,
            created_at: 10,
            updated_at: 10,
            deleted_at: None,
        };
        let removed = ShelfItem {
            updated_at: 20,
            deleted_at: Some(20),
            ..item.clone()
        };
        let merged = merge_shelf_items(&[item], &[removed]);
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].deleted_at, Some(20));

        let session = ReadingSession {
            id: "s1".into(),
            book_fingerprint: None,
            is_local_only: true,
            device_id: "phone".into(),
            started_at: 1,
            ended_at: 2,
            duration_ms: 1000,
            updated_at: 2,
        };
        let merged = merge_reading_sessions(&[], &[session.clone()]);
        assert_eq!(merged, vec![session]);
    }
}
