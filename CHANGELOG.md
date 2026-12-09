# Changelog

All notable changes to File Mind (named File Atlas through v1.0.0) will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html) once it reaches v1.0.0.

## [Unreleased]

Hardening from an end-to-end verification of the running app on a fresh Windows 11 install with a real 12,000-file index. Decisions recorded in ADR 0013, ADR 0014 and ADR 0015.

### Fixed

- **Undo never worked on a default Windows install.** The Recycle Bin listing reports Explorer display names, which drop the extension when extensions are hidden (the Windows default), so every trash failed its post-delete lookup: no undo entry, and the file stayed "live" in the index. Trash handles now record the Recycle Bin's own item id and restore by it, under the real file name.
- **Delete guardrail could be sidestepped by an equivalent path spelling** (`C:/Windows/...`, doubled separators, `..`). Paths are normalized before every check.
- **The home folder, its well-known folders and scan roots can no longer be trashed themselves** (their contents still can), as ADR 0004 always intended.
- **"Empty folders" could hold real data.** Folders containing only hidden files or skipped directories (`.git`, `node_modules`, ...) were suggested as "always safe" and pre-selected; on a real index this included a folder holding `.aws` and `.azure`. Folders are now re-checked on disk at execution, and scan roots are never suggested.
- **A cancelled rescan marked every not-yet-visited file as removed.** The removal sweep now only runs after a complete walk.
- **The same folder spelled two ways was indexed twice** (doubling every total). Scan roots are normalized to one canonical path, and de-duplicated, before walking.
- **A stale content hash survived edits**, so Duplicates could offer to delete one of two files that were no longer identical. Rescans now drop the hash of any file whose size or modification time changed.
- **The window froze during AI queries, hash passes and index builds.** Commands now run off the main thread, and background jobs hold the database lock per step instead of for their whole run.
- **Delete and restore results were misreported.** The UI announced the number of items _requested_; it now reports what actually moved, what was left alone and why, and restore failures. Restored items leave "Recently deleted" and cannot be restored twice.
- **"Ask in plain English" rarely translated anything** with the small local models it targets, including the UI's own placeholder example. Translation is now built-in rules first, the model second with per-token repair, and model free text must come from the user's own words.
- Storage map folder sizes used a `LIKE` query that could not use the `path` index (a full table scan per child folder); now an index range seek, which also handles `/`-separated paths.
- Search kept showing a stale error after the query became valid again; the AI settings "Save" reverted a just-changed chat model; "Add more folders" had no way back; the scanning screen briefly showed the previous scan's progress; a fast double-click on "Build search index" failed silently.
- Release builds now write the structured JSON log file `docs/ARCHITECTURE.md` describes (they previously logged only to a console that release builds do not have), including panics with a backtrace.

### Changed

