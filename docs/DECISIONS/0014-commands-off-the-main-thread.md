# ADR 0014: Commands run off the main thread; background jobs hold the database lock per step

- Status: Accepted (amends ADR 0003's concurrency notes and ADR 0011's lock discussion)
- Date: 2026-12-08
- Deciders: AhmedIrfan7

## Context

Two facts combined into a user-visible freeze:

1. A plain (non-`async`) `#[tauri::command]` in Tauri 2 runs on the **main thread**, the thread that pumps the window's message loop. Every command in v1.0.0 was declared that way.
2. The app has one SQLite connection behind a mutex (ADR 0003). The hash pass and the semantic-index build each took that mutex once and held it for their entire run: every file read during hashing, and one network call to Ollama per file during an index build.

Measured on the real app: while a 9-second natural-language translation was in flight, a trivial `is_scanning` call (no database, no I/O) took 8.8 seconds, because it was queued behind the translation on the main thread. During that time the window cannot be moved or repainted and Windows marks it "Not Responding". The same shape applied to every database command issued while a hash pass or index build held the lock: click Home during an index build and the window froze until the build finished, which on a real index is minutes.

ADR 0011 had already fixed the lock-across-network-call bug for the two _read_ commands clippy flagged; the two background jobs had the same bug at a larger scale and were not flagged, because they hold the lock for the whole job, not across a single call.

## Decision

1. **Every command that touches the database, the network or the filesystem is an `async` command that runs its body on Tauri's blocking thread pool** via one helper, `state::run_blocking`. The main thread only dispatches. Commands that just flip an atomic (`cancel_*`, `is_scanning`) or spawn a worker (`start_scan`, `hash_duplicates`, `build_search_index`) stay synchronous; they return instantly.
2. **`spawn_blocking`, not `#[tauri::command(async)]`.** The latter runs a sync body on an async-runtime worker, where `reqwest::blocking` (used by the AI layer) panics. A blocking-pool thread is what blocking code expects.
3. **Background jobs take the lock per step, never for the whole job.** `hash_pending_duplicates` and `build_embedding_index` now receive a `lock_db: impl Fn() -> impl Deref<Target = Connection>` closure instead of a `&Connection`. They lock to read the candidate list, release, do the slow work (read a file, call Ollama) unlocked, then lock again only to store one result. Tests pass `|| &conn`; the app passes `|| state.db.lock()`. The core crates stay independent of any particular mutex type.

Scanning keeps holding the lock per root: the scanning screen issues no database commands, so nothing waits on it.

## Consequences

Positive:

- The window stays responsive during AI calls, hash passes and index builds; other tabs keep working while they run.
- One helper owns the threading decision, so a new command gets it right by default.
- Still a single connection (ADR 0003's single-writer model holds), with no connection pool to introduce.

Negative / accepted limitations:

- Reads issued during a scan still wait for that root to finish indexing; a read pool remains the documented next step if that ever matters.
- A background job's progress is now interleaved with other commands' short critical sections, so it can run marginally slower when the user is actively using other views. That trade is the point.

## Related work

- `apps/desktop/src-tauri/src/state.rs` (`run_blocking`), every `*_commands.rs`
- `crates/atlas-core/src/hasher.rs`, `crates/atlas-ai/src/embeddings.rs`
- ADR 0003 (single connection), ADR 0011 (the earlier, narrower lock fix)
