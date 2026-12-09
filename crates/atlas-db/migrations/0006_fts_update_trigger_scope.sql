-- Narrow the FTS sync trigger to the two columns FTS actually indexes.
--
-- 0002's `files_fts_update` fired AFTER UPDATE of *any* column, so every
-- rescan (which upserts every row to bump `last_seen`), every stored hash,
-- every soft-delete (`removed_at`) and every restore deleted and re-inserted
-- that row's full-text entry even though `name` and `path` had not changed.
-- Scoping it with `UPDATE OF name, path` keeps FTS exactly as correct (it
-- still re-syncs whenever an indexed column changes) without rewriting the
-- full-text index on every scan.

DROP TRIGGER files_fts_update;

CREATE TRIGGER files_fts_update AFTER UPDATE OF name, path ON files BEGIN
    INSERT INTO files_fts(files_fts, rowid, name, path) VALUES ('delete', old.id, old.name, old.path);
    INSERT INTO files_fts(rowid, name, path) VALUES (new.id, new.name, new.path);
END;
