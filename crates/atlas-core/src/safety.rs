//! Guardrails consulted before any destructive operation.
//!
//! This is deliberately narrow: it answers "is this path protected?" against
//! the `protected_paths` table (migration 0001). It does not know about
//! trash, undo, or the UI confirmation flow; those are `actions`'s job. See
//! ADR 0004 for why this is a separate concern from `SkipRules`.

use rusqlite::Connection;
use serde::{Deserialize, Serialize};

/// Default protected prefixes seeded on first run. Mirrors
/// `SkipRules::default()`'s system paths, but this list is enforced at
/// delete/move time rather than at scan time, and is user-editable in the
/// `protected_paths` table (seeding never overwrites existing rows).
///
/// One list per OS: Windows, macOS, and Linux each own their filesystem
/// layout, so there is no single prefix set that means anything on all
/// three. See ADR 0010 for what is deliberately left out (per-user trash
/// folders need a runtime home-directory lookup, not a `const` list; that is
/// layered in separately by `seed_defaults` below).
#[cfg(windows)]
const DEFAULT_PROTECTED_PREFIXES: &[(&str, &str)] = &[
    ("C:\\Windows", "Windows system directory"),
    ("C:\\Program Files", "installed applications"),
    ("C:\\Program Files (x86)", "installed applications"),
    ("C:\\ProgramData", "shared application data"),
    ("C:\\$Recycle.Bin", "the Recycle Bin itself"),
    ("C:\\System Volume Information", "Windows system directory"),
];

#[cfg(target_os = "macos")]
const DEFAULT_PROTECTED_PREFIXES: &[(&str, &str)] = &[
    ("/System", "macOS system directory"),
    ("/Library", "shared application support data"),
    ("/private", "macOS system directory"),
    ("/usr", "macOS system directory"),
    ("/bin", "macOS system directory"),
    ("/sbin", "macOS system directory"),
    ("/Applications", "installed applications"),
];

#[cfg(target_os = "linux")]
const DEFAULT_PROTECTED_PREFIXES: &[(&str, &str)] = &[
    ("/usr", "Linux system directory"),
    ("/bin", "Linux system directory"),
    ("/sbin", "Linux system directory"),
    ("/lib", "Linux system directory"),
    ("/lib64", "Linux system directory"),
    ("/etc", "Linux system configuration"),
    ("/boot", "Linux boot files"),
    ("/proc", "Linux virtual filesystem"),
    ("/sys", "Linux virtual filesystem"),
    ("/dev", "Linux device files"),
    ("/opt", "installed applications"),
    ("/snap", "installed snap applications"),
];

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
const DEFAULT_PROTECTED_PREFIXES: &[(&str, &str)] = &[];

