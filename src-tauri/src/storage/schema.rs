/// Embedded SQL migrations.
/// Applied in order on DB init. Each migration is idempotent (IF NOT EXISTS).
/// Never modify existing migrations -- add new ones instead.
pub const MIGRATIONS: &[(&str, &str)] = &[("001_initial", MIGRATION_001)];

const MIGRATION_001: &str = r#"
-- ──────────────────────────────────────────────────────────────────────────────
-- Migration 001: initial schema
-- ──────────────────────────────────────────────────────────────────────────────

PRAGMA journal_mode = WAL;
PRAGMA foreign_keys = ON;

-- Applied migration tracking
CREATE TABLE IF NOT EXISTS schema_migrations (
    id          TEXT PRIMARY KEY,
    applied_at  TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);

-- ── Accounts ──────────────────────────────────────────────────────────────────
CREATE TABLE IF NOT EXISTS accounts (
    id              TEXT PRIMARY KEY,           -- UUID
    provider        TEXT NOT NULL,              -- gmail | microsoft | imap
    alias           TEXT NOT NULL,              -- display name / email
    credential_ref  TEXT NOT NULL,              -- keyring key (NOT the secret itself)
    sync_state      TEXT NOT NULL DEFAULT '{}', -- JSON blob (delta token, history_id, etc.)
    enabled         INTEGER NOT NULL DEFAULT 1,
    created_at      TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
    updated_at      TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);

-- ── Messages ──────────────────────────────────────────────────────────────────
CREATE TABLE IF NOT EXISTS messages (
    id              TEXT PRIMARY KEY,           -- UUID (local)
    account_id      TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    provider        TEXT NOT NULL,
    provider_msg_id TEXT NOT NULL,             -- provider's message ID
    conversation_id TEXT,
    folder          TEXT NOT NULL,
    from_addr       TEXT NOT NULL,
    to_addrs        TEXT NOT NULL DEFAULT '[]', -- JSON array
    cc_addrs        TEXT NOT NULL DEFAULT '[]',
    subject         TEXT NOT NULL DEFAULT '',
    date_sent       TEXT,
    date_received   TEXT NOT NULL,
    classification  TEXT,                       -- taxonomy folder path
    urgency         TEXT,                       -- low | normal | high | urgent
    action_needed   INTEGER NOT NULL DEFAULT 0,
    retention_state TEXT NOT NULL DEFAULT 'active', -- active | archived | deleted (by the user) | removed (by a sync)
    eml_path        TEXT,                       -- relative path to .eml file
    content_hash    TEXT,                       -- SHA-256 of raw MIME
    is_read         INTEGER NOT NULL DEFAULT 0,
    has_attachments INTEGER NOT NULL DEFAULT 0,
    created_at      TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
    UNIQUE(account_id, provider_msg_id)
);

CREATE INDEX IF NOT EXISTS idx_messages_account ON messages(account_id);
CREATE INDEX IF NOT EXISTS idx_messages_folder ON messages(folder);
CREATE INDEX IF NOT EXISTS idx_messages_date ON messages(date_received DESC);
CREATE INDEX IF NOT EXISTS idx_messages_classification ON messages(classification);

-- ── Attachments ───────────────────────────────────────────────────────────────
CREATE TABLE IF NOT EXISTS attachments (
    id          TEXT PRIMARY KEY,               -- UUID
    message_id  TEXT NOT NULL REFERENCES messages(id) ON DELETE CASCADE,
    filename    TEXT NOT NULL,
    mime_type   TEXT NOT NULL,
    size_bytes  INTEGER NOT NULL DEFAULT 0,
    local_path  TEXT,                           -- relative path
    checksum    TEXT,                           -- SHA-256
    downloaded  INTEGER NOT NULL DEFAULT 0,
    created_at  TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);

CREATE INDEX IF NOT EXISTS idx_attachments_message ON attachments(message_id);

-- ── Classification Rules ──────────────────────────────────────────────────────
CREATE TABLE IF NOT EXISTS classification_rules (
    id              TEXT PRIMARY KEY,
    account_id      TEXT REFERENCES accounts(id) ON DELETE CASCADE, -- NULL = global
    rule_type       TEXT NOT NULL, -- sender | domain | recipient | subject_regex | attachment_ext | keyword | age | label | priority | exclusion
    pattern         TEXT NOT NULL,
    target_folder   TEXT NOT NULL,
    urgency_override TEXT,
    action_flag     INTEGER NOT NULL DEFAULT 0,
    priority        INTEGER NOT NULL DEFAULT 100,
    enabled         INTEGER NOT NULL DEFAULT 1,
    created_at      TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);

CREATE INDEX IF NOT EXISTS idx_rules_account ON classification_rules(account_id);
CREATE INDEX IF NOT EXISTS idx_rules_priority ON classification_rules(priority);

-- ── Audit Events ──────────────────────────────────────────────────────────────
-- Lightweight index — the full JSONL is the canonical record.
CREATE TABLE IF NOT EXISTS audit_events (
    event_id        TEXT PRIMARY KEY,
    timestamp_utc   TEXT NOT NULL,
    action          TEXT NOT NULL,
    result          TEXT NOT NULL,
    account_id      TEXT,
    actor_type      TEXT NOT NULL,
    correlation_id  TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_audit_action ON audit_events(action);
CREATE INDEX IF NOT EXISTS idx_audit_account ON audit_events(account_id);
CREATE INDEX IF NOT EXISTS idx_audit_time ON audit_events(timestamp_utc DESC);

-- ── Consents ──────────────────────────────────────────────────────────────────
CREATE TABLE IF NOT EXISTS consents (
    id          TEXT PRIMARY KEY,
    scope       TEXT NOT NULL,          -- transcription | classification | draft | summarization | cloud_upload
    provider    TEXT,                   -- cloud AI/ASR provider name if applicable
    data_classes TEXT NOT NULL DEFAULT '[]', -- JSON array of data classes being shared
    granted_at  TEXT NOT NULL,
    expires_at  TEXT,                   -- NULL = session-only if session_only=1 else indefinite
    session_only INTEGER NOT NULL DEFAULT 0,
    revoked_at  TEXT,
    consent_ref TEXT NOT NULL UNIQUE    -- stable reference for audit log
);

-- ── Settings ──────────────────────────────────────────────────────────────────
CREATE TABLE IF NOT EXISTS settings (
    key         TEXT PRIMARY KEY,
    value       TEXT NOT NULL,          -- JSON-encoded value
    updated_at  TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);

-- Default settings
INSERT OR IGNORE INTO settings(key, value) VALUES
    ('gmail_oauth_client_id', '""'),
    ('microsoft_oauth_client_id', '""'),
    ('telemetry_enabled', 'false'),
    ('cloud_ai_enabled', 'false'),
    ('cloud_asr_enabled', 'false'),
    ('quiet_hours_enabled', 'false'),
    ('quiet_hours_start', '"22:00"'),
    ('quiet_hours_end', '"08:00"'),
    ('notification_badge', 'true'),
    ('notification_desktop', 'true'),
    ('default_taxonomy', '"workflow"'),
    ('sync_interval_seconds', '300');
"#;
