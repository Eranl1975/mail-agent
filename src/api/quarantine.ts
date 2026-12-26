import { runCleanup } from "@/api/ipc";
import type { Account } from "@/types";

/** Days a message stays in quarantine before it can be deleted for good. */
export const RETENTION_DAYS = 30;

export interface QuarantineSummary {
  /** Messages in quarantine now; all of them can be restored. */
  restorable: number;
  /** Messages past the retention period; only these can be deleted. */
  deletable: number;
}

/** Read "<label>: <number>" from the script output. An unreadable reply is an error, never 0. */
function readCount(output: string, label: string): number {
  // Progress lines ("Restored 100/250...") have no "label: number" form and are passed over
  const count = output
    .split(/[\r\n]+/)
    .filter((l) => l.trim().startsWith(label))
    .map((l) => /:\s*(\d+)\s*$/.exec(l))
    .find((m) => m !== null);
  if (!count) throw new Error(`Unexpected reply from the cleanup script (no "${label}")`);
  return Number(count[1]);
}

/** The script keeps mail in a folder named after the address, so the alias must be one. */
export const hasQuarantine = (account: Account): boolean => account.alias.includes("@");

/** Counts only: both calls are dry runs. */
export async function loadQuarantine(address: string): Promise<QuarantineSummary> {
  try {
    const restore = await runCleanup("restore", true, address);
    const remove = await runCleanup("delete", true, address);
    return {
      restorable: readCount(restore, "Restore candidates"),
      deletable: readCount(remove, "Delete candidates"),
    };
  } catch (e) {
    // No manifest: nothing of this account was ever quarantined
    if (String(e).includes("Manifest not found")) return { restorable: 0, deletable: 0 };
    throw e;
  }
}

export async function restoreQuarantine(address: string): Promise<string> {
  const output = await runCleanup("restore", false, address);
  const restored = readCount(output, "Restored");
  const failed = readCount(output, "Hash mismatches") + readCount(output, "Errors");
  return failed
    ? `Restored ${restored}. ${failed} could not be restored because the file is missing or was changed.`
    : `Restored ${restored}.`;
}

/** The backend asks the user in a native dialog first. Null: the user cancelled. */
export async function deleteQuarantine(address: string): Promise<string | null> {
  try {
    const output = await runCleanup("delete", false, address);
    return `Permanently deleted ${readCount(output, "Deleted")}.`;
  } catch (e) {
    if (String(e).includes("permanent deletion was not approved")) return null;
    throw e;
  }
}
