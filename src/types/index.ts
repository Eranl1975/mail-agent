// TypeScript types mirroring Rust structs.
// Keep in sync with src-tauri/src/storage/{accounts,messages}.rs and error.rs.

// ── Accounts ──────────────────────────────────────────────────────────────────

export type Provider = "gmail" | "microsoft" | "imap";

export interface Account {
  id: string;
  provider: Provider;
  alias: string;
  /** Address that names the folder of downloaded mail; null when not known. */
  mail_address: string | null;
  credential_ref: string;
  sync_state: Record<string, unknown>;
  enabled: boolean;
  created_at: string;
  updated_at: string;
}

export interface AddAccountRequest {
  provider: Provider;
  alias: string;
}

export interface AddAccountResponse {
  account_id: string;
  provider: Provider;
  alias: string;
}

// ── Messages ──────────────────────────────────────────────────────────────────

export type Urgency = "low" | "normal" | "high" | "urgent";
export type RetentionState = "active" | "archived" | "deleted" | "removed";

export interface Message {
  id: string;
  account_id: string;
  provider: Provider;
  provider_msg_id: string;
  conversation_id: string | null;
  folder: string;
  from_addr: string;
  to_addrs: string[];
  cc_addrs: string[];
  subject: string;
  date_sent: string | null;
  date_received: string;
  classification: string | null;
  urgency: Urgency | null;
  action_needed: boolean;
  retention_state: RetentionState;
  eml_path: string | null;
  content_hash: string | null;
  is_read: boolean;
  has_attachments: boolean;
}

export interface ListMessagesRequest {
  account_id?: string;
  folder?: string;
  classification?: string;
  unread_only: boolean;
  /** Free-text search across from_addr and subject. */
  search?: string;
  limit: number;
  offset: number;
}

export interface Attachment {
  id: string;
  message_id: string;
  filename: string;
  mime_type: string;
  size_bytes: number;
  local_path: string | null;
  checksum: string | null;
  downloaded: boolean;
}

export interface MessageBodyResponse {
  message_id: string;
  text?: string | null;
  html?: string | null;
  has_attachments: boolean;
  attachments: Attachment[];
}

export interface AttachmentBytesResponse {
  attachment_id: string;
  filename: string;
  mime_type: string;
  data_base64: string;
}

// ── Voice / Draft ─────────────────────────────────────────────────────────────

export interface TranscriptResponse {
  transcript_id: string;
  text: string;
  backend: string;
  consent_ref: string | null;
}

export interface DraftResponse {
  draft_id: string;
  account_id: string;
  from: string;
  to: string[];
  subject: string;
  body: string;
  ai_modified: boolean;
}

export interface GenerateDraftRequest {
  transcript_id: string;
  edited_transcript: string;
  in_reply_to_message_id?: string;
}

export interface ApproveSendRequest {
  draft_id: string;
  account_id: string;
  final_from: string;
  final_to: string[];
  final_cc: string[];
  final_subject: string;
  final_body: string;
  user_confirmed: boolean;
}

// ── Settings ──────────────────────────────────────────────────────────────────

export interface AppSettings {
  telemetry_enabled: boolean;
  cloud_ai_enabled: boolean;
  cloud_asr_enabled: boolean;
  quiet_hours_enabled: boolean;
  quiet_hours_start: string;
  quiet_hours_end: string;
  notification_badge: boolean;
  notification_desktop: boolean;
  default_taxonomy: string;
  sync_interval_seconds: number;
  auto_cleanup_enabled: boolean;
}

// ── Sync ──────────────────────────────────────────────────────────────────────

export interface SyncStatus {
  status: "idle" | "syncing" | "error" | "not_implemented";
  last_synced_at?: string;
  error?: string;
}

// ── Error ─────────────────────────────────────────────────────────────────────

export interface AppError {
  kind: string;
  message: string;
}
