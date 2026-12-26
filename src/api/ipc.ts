/// Typed wrappers around Tauri invoke().
/// The frontend ONLY communicates with the Rust core through these functions.
/// No direct filesystem, network, or secret access from the renderer.
import { invoke } from "@tauri-apps/api/core";
import type {
  Account,
  AddAccountRequest,
  AddAccountResponse,
  ApproveSendRequest,
  AppSettings,
  Attachment,
  AttachmentBytesResponse,
  DraftResponse,
  GenerateDraftRequest,
  Message,
  ListMessagesRequest,
  MessageBodyResponse,
  SyncStatus,
  TranscriptResponse,
} from "@/types";

// ── Accounts ──────────────────────────────────────────────────────────────────

export const addAccount = (req: AddAccountRequest): Promise<AddAccountResponse> =>
  invoke("add_account", { req });

export const listAccounts = (): Promise<Account[]> =>
  invoke("list_accounts");

export const removeAccount = (accountId: string): Promise<void> =>
  invoke("remove_account", { accountId });

// ── Messages ──────────────────────────────────────────────────────────────────

export const listMessages = (req: ListMessagesRequest): Promise<Message[]> =>
  invoke("list_messages", { req });

export const getMessage = (messageId: string): Promise<Message | null> =>
  invoke("get_message", { messageId });

export const markRead = (messageId: string): Promise<void> =>
  invoke("mark_read", { messageId });

export const fetchMessageBody = (
  accountId: string,
  messageId: string,
): Promise<MessageBodyResponse> =>
  invoke("fetch_message_body", { accountId, messageId });

export const listAttachments = (messageId: string): Promise<Attachment[]> =>
  invoke("list_attachments", { messageId });

export const getAttachmentBytes = (
  attachmentId: string,
): Promise<AttachmentBytesResponse> =>
  invoke("get_attachment_bytes", { attachmentId });

export const moveMessage = (
  accountId: string,
  messageId: string,
  targetFolder: string,
  userApproved: boolean
): Promise<void> =>
  invoke("move_message", { accountId, messageId, targetFolder, userApproved });

export const deleteMessage = (
  messageId: string,
  hard: boolean,
  userApproved: boolean,
): Promise<void> =>
  invoke("delete_message", { messageId, hard, userApproved });

// ── Sync ──────────────────────────────────────────────────────────────────────

export const startSync = (accountId: string): Promise<void> =>
  invoke("start_sync", { accountId });

export const syncStatus = (accountId: string): Promise<SyncStatus> =>
  invoke("sync_status", { accountId });

// ── Voice ─────────────────────────────────────────────────────────────────────

export const startRecording = (): Promise<void> =>
  invoke("start_recording");

export const stopRecording = (): Promise<TranscriptResponse> =>
  invoke("stop_recording");

export const generateDraft = (req: GenerateDraftRequest): Promise<DraftResponse> =>
  invoke("generate_draft", { req });

export const approveAndSend = (req: ApproveSendRequest): Promise<string> =>
  invoke("approve_and_send", { req });

// ── Export ────────────────────────────────────────────────────────────────────

export const exportMessages = (params: {
  accountId?: string;
  folder?: string;
  outputPath: string;
  encrypt: boolean;
  exportPassword?: string;
}): Promise<string> =>
  invoke("export_messages", {
    req: {
      account_id: params.accountId,
      folder: params.folder,
      output_path: params.outputPath,
      encrypt: params.encrypt,
      export_password: params.exportPassword,
    },
  });

// ── Cleanup ──────────────────────────────────────────────────────────────────

export const runCleanup = (
  mode: "scan" | "report" | "quarantine" | "restore" | "delete" | "stats" | "auto-cleanup",
  dryRun: boolean,
  account?: string,
  limit?: number,
  /** Required for "delete" when dryRun is false. Set only after the user confirmed. */
  userApproved = false,
): Promise<string> =>
  invoke("run_cleanup", { mode, dryRun, account, limit, userApproved });

// ── Settings ──────────────────────────────────────────────────────────────────

export const getSettings = (): Promise<AppSettings> =>
  invoke("get_settings");

export const updateSetting = (key: string, value: unknown): Promise<void> =>
  invoke("update_setting", { key, value });
