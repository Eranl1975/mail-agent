import { beforeEach, describe, expect, it, vi } from "vitest";
import { runCleanup } from "@/api/ipc";
import { deleteQuarantine, loadQuarantine, restoreQuarantine } from "@/api/quarantine";

vi.mock("@/api/ipc", () => ({ runCleanup: vi.fn() }));
const run = vi.mocked(runCleanup);
const A = "a@example.com";

beforeEach(() => run.mockReset());

describe("quarantine", () => {
  it("counts with dry runs only", async () => {
    run.mockResolvedValueOnce("Restore candidates: 12\r\n[DRY RUN] No files will be moved.\r\n");
    run.mockResolvedValueOnce("Delete candidates (quarantined > 30 days ago): 3\n[DRY RUN]\n  Would free: 1.0 MB\n");
    expect(await loadQuarantine(A)).toEqual({ restorable: 12, deletable: 3 });
    expect(run.mock.calls).toEqual([["restore", true, A], ["delete", true, A]]);
  });

  it("treats a missing manifest as empty, and nothing else", async () => {
    run.mockRejectedValueOnce("cleanup script exited\nstderr:\nManifest not found: x");
    expect(await loadQuarantine(A)).toEqual({ restorable: 0, deletable: 0 });
    run.mockRejectedValueOnce("Python not found on PATH");
    await expect(loadQuarantine(A)).rejects.toBe("Python not found on PATH");
    run.mockResolvedValue("something else");
    await expect(loadQuarantine(A)).rejects.toThrow("Unexpected reply");
  });

  it("reports messages that could not be restored", async () => {
    run.mockResolvedValueOnce("Restore candidates: 3\n\nRestore complete:\n  Restored: 1\n  Hash mismatches (skipped): 1\n  Errors: 1\n");
    expect(await restoreQuarantine(A)).toBe(
      "Restored 1. 2 could not be restored because the file is missing or was changed.");
    expect(run).toHaveBeenCalledWith("restore", false, A);
  });

  it("reads the total after progress lines", async () => {
    run.mockResolvedValueOnce("Restore candidates: 200\n\r  Restored 100/200...\r  Restored 200/200...\n\nRestore complete:\n  Restored: 200\n  Hash mismatches (skipped): 0\n  Errors: 0\n");
    expect(await restoreQuarantine(A)).toBe("Restored 200.");
  });

  it("tells a cancelled deletion from a failed one", async () => {
    run.mockResolvedValueOnce("Delete candidates (quarantined > 30 days ago): 2\n\nDelete complete:\n  Deleted: 2\n  Freed: 0.1 MB\n");
    expect(await deleteQuarantine(A)).toBe("Permanently deleted 2.");
    run.mockRejectedValueOnce("permanent deletion was not approved");
    expect(await deleteQuarantine(A)).toBeNull();
    run.mockRejectedValueOnce("disk error");
    await expect(deleteQuarantine(A)).rejects.toBe("disk error");
  });
});
