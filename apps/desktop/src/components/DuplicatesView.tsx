import { listen } from "@tauri-apps/api/event";
import { useEffect } from "react";

import {
  getDuplicateGroups,
  hashDuplicates,
  listRecentActions,
  restoreTrashAction,
  trashSelectedPaths,
} from "../lib/atlas";
import { bytesToFree, pathsToTrash, useDuplicatesStore } from "../store/duplicatesStore";
import { summarizeTrashOutcomes, trashName } from "../lib/outcomes";
import { useTransientMessage } from "../lib/useTransientMessage";
import type { HashFinishedEvent } from "../types";
import DeletePreviewBar from "./DeletePreviewBar";
import DuplicateGroupCard from "./DuplicateGroupCard";
import RecentActionsPanel from "./RecentActionsPanel";
import Button from "./ui/Button";
import PageHeader from "./ui/PageHeader";
import Panel from "./ui/Panel";

const GROUP_LIMIT = 50;
const RECENT_ACTIONS_LIMIT = 20;

export default function DuplicatesView() {
  const [successMessage, showSuccessMessage] = useTransientMessage();
  const groups = useDuplicatesStore((s) => s.groups);
  const keepOverrides = useDuplicatesStore((s) => s.keepOverrides);
  const hashing = useDuplicatesStore((s) => s.hashing);
  const hashProgress = useDuplicatesStore((s) => s.hashProgress);
  const recentActions = useDuplicatesStore((s) => s.recentActions);
  const loading = useDuplicatesStore((s) => s.loading);
  const error = useDuplicatesStore((s) => s.error);
  const setGroups = useDuplicatesStore((s) => s.setGroups);
  const setHashing = useDuplicatesStore((s) => s.setHashing);
  const setHashProgress = useDuplicatesStore((s) => s.setHashProgress);
  const setKeep = useDuplicatesStore((s) => s.setKeep);
  const setRecentActions = useDuplicatesStore((s) => s.setRecentActions);
  const setLoading = useDuplicatesStore((s) => s.setLoading);
  const setError = useDuplicatesStore((s) => s.setError);

  const refreshGroups = () => {
    getDuplicateGroups(GROUP_LIMIT)
      .then(setGroups)
      .catch((err: unknown) => setError(String(err)));
  };
  const refreshRecentActions = () => {
    listRecentActions(RECENT_ACTIONS_LIMIT)
      .then(setRecentActions)
      .catch((err: unknown) => setError(String(err)));
  };

  useEffect(() => {
    setLoading(true);
    Promise.all([getDuplicateGroups(GROUP_LIMIT), listRecentActions(RECENT_ACTIONS_LIMIT)])
      .then(([g, actions]) => {
        setGroups(g);
        setRecentActions(actions);
      })
      .catch((err: unknown) => setError(String(err)))
      .finally(() => setLoading(false));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useEffect(() => {
    const unlisten = listen<HashFinishedEvent>("hash-finished", (event) => {
      const { files_hashed, errors } = event.payload;
      showSuccessMessage(
        files_hashed === 0 && errors === 0
          ? "Nothing new to check: every possible duplicate was already compared."
          : `Checked ${files_hashed.toLocaleString()} file${files_hashed === 1 ? "" : "s"}` +
              (errors > 0 ? ` (${errors} could not be read)` : ""),
      );
      refreshGroups();
    });
    return () => {
      void unlisten.then((f) => f());
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // Show the pass as running from the click itself: the first progress event
  // only arrives once the candidate list is built, and before that the
  // button looked like it had done nothing.
  function handleFindDuplicates() {
    setError(null);
    setHashing(true);
    setHashProgress({ filesHashed: 0, filesTotal: 0 });
    hashDuplicates().catch((err: unknown) => {
      setHashing(false);
      setHashProgress(null);
      setError(String(err));
    });
  }

  function handleConfirmDelete() {
    const paths = pathsToTrash(groups, keepOverrides);
    if (paths.length === 0) return;
    setLoading(true);
    setError(null);
    trashSelectedPaths(paths)
      .then((outcomes) => {
        const summary = summarizeTrashOutcomes(outcomes, trashName());
        if (summary.success) showSuccessMessage(summary.success);
        if (summary.failure) setError(summary.failure);
        refreshGroups();
        refreshRecentActions();
      })
      .catch((err: unknown) => setError(String(err)))
      .finally(() => setLoading(false));
  }

  function handleRestore(actionId: number) {
    setError(null);
    restoreTrashAction(actionId)
      .then((outcome) => {
        if (outcome.ok) {
          showSuccessMessage(`Restored to ${outcome.restored_path ?? "its original folder"}`);
        } else {
          setError(`Could not restore: ${outcome.reason ?? "unknown error"}`);
        }
        refreshGroups();
        refreshRecentActions();
      })
      .catch((err: unknown) => setError(String(err)));
  }

  const trashCandidates = pathsToTrash(groups, keepOverrides);
  const freedBytes = bytesToFree(groups, keepOverrides);

  return (
    <main className="min-h-screen px-6 py-10 max-w-3xl mx-auto pb-24">
      <PageHeader
        eyebrow="Duplicates"
        title="Find and safely clean up copies"
        actions={
          <Button onClick={handleFindDuplicates} disabled={hashing}>
            {hashing ? "Scanning..." : "Find duplicates"}
          </Button>
        }
      />

      {hashing && hashProgress && (
        <p className="text-sm text-[color:var(--color-atlas-muted)] mb-6">
          {hashProgress.filesTotal === 0
            ? "Looking for files that could be duplicates..."
            : `Compared ${hashProgress.filesHashed.toLocaleString()} of ${hashProgress.filesTotal.toLocaleString()} candidate files (largest first, so the first few can take a while)...`}
        </p>
      )}

      {error && <p className="text-sm text-[color:var(--color-atlas-danger)] mb-4">{error}</p>}
      {successMessage && (
        <p className="text-sm text-[color:var(--color-atlas-success)] mb-4">{successMessage}</p>
      )}

      <section className="mb-10">
        {loading && groups.length === 0 ? (
          <p className="text-sm text-[color:var(--color-atlas-muted)]">Loading...</p>
        ) : groups.length === 0 ? (
          <p className="text-sm text-[color:var(--color-atlas-muted)]">
            No duplicates found yet. Click &ldquo;Find duplicates&rdquo; to hash indexed files and
            check.
          </p>
        ) : (
          <div className="space-y-4">
            {groups.map((group) => (
              <DuplicateGroupCard
                key={group.hash}
                group={group}
                keepOverride={keepOverrides[group.hash]}
                onChangeKeep={(path) => setKeep(group.hash, path)}
              />
            ))}
          </div>
        )}
      </section>

      <Panel className="p-4">
        <h2 className="text-sm font-medium text-[color:var(--color-atlas-muted)] mb-3">
          Recently deleted
        </h2>
        <RecentActionsPanel actions={recentActions} onRestore={handleRestore} />
      </Panel>

      <DeletePreviewBar
        pathCount={trashCandidates.length}
        bytesToFree={freedBytes}
        paths={trashCandidates}
        onConfirm={handleConfirmDelete}
        busy={loading}
      />
    </main>
  );
}
