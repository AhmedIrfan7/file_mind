import { describe, expect, it } from "vitest";

import type { TrashOutcome } from "../types";
import { summarizeTrashOutcomes, trashName } from "./outcomes";

function outcome(path: string, ok: boolean, reason: string | null = null): TrashOutcome {
  return { path, ok, reason, action_id: ok ? 1 : null };
}

describe("summarizeTrashOutcomes", () => {
  it("counts only items that were actually moved", () => {
    const summary = summarizeTrashOutcomes(
      [outcome("C:\\a\\x.txt", true), outcome("C:\\a\\y.txt", false, "locked")],
      "Recycle Bin",
    );
    expect(summary.movedCount).toBe(1);
    expect(summary.success).toBe("Moved 1 item to the Recycle Bin");
    expect(summary.failure).toBe("1 item was left alone. y.txt: locked");
  });

  it("reports no success at all when nothing moved", () => {
    const summary = summarizeTrashOutcomes(
      [outcome("/r/only-hidden", false, "folder is not empty on disk")],
      "Trash",
    );
    expect(summary.success).toBeNull();
    expect(summary.failure).toContain("only-hidden: folder is not empty on disk");
  });

  it("caps the listed reasons and says how many more there are", () => {
    const failed = ["a", "b", "c", "d", "e"].map((n) => outcome(`/r/${n}`, false, "nope"));
    const summary = summarizeTrashOutcomes(failed, "Trash");
    expect(summary.failure).toContain("5 items were left alone.");
    expect(summary.failure).toContain("(and 2 more)");
  });

  it("has no failure message when everything moved", () => {
    const summary = summarizeTrashOutcomes([outcome("/r/a", true), outcome("/r/b", true)], "Trash");
    expect(summary.success).toBe("Moved 2 items to the Trash");
    expect(summary.failure).toBeNull();
  });
});

describe("trashName", () => {
  it("uses each platform's own word", () => {
    expect(trashName("Mozilla/5.0 (Windows NT 10.0; Win64; x64)")).toBe("Recycle Bin");
    expect(trashName("Mozilla/5.0 (Macintosh; Intel Mac OS X 14_0)")).toBe("Trash");
    expect(trashName("Mozilla/5.0 (X11; Linux x86_64)")).toBe("Trash");
  });
});
