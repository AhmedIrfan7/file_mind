//! Executes destructive operations: trash and restore.
//!
//! This is the last stage of the safety pipeline documented in
//! `docs/ARCHITECTURE.md`: `request -> guardrails -> preview -> confirm ->
//! execute -> action_log -> undo affordance`. By the time a path reaches
//! `trash_paths`, the UI has already shown a preview and gotten explicit
//! confirmation; this module's own job is just guardrails plus execution
//! plus writing a durable, restorable record of what happened.
//!
//! Every successful trash writes one `actions_log` row before it is
//! considered done, and marks the file `removed_at` in the index so scans
//! and views agree the file is gone. `restore_action` reverses exactly one
//! such row.

use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use atlas_db::ActionRow;
use atlas_platform::{PlatformFs, TrashHandle};

use crate::safety::check_paths;

/// Outcome of attempting to trash one path.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrashOutcome {
    pub path: String,
    pub ok: bool,
    pub reason: Option<String>,
    pub action_id: Option<i64>,
}

/// Outcome of restoring one previously trashed path.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RestoreOutcome {
    pub action_id: i64,
    pub ok: bool,
    pub reason: Option<String>,
    pub restored_path: Option<String>,
}

/// Send every path in `paths` to the OS trash, guardrails permitting.
///
/// Paths blocked by `safety::check_paths` are reported with `ok: false` and
/// never reach the platform layer. Each path that is actually trashed gets
/// its own `actions_log` row and has `files.removed_at` set, independent of
/// whether other paths in the same call succeed or fail.
pub fn trash_paths(
    conn: &Connection,
    platform: &dyn PlatformFs,
    paths: &[String],
    now: i64,
) -> rusqlite::Result<Vec<TrashOutcome>> {
    let decisions = check_paths(conn, paths)?;
    let mut outcomes = Vec::with_capacity(paths.len());

    for decision in decisions {
        if !decision.allowed {
            outcomes.push(TrashOutcome {
                path: decision.path,
                ok: false,
                reason: decision.reason,
                action_id: None,
            });
            continue;
        }

        if let Some(reason) = non_empty_folder_reason(std::path::Path::new(&decision.path)) {
            outcomes.push(TrashOutcome {
                path: decision.path,
                ok: false,
                reason: Some(reason),
                action_id: None,
            });
            continue;
        }

        match platform.send_to_trash(std::path::Path::new(&decision.path)) {
            Ok(handle) => {
                let action_id = log_trash(conn, &decision.path, &handle, now)?;
                mark_removed(conn, &decision.path, now)?;
                outcomes.push(TrashOutcome {
                    path: decision.path,
                    ok: true,
                    reason: None,
                    action_id: Some(action_id),
                });
            }
            Err(err) => outcomes.push(TrashOutcome {
                path: decision.path,
                ok: false,
                reason: Some(err.to_string()),
                action_id: None,
            }),
        }
    }

    Ok(outcomes)
}

/// Why a folder must not be trashed, if it is a folder that still has
/// anything in it on disk right now.
///
/// File Atlas only ever trashes individual files and folders its index
/// believes are empty (the cleanup "empty folders" rule). But the index
/// deliberately never sees hidden files or skipped directories (`.git`,
/// `node_modules`, ... see `SkipRules`), so "no indexed children" is not the
/// same claim as "empty". Verified against a real index: of 192 folders the
/// empty-folders rule pre-selected, 11 were not empty on disk, including one
/// holding `.aws` and `.azure` credential folders. Re-checking the real
/// directory at execution time is the last line of defense, regardless of
/// which feature produced the request. A folder that cannot be read is
/// treated the same way: if emptiness cannot be confirmed, it stays.
fn non_empty_folder_reason(path: &std::path::Path) -> Option<String> {
    let is_real_dir = std::fs::symlink_metadata(path).is_ok_and(|m| m.is_dir());
    if !is_real_dir {
        return None;
    }
    match std::fs::read_dir(path) {
        Ok(mut entries) => entries.next().map(|_| {
            "folder is not empty on disk: it holds files File Atlas does not index (hidden files \
             or skipped folders such as .git or node_modules), so it was left alone"
                .to_string()
        }),
        Err(err) => Some(format!(
            "could not confirm the folder is empty ({err}), so it was left alone"
        )),
    }
}

