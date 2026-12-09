import type { TrashOutcome } from "../types";
import { fileNameFromPath } from "./format";

/** What the OS calls its trash, for user-facing copy. */
export function trashName(userAgent: string = navigator.userAgent): string {
  return /Windows/i.test(userAgent) ? "Recycle Bin" : "Trash";
}

export interface TrashSummary {
  movedCount: number;
  /** Set when at least one item was actually moved to the trash. */
  success: string | null;
  /** Set when at least one item was refused or failed, with the reasons. */
  failure: string | null;
}

const MAX_REASONS_SHOWN = 3;

/**
 * Turn the backend's per-path trash outcomes into user-facing messages.
 *
 * `trash_selected_paths` reports every path separately (`ok` plus a
 * `reason`): a guardrail can refuse a protected path, a folder can turn out
 * not to be empty on disk, a file can be locked or already gone. The views
 * used to announce "Sent N items" from the number of paths *requested*,
 * which claimed success for items that never moved. Counting only `ok`
 * outcomes, and naming what was left alone and why, keeps that claim true.
 */
export function summarizeTrashOutcomes(outcomes: TrashOutcome[], binName: string): TrashSummary {
  const moved = outcomes.filter((o) => o.ok).length;
  const failed = outcomes.filter((o) => !o.ok);

  const success =
    moved > 0 ? `Moved ${moved} item${moved === 1 ? "" : "s"} to the ${binName}` : null;

  let failure: string | null = null;
  if (failed.length > 0) {
    const shown = failed
      .slice(0, MAX_REASONS_SHOWN)
      .map((o) => `${fileNameFromPath(o.path)}: ${o.reason ?? "unknown error"}`);
    const more =
      failed.length > MAX_REASONS_SHOWN ? ` (and ${failed.length - MAX_REASONS_SHOWN} more)` : "";
    failure = `${failed.length} item${failed.length === 1 ? " was" : "s were"} left alone. ${shown.join("; ")}${more}`;
  }

  return { movedCount: moved, success, failure };
}
