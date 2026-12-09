# ADR 0015: Safety pipeline corrections from real-machine verification

- Status: Accepted (amends ADR 0004, ADR 0006 and ADR 0008)
- Date: 2026-12-08
- Deciders: AhmedIrfan7

## Context

Every safety claim in ADR 0004 and ADR 0006 was re-tested end to end on a fresh Windows 11 install with a real 12,000-file / 258 GB index, driving the running app itself rather than only the unit tests. Six real defects came out of it. Each one is small in code, and each one quietly broke a promise the earlier ADRs make.

### 1. Undo never worked on a default Windows install

`trash::os_limited::list()` reports Recycle Bin items by their **shell display name**, which follows Explorer's "Hide extensions for known file types" setting, on by default. `report.pdf` is listed as `report`. `send_to_trash` looked the item up by its full name right after deleting it, found nothing, and reported failure. The file was already in the Recycle Bin, but no `actions_log` row was written and no undo was offered. The ignored integration test ADR 0006 cites passed on the original development machine (extensions shown) and fails on a default install. Worse, the crate's `restore_all` moves an item back under that same display name, so even a successful lookup would have restored `report.pdf` as `report`.

**Fix:** the handle now records the trash's own unique id for the item (on Windows the `$Recycle.Bin\...\$R...` path) and restores by id, which also closes ADR 0006's "two same-named files deleted in the same second" race. Name matching accepts the display name with or without its extension (old v1.0.0 handles still restore). The restore always uses the real recorded file name, and refuses to overwrite a file that already exists at the original path.

### 2. The guardrail was a raw string-prefix test

`C:/Windows/notepad.exe`, `C:\\Windows\\notepad.exe` and `C:\Temp\..\Windows\notepad.exe` all name the same file as `C:\Windows\notepad.exe`, and all passed `check_paths`; only Windows' own permissions stopped them. **Fix:** every path is normalized before checking: canonicalized by the OS when it exists (resolving `.`/`..`, separators, 8.3 names, symlinks and junctions, with the `\\?\` prefix stripped), lexically otherwise.

### 3. Profile roots were not actually protected

ADR 0004 says the user profile roots are seeded as protected ("never the leaves"). They were not; only system directories were. Combined with defect 4, an empty Music or Videos library folder was suggested as a high-confidence "empty folder", pre-selected for deletion. **Fix:** `check_paths` also refuses, as _exact_ paths only, the home folder, its well-known folders (Desktop, Documents, Downloads, Pictures, Videos, Music) and every scan root the user chose. Their contents stay trashable. This is computed per call, not seeded into `protected_paths`, because that table means "this prefix and everything under it". The empty-folders rule also skips scan roots.

### 4. "Empty" folders were not always empty

The index never contains hidden files or skipped directories (`.git`, `node_modules`, ...; ADR 0004), so "no indexed children" is not "empty". On the real index, 11 of the 192 folders the rule pre-selected under "Removing them is always safe" held data on disk, one of them `.aws` and `.azure` credential folders. **Fix:** the execute step (`trash_paths`) re-checks every directory on disk and refuses any that still has contents (or cannot be read), whatever feature asked. The rule stays a pure SQL read as ADR 0007 requires; its copy no longer claims "always safe".

### 5. A cancelled rescan deleted files from the index

The end-of-scan sweep marks every row under the root that the scan did not touch as removed. It also ran when the walk was cancelled or ended abnormally, so every file in the unvisited part of the tree vanished from every view until the next full scan. **Fix:** the sweep only runs when the walk reached the end of the tree.

### 6. A stale content hash outlived an edit

Rescans upsert every row but never touched `hash_blake3`. Edit one of two duplicates and the Duplicates view kept calling them identical, and offered to delete one of two now-different files. **Fix:** the upsert drops the hash when size or modification time changed; the next hash pass recomputes it. `hash_size` now records the size that was hashed.

Three related corrections ride along:

- **Scan roots are normalized before walking.** Every row's path is built from the root string it was walked under, so the same folder passed as `D:\x` and `D:\\x` (or with different case, a trailing separator, `..`) was indexed twice and every total doubled; this happened for real during verification. Roots now go through the same normalization as the guardrail, and duplicates are dropped, before a scan starts.
- **Recently deleted** lists only items that are still in the trash: a successful restore marks its row non-reversible, so the same item cannot be "restored" twice. The UI now reports per-item results (moved, left alone and why) instead of announcing the requested count as moved.
- **Storage map aggregation (ADR 0008)** claimed its `LIKE 'folder\%'` prefix scan used the `path` index. It could not: SQLite's case-insensitive `LIKE` needs a `COLLATE NOCASE` index for that, so every drill-down was a full table scan per child. It now selects descendants with a half-open range on `path` (`folder\` <= path < `folder]`), which the planner answers with an index seek, proven by a test that reads `EXPLAIN QUERY PLAN`. The range is literal, so `%`/`_` need no escaping, and it works with `/` paths too.

## Consequences

Positive:

- Each fixed promise now has a regression test written against the failure that was actually observed. The Recycle Bin round trip passes on a default Windows install.
- Defense in depth is real: the execute step refuses dangerous targets regardless of which feature produced the request.

Negative / accepted limitations:

- Protecting well-known folders relies on the `dirs` crate resolving them (including OneDrive-redirected ones); an unusual redirection it cannot see falls back to the scan-root and emptiness checks.
- Canonicalizing resolves junctions to their target, so a path reached through a junction into a protected directory is (correctly) refused even though its spelling looks harmless. On macOS this includes `/var`, `/tmp` and `/etc`, which are symlinks into the protected `/private`: their contents (including the per-user temp directory under `/var/folders`) are now refused, where before they slipped past the string check. CI caught this on its first macOS run; a test that used the OS temp directory as "ordinary user space" now uses the crate directory instead.

## Related work

- `crates/atlas-platform/src/trash_common.rs`
- `crates/atlas-core/src/{safety,actions,indexer,storage_map}.rs`, `crates/atlas-db/src/queries.rs`
- `crates/atlas-recommender/src/rules.rs`
- `apps/desktop/src/lib/outcomes.ts`, `DuplicatesView.tsx`, `CleanupView.tsx`
- ADR 0004, ADR 0006, ADR 0007, ADR 0008