/// Restore the file trashed by the `actions_log` row `action_id`. No-op on
/// the index if the row is not a reversible trash action.
///
/// A successful restore marks the trash row non-reversible, so the same
/// item cannot be "restored" twice and drops out of the recently-deleted
/// list (which only shows items that are still in the trash).
pub fn restore_action(
    conn: &Connection,
    platform: &dyn PlatformFs,
    action_id: i64,
    now: i64,
) -> rusqlite::Result<RestoreOutcome> {
    let Some((path_from, handle)) = load_trash_action(conn, action_id)? else {
        return Ok(RestoreOutcome {
            action_id,
            ok: false,
            reason: Some("no reversible trash action with that id".to_string()),
            restored_path: None,
        });
    };

    match platform.restore_from_trash(&handle) {
        Ok(restored) => {
            let restored_str = restored.to_string_lossy().into_owned();
            clear_removed(conn, &path_from, now)?;
            log_restore(conn, &path_from, &restored_str, now)?;
            conn.execute(
                "UPDATE actions_log SET reversible = 0 WHERE id = ?1",
                rusqlite::params![action_id],
            )?;
            Ok(RestoreOutcome {
                action_id,
                ok: true,
                reason: None,
                restored_path: Some(restored_str),
            })
        }
        Err(err) => Ok(RestoreOutcome {
            action_id,
            ok: false,
            reason: Some(err.to_string()),
            restored_path: None,
        }),
    }
}

/// The `limit` most recent trash actions that can still be undone.
///
/// Newest first, for an undo / "recently deleted" panel. Already-restored
/// items are excluded so the panel never offers a restore that cannot work.
pub fn list_recent_trash_actions(
    conn: &Connection,
    limit: u32,
) -> rusqlite::Result<Vec<ActionRow>> {
    let mut stmt = conn.prepare(
        "SELECT id, ts, op, path_from, path_to, metadata, reversible, undo_ref
         FROM actions_log
         WHERE op = 'trash' AND reversible = 1
         ORDER BY ts DESC, id DESC
         LIMIT ?1",
    )?;
    let rows = stmt.query_map(rusqlite::params![limit], |r| {
        Ok(ActionRow {
            id: r.get(0)?,
            ts: r.get(1)?,
            op: r.get(2)?,
            path_from: r.get(3)?,
            path_to: r.get(4)?,
            metadata: r.get(5)?,
            reversible: r.get::<_, i64>(6)? != 0,
            undo_ref: r.get(7)?,
        })
    })?;
    rows.collect()
}

#[derive(Serialize, Deserialize)]
struct TrashMetadata {
    kind: String,
    token: String,
}

fn log_trash(
    conn: &Connection,
    path: &str,
    handle: &TrashHandle,
    now: i64,
) -> rusqlite::Result<i64> {
    let metadata = serde_json::to_string(&TrashMetadata {
        kind: handle.kind.clone(),
        token: handle.token.clone(),
    })
    .unwrap_or_default();
    conn.execute(
        "INSERT INTO actions_log (ts, op, path_from, path_to, metadata, reversible, undo_ref)
         VALUES (?1, 'trash', ?2, NULL, ?3, 1, ?4)",
        rusqlite::params![now, path, metadata, handle.token],
    )?;
    Ok(conn.last_insert_rowid())
}

fn log_restore(
    conn: &Connection,
    path_from: &str,
    path_to: &str,
    now: i64,
) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO actions_log (ts, op, path_from, path_to, metadata, reversible, undo_ref)
         VALUES (?1, 'restore', ?2, ?3, NULL, 0, NULL)",
        rusqlite::params![now, path_from, path_to],
    )?;
    Ok(())
}