/// Insert the default protected prefixes if they are not already present.
///
/// Safe (and intended) to call on every startup. This is self-healing by
/// design: if a default row is missing, whether because this is a first run
/// or because something deleted it, it comes back. Protected paths guard
/// against destroying the operating system, so "a row went missing" must
/// never quietly downgrade to "that system directory is unprotected" -
/// re-seeding is the safer failure mode. Rows that still exist (including
/// ones a user has edited the reason/timestamp on) are left untouched.
///
/// Also seeds the current user's OS trash folder (macOS `~/.Trash`, Linux
/// `~/.local/share/Trash`) when the home directory can be resolved at
/// runtime, since that is not knowable at compile time the way the rest of
/// `DEFAULT_PROTECTED_PREFIXES` is. Windows does not need this: its trash is
/// the single machine-wide `C:\$Recycle.Bin` already in the const list.
pub fn seed_defaults(conn: &Connection, now: i64) -> rusqlite::Result<()> {
    for (path, reason) in DEFAULT_PROTECTED_PREFIXES {
        conn.execute(
            "INSERT OR IGNORE INTO protected_paths (path, reason, added_at) VALUES (?1, ?2, ?3)",
            rusqlite::params![path, reason, now],
        )?;
    }
    if let Some(trash) = user_trash_dir() {
        conn.execute(
            "INSERT OR IGNORE INTO protected_paths (path, reason, added_at) VALUES (?1, ?2, ?3)",
            rusqlite::params![trash.to_string_lossy(), "the user's own trash folder", now],
        )?;
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn user_trash_dir() -> Option<std::path::PathBuf> {
    dirs::home_dir().map(|h| h.join(".Trash"))
}

#[cfg(target_os = "linux")]
fn user_trash_dir() -> Option<std::path::PathBuf> {
    dirs::home_dir().map(|h| h.join(".local/share/Trash"))
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
const fn user_trash_dir() -> Option<std::path::PathBuf> {
    None
}

/// A real protected prefix on whatever OS this is running on, for tests
/// elsewhere in the crate (e.g. `actions.rs`) that need "a path the
/// guardrail definitely blocks" without hardcoding one platform's paths.
#[cfg(test)]
pub(crate) const fn a_default_protected_prefix() -> &'static str {
    DEFAULT_PROTECTED_PREFIXES[0].0
}

/// The outcome of a guardrail check for one path.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuardrailDecision {
    pub path: String,
    pub allowed: bool,
    pub reason: Option<String>,
}

/// Check every path in `paths` against the guardrails. Returns one decision
/// per input path, in the same order, carrying the caller's original path
/// string.
///
/// Two independent checks, both against a *normalized* form of each path
/// (see `normalize_for_guardrail`), never the raw string: Windows treats
/// `C:/Windows/x`, `C:\\Windows\\x` and `C:\Temp\..\Windows\x` as the same
/// file as `C:\Windows\x`, so a plain string-prefix test on the raw input is
/// trivially sidestepped by an equivalent spelling.
///
/// - **Protected prefixes** (`protected_paths` table): the path and
///   everything under it is off limits (`C:\Windows`, ...).
/// - **Protected exact folders** (computed at call time, see
///   `exact_protected_folders`): the user's home and well-known folders
///   (Desktop, Documents, Downloads, Pictures, Videos, Music) and every scan
///   root the user chose to map. The folder itself can never be trashed;
///   its contents still can. This is ADR 0004's "user profile roots, never
///   the leaves".
pub fn check_paths(
    conn: &Connection,
    paths: &[String],
) -> rusqlite::Result<Vec<GuardrailDecision>> {
    let prefixes = load_protected_prefixes(conn)?;
    let exact = exact_protected_folders(conn)?;
    Ok(paths
        .iter()
        .map(|path| {
            let normalized = normalize_for_guardrail(path);
            let blocked = exact
                .iter()
                .find(|(folder, _)| same_path(&normalized, folder))
                .or_else(|| {
                    prefixes
                        .iter()
                        .find(|(prefix, _)| path_has_prefix(&normalized, prefix))
                });
            match blocked {
                Some((_, reason)) => GuardrailDecision {
                    path: path.clone(),
                    allowed: false,
                    reason: Some(reason.clone()),
                },
                None => GuardrailDecision {
                    path: path.clone(),
                    allowed: true,
                    reason: None,
                },
            }
        })
        .collect())
}

fn load_protected_prefixes(conn: &Connection) -> rusqlite::Result<Vec<(String, String)>> {
    let mut stmt = conn.prepare("SELECT path, reason FROM protected_paths")?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
    rows.collect()
}

/// Folders that must never be trashed *as a whole*, normalized, each with a
/// user-facing reason: the user's home plus its well-known subfolders, and
/// every root the user chose to scan. Computed per call rather than seeded
/// into `protected_paths`, since that table's semantics are "this prefix
/// and everything under it", which would wrongly freeze the contents too.
fn exact_protected_folders(conn: &Connection) -> rusqlite::Result<Vec<(String, String)>> {
    let known = [
        ("home", dirs::home_dir()),
        ("Desktop", dirs::desktop_dir()),
        ("Documents", dirs::document_dir()),
        ("Downloads", dirs::download_dir()),
        ("Pictures", dirs::picture_dir()),
        ("Videos", dirs::video_dir()),
        ("Music", dirs::audio_dir()),
    ];
    let mut folders: Vec<(String, String)> = known
        .into_iter()
        .filter_map(|(label, dir)| {
            dir.map(|d| {
                (
                    normalize_for_guardrail(&d.to_string_lossy()),
                    format!("your {label} folder itself (its contents can still be cleaned up)"),
                )
            })
        })
        .collect();

    let mut stmt = conn.prepare("SELECT DISTINCT root FROM scans")?;
    let roots = stmt.query_map([], |r| r.get::<_, String>(0))?;
    for root in roots {
        folders.push((
            normalize_for_guardrail(&root?),
            "a folder you chose to map (its contents can still be cleaned up)".to_string(),
        ));
    }
    Ok(folders)
}

/// The form of `path` every guardrail comparison uses.
///
/// Existing paths are canonicalized by the OS (resolving `.`/`..`, mixed or
/// doubled separators, 8.3 short names, symlinks and junctions to their real
/// target), with Windows' `\\?\` verbatim prefix stripped back off so the
/// result compares against ordinary `C:\...` prefixes. Paths that do not
/// exist (nothing to trash, but still worth a correct answer) are normalized
/// lexically: separators unified and `.`/`..` resolved.
#[must_use]
pub fn normalize_for_guardrail(path: &str) -> String {
    if let Ok(canonical) = std::fs::canonicalize(path) {
        return strip_verbatim_prefix(&canonical.to_string_lossy());
    }
    let mut out = std::path::PathBuf::new();
    for component in std::path::Path::new(path).components() {
        match component {
            std::path::Component::ParentDir => {
                out.pop();
            }
            std::path::Component::CurDir => {}
            other => out.push(other.as_os_str()),
        }
    }
    out.to_string_lossy().into_owned()
}

fn strip_verbatim_prefix(path: &str) -> String {
    path.strip_prefix(r"\\?\UNC\").map_or_else(
        || path.strip_prefix(r"\\?\").unwrap_or(path).to_string(),
        |unc| format!(r"\\{unc}"),
    )
}

/// Exact path equality under the same case rules as `path_has_prefix`,
/// ignoring a trailing separator.
fn same_path(a: &str, b: &str) -> bool {
    let a = a.trim_end_matches(['\\', '/']);
    let b = b.trim_end_matches(['\\', '/']);
    a.len() == b.len() && path_has_prefix(a, b)
}

/// Windows and macOS filesystems are case-insensitive by default, so a
/// protected prefix must match regardless of case. Linux filesystems are
/// case-sensitive, so `/USR` and `/usr` are genuinely different paths there
/// and must not be conflated.
#[cfg(not(target_os = "linux"))]
fn path_has_prefix(haystack: &str, needle: &str) -> bool {
    if haystack.len() < needle.len() {
        return false;
    }
    let chars_match = haystack
        .chars()
        .zip(needle.chars())
        .all(|(a, b)| a.eq_ignore_ascii_case(&b));
    chars_match && is_path_boundary(haystack, needle.len())
}

#[cfg(target_os = "linux")]
fn path_has_prefix(haystack: &str, needle: &str) -> bool {
    haystack.starts_with(needle) && is_path_boundary(haystack, needle.len())
}

/// True when byte offset `len` in `haystack` is a real path-component
/// boundary: the end of the string, or immediately followed by a path
/// separator. Every `needle` this is called with (`DEFAULT_PROTECTED_PREFIXES`
/// and rows loaded from `protected_paths`) is a plain-ASCII path, so a
/// successful char-by-char prefix match above always consumes exactly
/// `needle.len()` bytes of `haystack`, making this byte index safe to use
/// directly without re-checking a UTF-8 char boundary.
///
/// Without this, a plain string-prefix check would treat "C:\Windows" as a
/// prefix of the unrelated "C:\WindowsOld", incorrectly blocking a folder
/// that merely shares characters with a protected path rather than actually
/// being inside it.
fn is_path_boundary(haystack: &str, len: usize) -> bool {
    matches!(haystack.as_bytes().get(len), None | Some(b'\\' | b'/'))
}

#[cfg(test)]
mod tests {
    use super::*;
    use atlas_db::{apply_migrations, open_in_memory};

    fn make_conn() -> Connection {
        let mut c = open_in_memory().expect("open");
        apply_migrations(&mut c).expect("migrate");
        c
    }

    fn a_protected_prefix() -> &'static str {
        a_default_protected_prefix()
    }

    #[test]
    fn seeding_twice_does_not_duplicate() {
        let conn = make_conn();
        seed_defaults(&conn, 1).unwrap();
        let count_after_first: i64 = conn
            .query_row("SELECT COUNT(*) FROM protected_paths", [], |r| r.get(0))
            .unwrap();
        seed_defaults(&conn, 2).unwrap();
        let count_after_second: i64 = conn
            .query_row("SELECT COUNT(*) FROM protected_paths", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count_after_first, count_after_second);
    }

    #[test]
    fn blocks_paths_under_protected_prefixes() {
        let conn = make_conn();
        seed_defaults(&conn, 1).unwrap();
        let prefix = a_protected_prefix();
        let decisions = check_paths(&conn, &[format!("{prefix}/some/inner/file")]).unwrap();
        assert!(!decisions[0].allowed);
        assert!(decisions[0].reason.is_some());
    }

    #[test]
    fn does_not_match_an_unrelated_path_that_shares_prefix_characters() {
        // A folder like "C:\WindowsOld" or "/usr2" merely starts with the
        // same characters as a protected prefix; it is not actually inside
        // it, and a plain string-prefix check would wrongly treat it as
        // protected.
        let conn = make_conn();
        seed_defaults(&conn, 1).unwrap();
        let prefix = a_protected_prefix();
        let decisions = check_paths(&conn, &[format!("{prefix}Old/file.txt")]).unwrap();
        assert!(
            decisions[0].allowed,
            "a path merely sharing prefix characters must not be blocked"
        );
    }

    #[test]
    fn allows_paths_outside_protected_prefixes() {
        let conn = make_conn();
        seed_defaults(&conn, 1).unwrap();
        let decisions = check_paths(
            &conn,
            &["definitely-not-a-protected-path/notes.txt".to_string()],
        )
        .unwrap();
        assert!(decisions[0].allowed);
        assert!(decisions[0].reason.is_none());
    }

    #[test]
    fn seeding_restores_a_deleted_default_because_safety_first() {
        // A missing protection row for a system directory must never
        // silently stay missing: re-seeding heals it back rather than
        // trusting whatever deleted it (accident or bug) was intentional.
        let conn = make_conn();
        seed_defaults(&conn, 1).unwrap();
        let prefix = a_protected_prefix();
        conn.execute("DELETE FROM protected_paths WHERE path = ?1", [prefix])
            .unwrap();
        seed_defaults(&conn, 2).unwrap();
        let decisions = check_paths(&conn, &[format!("{prefix}/thing.txt")]).unwrap();
        assert!(!decisions[0].allowed, "default protection should self-heal");
    }

    #[test]
    fn parent_dir_traversal_cannot_sidestep_a_protected_prefix() {
        let conn = make_conn();
        seed_defaults(&conn, 1).unwrap();
        let prefix = a_protected_prefix();
        // Lexically this is inside the protected prefix even though the raw
        // string starts with an unrelated-looking segment.
        let sneaky = format!("{prefix}/not-a-real-dir/../inner/file.txt");
        let decisions = check_paths(&conn, &[sneaky]).unwrap();
        assert!(!decisions[0].allowed);
    }

    #[cfg(windows)]
    #[test]
    fn equivalent_windows_spellings_of_a_protected_path_are_blocked() {
        // Windows resolves all of these to C:\Windows\notepad.exe. Before
        // normalization, only the first was caught: the guardrail was a raw
        // string-prefix test.
        let conn = make_conn();
        seed_defaults(&conn, 1).unwrap();
        let spellings = [
            r"C:\Windows\notepad.exe".to_string(),
            "C:/Windows/notepad.exe".to_string(),
            r"C:\\Windows\\notepad.exe".to_string(),
            r"c:\windows\NOTEPAD.EXE".to_string(),
            r"C:\Windows\System32\..\notepad.exe".to_string(),
        ];
        for decision in check_paths(&conn, &spellings).unwrap() {
            assert!(!decision.allowed, "{} must be blocked", decision.path);
        }
    }

    #[test]
    fn equivalent_spellings_of_an_existing_folder_normalize_to_one_path() {
        // Scan roots are normalized with this before walking, so one folder
        // spelled two ways is never indexed twice.
        let dir = tempfile::tempdir().unwrap();
        let plain = dir.path().to_string_lossy().into_owned();
        let with_dot = format!("{plain}/./");
        let via_parent = format!(
            "{plain}/../{}",
            dir.path().file_name().unwrap().to_string_lossy()
        );
        let canonical = normalize_for_guardrail(&plain);
        assert_eq!(normalize_for_guardrail(&with_dot), canonical);
        assert_eq!(normalize_for_guardrail(&via_parent), canonical);
        assert!(
            !canonical.starts_with(r"\\?\"),
            "verbatim prefix must be stripped"
        );
    }

    #[cfg(windows)]
    #[test]
    fn a_drive_root_keeps_its_separator() {
        // "C:" alone means "the current directory on drive C"; a scan root
        // must stay "C:\".
        assert_eq!(normalize_for_guardrail(r"C:\"), r"C:\");
    }

    #[test]
    fn home_folder_itself_is_protected_but_its_contents_are_not() {
        let conn = make_conn();
        seed_defaults(&conn, 1).unwrap();
        let home = dirs::home_dir().expect("home dir resolves on CI and dev machines");
        let child = home.join("file-atlas-guardrail-test-child.txt");
        let decisions = check_paths(
            &conn,
            &[
                home.to_string_lossy().into_owned(),
                child.to_string_lossy().into_owned(),
            ],
        )
        .unwrap();
        assert!(
            !decisions[0].allowed,
            "home folder itself must be protected"
        );
        assert!(
            decisions[1].allowed,
            "a file inside home must stay trashable"
        );
    }

    #[test]
    fn a_scan_root_itself_is_protected_but_its_contents_are_not() {
        let conn = make_conn();
        seed_defaults(&conn, 1).unwrap();
        conn.execute(
            "INSERT INTO scans (root, started_at, status) VALUES ('/mapped/root', 1, 'completed')",
            [],
        )
        .unwrap();
        let decisions = check_paths(
            &conn,
            &[
                "/mapped/root".to_string(),
                "/mapped/root/old.zip".to_string(),
            ],
        )
        .unwrap();
        assert!(
            !decisions[0].allowed,
            "the mapped root itself must be protected"
        );
        assert!(decisions[1].allowed, "its contents must stay trashable");
    }

    #[test]
    fn preserves_input_order() {
        let conn = make_conn();
        seed_defaults(&conn, 1).unwrap();
        let prefix = a_protected_prefix();
        let decisions = check_paths(
            &conn,
            &[
                "unrelated/a.txt".to_string(),
                format!("{prefix}/b.txt"),
                "unrelated/c.txt".to_string(),
            ],
        )
        .unwrap();
        assert_eq!(decisions.len(), 3);
        assert!(decisions[0].allowed);
        assert!(!decisions[1].allowed);
        assert!(decisions[2].allowed);
    }

    #[cfg(not(target_os = "linux"))]
    #[test]
    fn prefix_matching_is_case_insensitive_on_windows_and_macos() {
        let conn = make_conn();
        seed_defaults(&conn, 1).unwrap();
        let prefix = a_protected_prefix();
        let shouted = prefix.to_uppercase();
        let decisions = check_paths(&conn, &[format!("{shouted}/thing")]).unwrap();
        assert!(!decisions[0].allowed);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn prefix_matching_is_case_sensitive_on_linux() {
        let conn = make_conn();
        seed_defaults(&conn, 1).unwrap();
        let prefix = a_protected_prefix();
        let shouted = prefix.to_uppercase();
        // Different case means a genuinely different path on a case-sensitive
        // filesystem, so this must NOT be treated as protected.
        let decisions = check_paths(&conn, &[format!("{shouted}/thing")]).unwrap();
        assert!(decisions[0].allowed);
    }
}