- **Renamed from File Atlas to File Mind**: product name, window title, installer and install folder, in-app text, CLI help, README and repository links (the GitHub repository is now `AhmedIrfan7/file_mind`). The app identifier `com.ahmedirfan.fileatlas` is deliberately unchanged, so existing installs keep their index, settings and undo history.
- New File Mind app icon (replacing Tauri's default placeholder icon) and a redesigned landing page with one-click per-OS downloads.

### Added

- `kind:<category>` search filter (`kind:video`, `kind:images`).
- Migration 0006: the FTS sync trigger only fires when `name` or `path` change, instead of on every rescan, hash and soft-delete.
- Default window size 1200x820 (was 800x600), with a minimum size.

## [1.0.0] - 2026-08-06

### Added

#### M0. Foundation

- MIT license, README, code of conduct, contributing guide, security policy
- Issue templates (bug report, feature request) and pull request template with safety checklist
- Architecture overview and roadmap (M0 through M10)
- Architecture Decision Record framework with ADR 0001 and ADR 0002 (Tauri + Rust core)
- Cargo workspace with 5 crates: `atlas-core`, `atlas-db`, `atlas-platform`, `atlas-search`, `atlas-recommender`
- pnpm workspace root
- Tauri v2 desktop shell with React + TypeScript, branded as "File Atlas"
- Tailwind CSS v4 with base design tokens
- Prettier, ESLint (flat config, typescript-eslint, react, hooks, refresh), rustfmt, clippy configs
- Cargo nextest configuration with default and CI profiles
- GitHub Actions workflows: `ci.yml` (rust + web), `build.yml` (Windows Tauri bundle), `codeql.yml`
- Dependabot for cargo, npm, github-actions
- Lefthook hooks: pre-commit (prettier, eslint, rustfmt), pre-push (typecheck, lint, format-check, clippy), commit-msg (commitlint)
- Commitlint enforcing Conventional Commits with File Atlas type list
- GitHub labels (type, area, priority, meta) and milestones (M0 through M10)

#### M1. Scanner and Index engine

- `atlas-db`: rusqlite connection with WAL mode, embedded migrations framework, migrations 0001 (schema) and 0002 (FTS5), row models (`FileRow`, `VolumeRow`, `ActionRow`), typed queries with idempotent upserts and rescan sweep helper
- `atlas-core`: `FileRecord` domain type, `SkipRules` with defaults for common build caches and Windows system paths, `scanner` module walking with cancellation and progress events, `indexer` batching scan events into SQLite with per-scan `scans` row lifecycle and `mark_removed_since` sweep
- `atlas-platform`: `PlatformFs` trait with `Volume` type, Windows implementation for `list_volumes`, `is_hidden`, `is_system` via the `windows` crate, stub for non-Windows platforms
- `atlas-cli`: `atlas` binary with `scan`, `stats`, `volumes`, and `search` commands; verified end-to-end scanning of the repo itself
- ADR 0003 (SQLite index with single-writer model), ADR 0004 (skip rules vs protected paths)
- 18 unit tests: connection open/migrate roundtrips, upsert idempotency, rescan removal sweep, scanner coverage, node_modules skip, cancellation, progress emission, Windows volume enumeration, indexer full-scan and rescan

#### M2. Home view

- `atlas-core`: extension-based `classifier` wired into the indexer so every row gets a `Category`; `analytics` module (`home_summary`, `top_largest`, `top_oldest`, `stale_bucket`); `default_roots` using the `dirs` crate for onboarding suggestions; `run_with_progress` callback hook on the indexer for live progress without polling
- `atlas-desktop`: `AppState` holding one mutex-guarded SQLite connection (ADR 0003's single-writer model in practice); Tauri commands `get_default_roots`, `start_scan`, `cancel_scan`, `is_scanning`, `get_home_summary`, `get_top_largest`, `get_top_oldest`, `get_stale_bucket`; `scan-progress` and `scan-finished` events; `tauri-plugin-dialog` for custom folder picking
- UI: onboarding wizard (suggested + custom roots), scanning view with live progress and cancel, home view (category breakdown with bars, largest/oldest file lists, "not touched in a year" bucket), Zustand store for screen/progress state, typed `invoke()` wrappers
- Verified end-to-end against the real Tauri app on the maintainer's own machine: 315 GB across 26,790 files and 3,912 folders scanned from Desktop/Downloads/Documents/Pictures/Videos/Music, correctly categorized, with working stale-file and top-N views

#### M3. Search

- `atlas-search`: filter DSL parser (`type:`, `in:`, `size>`/`size<`/`size>=`/`size<=` with b/kb/mb/gb/tb units, `age>`/`age<`/`age>=`/`age<=` with d/w/m/y units, quoted phrases, free text), pure SQL planner (FTS5 prefix-match queries for free text, structured `WHERE` clauses for filters, bm25 ranking when text is present, `modified_at DESC` otherwise), a runner executing planned queries against a connection, and saved-search CRUD (unique by name) backed by migration 0003
- `atlas-desktop`: `search_files`, `save_search`, `list_saved_searches`, `delete_saved_search` commands
- UI: persistent Home/Search nav bar, search view with debounced search-as-you-type, results list, save/run/delete of saved searches
- ADR 0005 (search filter DSL and FTS5 prefix matching, and why a trigram tokenizer was not adopted)
- 33 unit/integration tests across parser, planner, runner, and saved searches
- Verified end-to-end against the real indexed data (26,790 files): free-text search ("resume") returned real project files; combined filter (`type:pdf size>1mb`) returned only matching PDFs; save/re-run/delete of a saved search round-tripped correctly; nav bar toggled Home/Search both directions

#### M4. Duplicates

- `atlas-platform`: real `send_to_trash`/`restore_from_trash` via the `trash` crate (Windows Recycle Bin today; macOS/Linux ready for M8), with a manually-run integration test that roundtrips a real file through the real Recycle Bin
- `atlas-core`: `hasher` (BLAKE3, size-gated candidate selection so only files sharing a size with another file are read from disk), `duplicates` (grouping by hash with a keep-newest suggestion, ordered by wasted space), `safety` (self-healing protected-path guardrails seeded on every startup), `actions` (trash/restore backed by `actions_log`, guardrails enforced before any platform call)
- `atlas-desktop`: `hash_duplicates`/`cancel_hash` (with `hash-progress`/`hash-finished` events), `get_duplicate_groups`, `trash_selected_paths`, `restore_trash_action`, `list_recent_actions` commands; protected paths seeded in `AppState::new`
- UI: Duplicates tab with per-group keep-selection (radio, overridable), a two-step delete preview/confirm bar, and a "Recently deleted" panel with per-item restore
- ADR 0006 (safety pipeline implementation: why the `trash` crate over hand-rolled `IFileOperation`, why protected-path seeding is self-healing rather than respecting arbitrary row deletion, why undo is scoped to trash/restore only for now)
- 21 new unit/integration tests across the new modules (hasher, duplicates, safety, actions, trash_common), including a real (manually-run, `#[ignore]`d) Windows Recycle Bin roundtrip
- Verified end-to-end using a dedicated, throwaway scratch folder and a temporarily-swapped isolated database (the real 315 GB / 26,790-file index was backed up untouched beforehand): created two genuine duplicate pairs, ran a real hash pass, confirmed correct grouping and wasted-space totals, overrode the suggested keeper, previewed and confirmed a real delete (verified the files landed in the actual Windows Recycle Bin via `Shell.Application`), restored one from the "Recently deleted" panel (verified it reappeared on disk with byte-identical content), then restored the real database and confirmed the original 315 GB / 26,790 files / 3,912 folders were untouched
- Fixed a bug found during that verification: the Duplicates view did not refresh its group list when a hash pass finished

#### M5. Smart cleanup

- `atlas-recommender`: four rules against the existing schema, no new scanning or platform behavior needed — `empty_folders` (directories with zero live children, always safe, high confidence), `forgotten_installers` (category `Installer`, untouched 90+ days, medium confidence), `old_archives` (category `Archive`, untouched 180+ days, low confidence since some are intentional backups), `screenshot_pileups` (folders with 15+ screenshot-named images, one recommendation per folder, low confidence); `get_recommendations` merges all four with fixed default thresholds
- `atlas-desktop`: `get_cleanup_recommendations` command — the only new command M5 needed, since every recommendation's item paths feed straight into M4's existing `trash_selected_paths`/`restore_trash_action` pipeline unchanged
- UI: Cleanup tab with per-item checkboxes (confidence drives default selection: `High` pre-checked, `Medium`/`Low` left for manual review), per-group select-all/deselect-all, and the same delete preview/confirm bar and undo panel M4 built, reused as-is
- ADR 0007 (recommender rule scope): documents why two of the six originally-sketched rules — stale `node_modules` (excluded from the index entirely by M1's `SkipRules`, would need a dedicated size-aggregating sub-scan) and broken shortcuts (needs `.lnk` resolution behind `PlatformFs`) — are deferred rather than half-built into M5
- 7 new unit tests across `rules` and `engine`, all pure SQL reads against an in-memory database with no filesystem or platform I/O
- Verified two ways: (1) safely viewed real recommendations against the actual 315 GB / 26,790-file index (read-only, no execution) — genuinely found 90 real empty folders across the maintainer's real projects; (2) full isolated scratch-folder test with known, backdated test data (an old installer, an old archive, a recent installer that correctly did _not_ qualify, an empty folder, and a 16-file screenshot pileup) exercising every rule, select-all, delete-confirm, real Recycle Bin receipt, and restore — including trashing and restoring an empty _folder_, an edge case M4's file-only tests never covered

#### M6. Storage map

- `atlas-core`: `storage_map` module computing folder sizes on demand (no maintained rollup) via an escaped `LIKE` prefix scan against the existing `path` index, scoped to one drill-down level at a time (immediate children plus a synthetic "(files in this folder)" loose-file node), with `category` and `since_days` filters
- `atlas-desktop`: `get_storage_map_view` command, the only new command this milestone needed
- UI: Storage tab with a hand-rolled squarified treemap (Bruls/Huizing/van Wijk 1999, no charting library dependency), explicit breadcrumb-stack drill-down/back navigation, a category filter, and a four-preset time filter (All time / 7 days / 30 days / 1 year)
- Vitest wired up for the desktop app for the first time (previously deferred since M0/M2)
- ADR 0008 (on-demand `LIKE`-prefix aggregation vs. a maintained rollup table vs. recursive CTE; treemap vs. sunburst; fixed time presets vs. a continuous slider)
- 12 new unit tests: 5 in `atlas-core::storage_map` (including one proving folder names containing literal `%`/`_` are matched literally, not as wildcards) and 7 in the new `treemap.ts` test suite (area conservation, bounds containment, no negative/NaN dimensions, empty input)
- Two real bugs caught by these tests before they ever reached the app: a Rust SQL parameter-index mismatch between two functions sharing placeholder numbers, and a TypeScript treemap layout bug where row width/height and the remaining-bounds shrink direction were exactly swapped (4 of 7 tests failed until fixed)
- Verified end-to-end against the real 315 GB / 26,790-file index (safe to do directly since the command is purely read-only): treemap rendered real scan-root rectangles sized proportionally to real folder sizes, drill-down and breadcrumb-back navigation both worked, and the category and time-window filters correctly reduced the displayed totals

#### M7. Life timeline

- `atlas-db`: migration 0004 indexes `files.created_at`, needed once grouping by creation time becomes a real query path
- `atlas-core`: `timeline` module — `get_timeline` buckets live files by `created_at` into day or month periods entirely in SQL (`strftime(..., 'start of day' / 'start of month')`, `CAST ... AS INTEGER`); `screenshot_bursts` (days with 6+ screenshot-named image creations anywhere in the index, reusing M5's filename heuristic) and `project_bursts` (folder-and-day pairs with 8+ file creations at once) as two independent burst detectors with fixed thresholds, matching `atlas-recommender`'s constant style
- `atlas-desktop`: `get_life_timeline`, `get_screenshot_bursts`, `get_project_bursts` commands
- UI: Timeline tab with a This week / This year / All time view switcher (reusing the storage map's segmented-control pattern), a plain CSS bar chart of creation activity, and burst cards showing a sample of files per detected cluster
- ADR 0009 (life timeline scope): why granularity is day/month only rather than a generic picker, why views are three fixed presets rather than a date-range picker, and why receipt clusters and semester periods from the original roadmap sketch are deferred (the former needs real content extraction, arriving with M9's local AI layer; the latter needs external academic-calendar knowledge this project has no source for) rather than half-built as weak filename heuristics
- 8 new unit tests in `atlas-core::timeline`: day vs. month bucketing, `since` filtering, `created_at IS NULL` exclusion, and both burst detectors correctly ignoring near-misses (a non-screenshot image the same day, a screenshot-named non-image file, a same-day file in a different folder, a same-folder file on a different day)
- Verified end-to-end against the real 315 GB / 26,790-file index (read-only, no execution path): This week showed 5 daily buckets; This year re-bucketed to 13 monthly buckets with a large spike in February 2026; All time showed 29 monthly buckets reaching back to 2018. Screenshot bursts correctly surfaced dozens of real high-volume screenshot days going back years. Project bursts correctly caught a real multi-thousand-file game install (Forza Horizon 5 assets under `Downloads\Games`) as several same-day, same-folder clusters, which lined up exactly with the February 2026 spike in the This year chart

#### M8. macOS and Linux support

- `atlas-platform`: `macos_impl` (volume enumeration via `/Volumes` plus `libc::statfs` for capacity and filesystem type, device-id dedup of the boot volume against `std::os::unix::fs::MetadataExt::dev()`, `is_hidden` via dot-file convention or the `UF_HIDDEN` `st_flags` bit, prefix-based `is_system`, Finder reveal via `open -R`) and `linux_impl` (volume enumeration via `/proc/mounts` with a virtual-filesystem-type blacklist and octal-escape unescaping, `libc::statvfs` for capacity, dot-file-only `is_hidden`, prefix-based `is_system`, reveal via `xdg-open`) replace the compile-only stub; `open_in_file_manager` is now implemented on Windows too (`explorer.exe /select,`), closing out "shell integration" on all three platforms after having zero implementations or callers anywhere before this
- `atlas-core`: `safety::DEFAULT_PROTECTED_PREFIXES` and `skip_rules::default_system_prefixes` are now per-OS instead of Windows-only, plus a runtime-resolved per-user trash folder (macOS `~/.Trash`, Linux `~/.local/share/Trash`); prefix matching is case-sensitive on Linux and case-insensitive on Windows/macOS instead of unconditionally case-insensitive
- `atlas-desktop`: `open_in_file_manager` command wired to a "Show in folder" action on every search result row
- ADR 0010 (macOS and Linux platform support): the per-OS path-list reasoning, the `is_system`/`is_hidden` semantic differences per OS, and — the milestone's biggest real finding — why `restore_from_trash` reports `Unsupported` on macOS rather than a hand-rolled fix: the `trash` crate does not expose `os_limited::list`/`restore_all` on macOS at all, only on Windows and the freedesktop/Linux backend, so the existing find-by-identity restore design silently failed to compile for a real macOS target; `send_to_trash` still uses the real macOS Trash and stays exactly as safe and as reversible via Finder's own Put Back
- `ci.yml`'s `rust` job and `build.yml`'s `desktop` job now run on `windows-latest`, `macos-latest`, and `ubuntu-latest` instead of Windows only, with Linux-specific Tauri system dependencies installed as a build step
- Verified without a Mac or a Linux machine, since this project is developed entirely on Windows: added the `x86_64-unknown-linux-gnu` and `x86_64-apple-darwin` rustc targets and ran `cargo check`/`cargo clippy --all-targets` against `atlas-platform` directly (its dependencies are pure Rust, unlike `atlas-core`, which needs a cross C toolchain this machine does not have for `rusqlite`'s bundled SQLite). This is exactly how the `os_limited` macOS gap was found before it reached a real user. The expanded CI matrix is the real test-execution surface for this milestone; its first run caught two more real bugs the moment real macOS/Linux runners actually compiled the workspace: a protected-path test in `actions.rs` that hardcoded a Windows literal path (passed on Windows, silently tested nothing on macOS/Linux), and four `unused_qualifications` clippy errors in `linux_impl`'s test module that local cross-checking had missed by omitting `--all-targets`

#### M9. Local AI layer

- `atlas-ai` (new crate): `EmbeddingProvider`/`ChatProvider` traits (same seam pattern as `atlas_platform::PlatformFs`); `OllamaProvider` talking to a local Ollama instance over HTTP for embeddings and chat, degrading to a clear error rather than blocking anything when Ollama is not running or a model is missing; `CloudProvider`, an opt-in OpenAI-compatible chat client that only ever sends the caller's own typed text, never file names or paths; an embedding index over file names (category and containing folder for context, not extracted PDF/DOCX text) with cosine-similarity search as a linear scan in Rust; natural-language query translation into `atlas_search`'s existing filter DSL instead of raw SQL generation, validated against the real parser before being trusted, with a check that catches an LLM confusing a category name ("Document") with a file extension
- `atlas-db`: migration 0005 adds `file_embeddings` (per-file name vectors, model-scoped) and `ai_settings` (key-value AI configuration)
- `atlas-desktop`: `get_ai_status`, `get_ai_settings`, `set_ai_settings`, `build_search_index`/`cancel_search_index` (background job with `embed-progress`/`embed-finished` events, matching the scan/hash pattern), `semantic_search_files`, `translate_natural_language_query` (`use_cloud` re-checked against stored settings server-side, not trusted from the caller alone) commands
- UI: AI Search tab with two modes ("Ask in plain English", which shows the translated filter query before running it through the same results list M3 built, and "Semantic search", with its own match-score results list); status banner with a search-index build progress bar; a chat-model picker and a collapsed-by-default cloud AI settings panel; a per-request cloud confirmation dialog that a cloud-enabled setting alone does not bypass
- ADR 0011 (local AI layer scope): why translation targets the filter DSL rather than SQL (no new injection surface), why embeddings are scoped to file names rather than extracted document text, why cloud support is a generic OpenAI-compatible client, and why "smart suggestions" is satisfied by the translation UX itself rather than a new LLM-generated recommendation type (M5's rule-based recommendations already own that surface, deliberately without an LLM hallucination risk)
- Model download: `llama3.2:1b` (about 1.3 GB) pulled via Ollama with explicit user permission, specifically so the translation path could be verified against a real small chat model rather than only a scripted fake; `nomic-embed-text` was already installed
- 19 unit tests across the new crate, plus 4 tests marked `#[ignore]` that hit the real local Ollama instance (`cargo test -p atlas-ai -- --ignored`), verifying real HTTP calls, real embedding dimensionality (768, matching `nomic-embed-text`), and a real model's translation output surviving validation
- A real concurrency bug found by `cargo clippy`'s `significant_drop_tightening` lint, not by testing: an early draft of `get_ai_status` and `semantic_search_files` held the app's single shared database connection locked across the network call to Ollama, which would have frozen every other database-touching command for the duration of that request (up to a 60-second timeout). Fixed by splitting embedding-the-query (network) from ranking-by-similarity (pure SQL) into two separate calls so a connection is never held across a network request
- A second real gap caught by re-reading the flow before verification, not by a user report: `AiSettings.chat_model` had a backend field and command but nothing in the UI ever let a user set one, so natural-language translation would have silently fallen back to free text on every request forever. Fixed by adding a chat-model picker to the settings panel
- Two more real bugs found while verifying `translate()` against the real `llama3.2:1b` (not the scripted fakes the unit tests use): it wrote `type:zip, size>10mb` with a comma-space separator, which parsed "successfully" as the literal, never-matching extension `"zip,"` instead of failing; and `clean()`'s quote-unwrapping stripped a leading quote from a response that started with (but did not end with) a quoted phrase, breaking the phrase's pairing. Both fixed with regression tests; the system prompt was also tightened after observing the same small model repeatedly inventing age/folder filters nobody asked for
- Verified end-to-end against the real 315 GB / 26,790-file index: the status banner correctly reported live Ollama/model state throughout; Build search index showed real progress against real files and Cancel stopped it cleanly with the status banner reflecting the partial count afterward; Semantic search over a partial index (713 real files embedded) correctly ranked real project files together by meaning (a "video game files" query surfaced sprite images, background art, and a Makefile all from the same real game-project folder, highest-similarity first); the cloud confirmation dialog correctly showed the exact query text and target model before any send, and Cancel worked. Natural-language translation quality with `llama3.2:1b` specifically was inconsistent between runs of the same feature, ranging from clean and correct to inventing implausible filter syntax; every case still degraded safely (no crash, a transparent "Translated to:" preview, "No matches" rather than wrong matches) since the parser-validation step accepts only what is syntactically real, even when what is syntactically real is not semantically useful. This is a disclosed limitation of a very small local model, not a defect in the translation pipeline itself

#### M10. v1.0 release

- Autoupdater: `tauri-plugin-updater` + `tauri-plugin-process`, checking a `latest.json` manifest hosted on GitHub Releases; update payloads are minisign-signed with a real keypair generated via `tauri signer generate --ci`, the private half held only as the `TAURI_SIGNING_PRIVATE_KEY` GitHub Actions secret; `UpdateChecker` shows the available version and requires an explicit "Install & restart" click, never installs silently
- `vite.config.ts` bakes the real `package.json` version into the frontend bundle at build time (`__APP_VERSION__`) so the version shown in the UI can never drift from what was actually packaged
- `.github/workflows/release.yml` (new): builds and signs installers for Windows, macOS, and Linux via `tauri-apps/tauri-action` on a `v*` tag push, publishing a **draft** GitHub Release with `latest.json` attached; a human still has to review and publish it, matching how this project treats every other hard-to-reverse action
- macOS builds are universal (`--target universal-apple-darwin`, both `aarch64-apple-darwin` and `x86_64-apple-darwin` Rust targets installed), so Intel Macs get a real native build alongside Apple Silicon instead of being silently unsupported
- `.github/workflows/build.yml`: no longer triggers on tag pushes (that is now `release.yml`'s job only); stays the per-push/PR "does the bundle still build" check it always was, with no secrets involved; its macOS job also builds universal, so a cross-compile break is caught on every push rather than only at release time
- `.github/workflows/pages.yml` (new): deploys `landing/` to GitHub Pages on any change to it
- `landing/`: a static HTML/CSS landing page (no framework, no build step) reusing the desktop app's own color tokens, covering principles, shipped features, and the full M0-M10 build-in-the-open history
- ADR 0012 (v1.0 release pipeline): the updater signing approach and why the key is intentionally passwordless (CI-secret-protected, standard practice); why real OS code-signing (Windows Authenticode, Apple notarization) is deferred and documented rather than faked, since both need a paid certificate and identity verification that cannot be completed on the user's behalf; why releases stage as drafts instead of auto-publishing; why `build.yml` and `release.yml` stay separate; why a demo video is out of scope for this release (no `ffmpeg` or screen-recording tool available in this environment) in favor of real static screenshots
- Known, disclosed limitation: installers are not yet signed with a paid OS-level publisher certificate, so Windows/macOS may show an unknown-publisher warning on first install; the updater's own minisign signature is unaffected by this and still verifies every update payload
- `.github/workflows/build.yml` had been failing on every single push since the autoupdater landed: `createUpdaterArtifacts` in `tauri.conf.json` makes any plain `tauri build` demand the signing key, but only `release.yml` (tag pushes) was ever given it. CI's own lint/test jobs stayed green throughout, so roughly 20 commits over two days went unnoticed with a broken build check. Fixed by skipping updater-artifact signing in this workflow specifically via a merged `tauri.ci.conf.json`, using a file rather than an inline `--config` JSON string because pwsh (windows-latest's default shell) strips the embedded double quotes from a single-quoted argument differently than bash does and silently produced invalid JSON
- The `TAURI_SIGNING_PRIVATE_KEY` / `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` secrets that `release.yml` reads had never actually been added to the repository, and no version tag had ever been pushed, so the entire release pipeline had never run end to end despite M10 being considered complete. Both secrets are now set and `v1.0.0` is the first tag ever pushed, producing the first real (draft) GitHub Release with verified `.sig` files and a correctly signed `latest.json` for every platform
- `build.yml`'s artifact-upload step pointed at `apps/desktop/src-tauri/target/release/bundle/**/*`, but the Cargo workspace root is the repository root, so `target/` lives there instead; every run silently uploaded nothing, masked by `upload-artifact`'s own `if-no-files-found: warn` rather than a hard failure