fn load_trash_action(
    conn: &Connection,
    action_id: i64,
) -> rusqlite::Result<Option<(String, TrashHandle)>> {
    let row: Option<(String, String, bool)> = conn
        .query_row(
            "SELECT path_from, metadata, reversible FROM actions_log
             WHERE id = ?1 AND op = 'trash'",
            rusqlite::params![action_id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)? != 0,
                ))
            },
        )
        .optional()?;

    let Some((path_from, metadata, reversible)) = row else {
        return Ok(None);
    };
    if !reversible {
        return Ok(None);
    }
    let parsed: TrashMetadata = match serde_json::from_str(&metadata) {
        Ok(m) => m,
        Err(_) => return Ok(None),
    };
    Ok(Some((
        path_from,
        TrashHandle {
            kind: parsed.kind,
            token: parsed.token,
        },
    )))
}

fn mark_removed(conn: &Connection, path: &str, now: i64) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE files SET removed_at = ?1 WHERE path = ?2",
        rusqlite::params![now, path],
    )?;
    Ok(())
}

fn clear_removed(conn: &Connection, path: &str, now: i64) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE files SET removed_at = NULL, last_seen = ?1 WHERE path = ?2",
        rusqlite::params![now, path],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use atlas_db::queries::{upsert_file, upsert_volume};
    use atlas_db::{apply_migrations, open_in_memory, FileRow, VolumeRow};
    use atlas_platform::{PlatformError, Volume};
    use std::sync::Mutex;

    fn make_conn() -> Connection {
        let mut c = open_in_memory().expect("open");
        apply_migrations(&mut c).expect("migrate");
        c
    }

    fn seed_file(conn: &Connection, path: &str) {
        let tx = conn.unchecked_transaction().unwrap();
        upsert_volume(
            &tx,
            &VolumeRow {
                id: "vol:test".into(),
                label: None,
                fs_type: None,
                mount: "C:\\".into(),
                total_bytes: None,
                first_seen: 0,
                last_seen: 0,
            },
        )
        .unwrap();
        upsert_file(
            &tx,
            &FileRow {
                path: path.to_string(),
                parent: "C:\\r".into(),
                name: path.rsplit(['\\', '/']).next().unwrap_or(path).to_string(),
                extension: None,
                size_bytes: 10,
                created_at: Some(1),
                modified_at: Some(1),
                accessed_at: Some(1),
                hash_blake3: None,
                hash_size: None,
                category: Some("Other".into()),
                is_dir: false,
                is_hidden: false,
                is_symlink: false,
                volume_id: "vol:test".into(),
                first_seen: 0,
                last_seen: 0,
                removed_at: None,
            },
        )
        .unwrap();
        tx.commit().unwrap();
    }

    /// A fake `PlatformFs` so these tests never touch the real Recycle Bin.
    /// Trashing just records the path; restoring hands the same path back.
    #[derive(Debug, Default)]
    struct FakePlatform {
        trashed: Mutex<Vec<String>>,
        fail_send: Mutex<Option<String>>,
    }

    impl PlatformFs for FakePlatform {
        fn list_volumes(&self) -> atlas_platform::Result<Vec<Volume>> {
            Ok(vec![])
        }
        fn is_hidden(&self, _path: &std::path::Path) -> atlas_platform::Result<bool> {
            Ok(false)
        }
        fn is_system(&self, _path: &std::path::Path) -> atlas_platform::Result<bool> {
            Ok(false)
        }
        fn send_to_trash(&self, path: &std::path::Path) -> atlas_platform::Result<TrashHandle> {
            let fail_message = self.fail_send.lock().unwrap().clone();
            if let Some(msg) = fail_message {
                return Err(PlatformError::Api(msg));
            }
            let path_str = path.to_string_lossy().into_owned();
            self.trashed.lock().unwrap().push(path_str.clone());
            Ok(TrashHandle {
                kind: "os-trash".to_string(),
                token: serde_json::to_string(&path_str).unwrap(),
            })
        }
        fn restore_from_trash(
            &self,
            handle: &TrashHandle,
        ) -> atlas_platform::Result<std::path::PathBuf> {
            let path_str: String = serde_json::from_str(&handle.token).unwrap();
            Ok(std::path::PathBuf::from(path_str))
        }
    }

    #[test]
    fn trash_paths_logs_action_and_marks_removed() {
        let conn = make_conn();
        seed_file(&conn, "C:\\Users\\me\\Desktop\\dup.txt");
        crate::safety::seed_defaults(&conn, 0).unwrap();
        let platform = FakePlatform::default();

        let outcomes = trash_paths(
            &conn,
            &platform,
            &["C:\\Users\\me\\Desktop\\dup.txt".to_string()],
            100,
        )
        .unwrap();

        assert!(outcomes[0].ok);
        assert!(outcomes[0].action_id.is_some());

        let removed_at: Option<i64> = conn
            .query_row(
                "SELECT removed_at FROM files WHERE path = ?1",
                rusqlite::params!["C:\\Users\\me\\Desktop\\dup.txt"],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(removed_at, Some(100));
    }

    #[test]
    fn trash_paths_blocks_protected_paths() {
        let conn = make_conn();
        crate::safety::seed_defaults(&conn, 0).unwrap();
        let platform = FakePlatform::default();

        // A real protected prefix on whatever OS this runs on, not a
        // hardcoded Windows path: the per-OS default lists (ADR 0010) mean a
        // Windows-only literal here would pass on Windows and silently no-op
        // (never actually block anything) on macOS or Linux CI.
        let protected_path = format!(
            "{}/system32/notepad.exe",
            crate::safety::a_default_protected_prefix()
        );
        let outcomes = trash_paths(&conn, &platform, &[protected_path], 100).unwrap();

        assert!(!outcomes[0].ok);
        assert!(outcomes[0].action_id.is_none());
        assert!(platform.trashed.lock().unwrap().is_empty());
    }

    #[test]
    fn trash_paths_reports_platform_errors_without_logging() {
        let conn = make_conn();
        seed_file(&conn, "C:\\Users\\me\\Desktop\\locked.txt");
        crate::safety::seed_defaults(&conn, 0).unwrap();
        let platform = FakePlatform::default();
        *platform.fail_send.lock().unwrap() = Some("access denied".to_string());

        let outcomes = trash_paths(
            &conn,
            &platform,
            &["C:\\Users\\me\\Desktop\\locked.txt".to_string()],
            100,
        )
        .unwrap();

        assert!(!outcomes[0].ok);
        assert!(outcomes[0]
            .reason
            .as_ref()
            .unwrap()
            .contains("access denied"));

        let removed_at: Option<i64> = conn
            .query_row(
                "SELECT removed_at FROM files WHERE path = ?1",
                rusqlite::params!["C:\\Users\\me\\Desktop\\locked.txt"],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(removed_at, None, "failed trash must not mark removed");
    }

    #[test]
    fn restore_action_reverses_a_trash_and_clears_removed() {
        let conn = make_conn();
        seed_file(&conn, "C:\\Users\\me\\Desktop\\dup.txt");
        crate::safety::seed_defaults(&conn, 0).unwrap();
        let platform = FakePlatform::default();

        let outcomes = trash_paths(
            &conn,
            &platform,
            &["C:\\Users\\me\\Desktop\\dup.txt".to_string()],
            100,
        )
        .unwrap();
        let action_id = outcomes[0].action_id.unwrap();

        let restore = restore_action(&conn, &platform, action_id, 200).unwrap();
        assert!(restore.ok);
        assert_eq!(
            restore.restored_path.as_deref(),
            Some("C:\\Users\\me\\Desktop\\dup.txt")
        );

        let removed_at: Option<i64> = conn
            .query_row(
                "SELECT removed_at FROM files WHERE path = ?1",
                rusqlite::params!["C:\\Users\\me\\Desktop\\dup.txt"],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(removed_at, None);
    }

    #[test]
    fn a_folder_that_still_has_contents_on_disk_is_never_trashed() {
        // The index never sees hidden files or skipped folders, so a folder
        // it thinks is empty can still hold real data (a real case: a folder
        // whose only children were `.aws` and `.azure`).
        let conn = make_conn();
        crate::safety::seed_defaults(&conn, 0).unwrap();
        let platform = FakePlatform::default();
        // Not the OS temp dir: on macOS that is /var/folders/..., which
        // really lives under the protected /private, so the guardrail
        // (correctly) refuses it before the emptiness check is reached. The
        // crate's own directory is ordinary user space on every CI runner.
        let dir = tempfile::Builder::new()
            .prefix("trash-emptiness-test")
            .tempdir_in(env!("CARGO_MANIFEST_DIR"))
            .unwrap();
        let looks_empty = dir.path().join("only-hidden");
        std::fs::create_dir(&looks_empty).unwrap();
        std::fs::write(looks_empty.join(".secret"), b"x").unwrap();
        let truly_empty = dir.path().join("empty");
        std::fs::create_dir(&truly_empty).unwrap();

        let outcomes = trash_paths(
            &conn,
            &platform,
            &[
                looks_empty.to_string_lossy().into_owned(),
                truly_empty.to_string_lossy().into_owned(),
            ],
            100,
        )
        .unwrap();

        assert!(
            !outcomes[0].ok,
            "a folder with hidden contents must be left alone"
        );
        assert!(outcomes[0].reason.as_deref().unwrap().contains("not empty"));
        assert!(
            outcomes[1].ok,
            "a genuinely empty folder is still trashable"
        );
        let trashed = platform.trashed.lock().unwrap().clone();
        assert_eq!(trashed.len(), 1);
        assert!(trashed[0].ends_with("empty"));
    }

    #[test]
    fn a_restored_item_cannot_be_restored_twice_and_leaves_the_recent_list() {
        let conn = make_conn();
        seed_file(&conn, "C:\\Users\\me\\Desktop\\dup.txt");
        crate::safety::seed_defaults(&conn, 0).unwrap();
        let platform = FakePlatform::default();
        let outcomes = trash_paths(
            &conn,
            &platform,
            &["C:\\Users\\me\\Desktop\\dup.txt".to_string()],
            100,
        )
        .unwrap();
        let action_id = outcomes[0].action_id.unwrap();
        assert_eq!(list_recent_trash_actions(&conn, 10).unwrap().len(), 1);

        assert!(restore_action(&conn, &platform, action_id, 200).unwrap().ok);
        assert!(
            list_recent_trash_actions(&conn, 10).unwrap().is_empty(),
            "a restored item is no longer in the trash, so it must not be offered again"
        );
        let second = restore_action(&conn, &platform, action_id, 300).unwrap();
        assert!(!second.ok, "restoring the same item twice must be refused");
    }

    #[test]
    fn restore_action_on_unknown_id_reports_failure_not_panic() {
        let conn = make_conn();
        let platform = FakePlatform::default();
        let restore = restore_action(&conn, &platform, 999, 100).unwrap();
        assert!(!restore.ok);
    }

    #[test]
    fn list_recent_trash_actions_orders_newest_first() {
        let conn = make_conn();
        seed_file(&conn, "C:\\Users\\me\\Desktop\\a.txt");
        seed_file(&conn, "C:\\Users\\me\\Desktop\\b.txt");
        crate::safety::seed_defaults(&conn, 0).unwrap();
        let platform = FakePlatform::default();

        trash_paths(
            &conn,
            &platform,
            &["C:\\Users\\me\\Desktop\\a.txt".to_string()],
            100,
        )
        .unwrap();
        trash_paths(
            &conn,
            &platform,
            &["C:\\Users\\me\\Desktop\\b.txt".to_string()],
            200,
        )
        .unwrap();

        let recent = list_recent_trash_actions(&conn, 10).unwrap();
        assert_eq!(recent.len(), 2);
        assert_eq!(
            recent[0].path_from.as_deref(),
            Some("C:\\Users\\me\\Desktop\\b.txt")
        );
        assert_eq!(
            recent[1].path_from.as_deref(),
            Some("C:\\Users\\me\\Desktop\\a.txt")
        );
    }
}
