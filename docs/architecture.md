# Architecture — Mail Agent

## System overview

Mail Agent is a local-first, privacy-preserving desktop email client built with Tauri v2 (Rust core + React/TypeScript renderer). It connects to email providers over TLS, stores all data encrypted locally, and never transmits user data to any cloud without explicit opt-in consent.

```
┌─────────────────────────────────────────────────────────┐
│                    Tauri Desktop App                     │
│                                                         │
│  ┌──────────────────────┐    ┌──────────────────────┐   │
│  │   React + TypeScript  │    │      Rust Core        │   │
│  │   (renderer process)  │    │   (main process)      │   │
│  │                       │    │                       │   │
│  │  components/          │    │  commands/    ← IPC   │   │
│  │  store/ (Zustand)     │◄──►│  providers/           │   │
│  │  api/ipc.ts           │    │  storage/             │   │
│  │                       │    │  classification/      │   │
│  │  No FS access         │    │  voice/               │   │
│  │  No direct network    │    │  audit/               │   │
│  │  No secrets           │    │  policy/              │   │
│  └──────────────────────┘    │  crypto/              │   │
│                               │  secrets/             │   │
│                               └───────────┬───────────┘   │
└───────────────────────────────────────────│───────────────┘
                                            │
              ┌─────────────────────────────┼─────────────────────┐
              │                             │                     │
      ┌───────▼──────┐            ┌─────────▼───────┐   ┌────────▼──────────┐
      │  SQLCipher   │            │   OS Keychain    │   │  Local Filesystem │
      │  (AES-256)   │            │  (tokens, keys)  │   │  (.eml, attach.)  │
      └──────────────┘            └─────────────────┘   └───────────────────┘
                                            │
              ┌─────────────────────────────┼─────────────────────┐
              │                             │                     │
      ┌───────▼──────┐            ┌─────────▼──────┐   ┌─────────▼────────┐
      │   Gmail API   │            │  Microsoft      │   │  IMAP/SMTP       │
      │   (TLS 1.3)   │            │  Graph (TLS)   │   │  (TLS 1.2+)      │
      └──────────────┘            └────────────────┘   └──────────────────┘
```

## Layer responsibilities

### UI Layer (`src/`)
- Renders data received from core via IPC
- No filesystem, network, or secret access
- All external actions trigger user confirmation dialogs
- CSP enforced: `default-src 'self'`, no remote resources

### Core Layer (`src-tauri/src/`)
All sensitive logic lives here.

| Module | Responsibility |
|--------|---------------|
| `commands/` | IPC surface (allowlist of named commands) |
| `providers/` | Email provider abstraction + adapters |
| `storage/` | SQLCipher DB init, CRUD, migrations |
| `classification/` | Rules-first classifier + taxonomy routing |
| `voice/` | Audio capture + local ASR |
| `audit/` | JSONL audit logger with HMAC signing |
| `secrets/` | OS keychain wrapper (keyring crate) |
| `crypto/` | AES-256-GCM file encryption + SHA-256 checksums |
| `policy/` | Per-action authorization middleware |
| `error/` | Unified error type (no secret leakage in messages) |

### Provider Connectors (`providers/`)
Each provider implements the `MailProvider` trait:
- `gmail/` — Gmail API REST + OAuth2 PKCE
- `microsoft/` — Microsoft Graph + MSAL PKCE
- `imap/` — IMAP4rev1 + SMTP submission

### Local Storage (`storage/`)
- SQLite encrypted with SQLCipher (AES-256, PBKDF2-HMAC-SHA512, 256,000 iterations)
- Encryption key stored in OS keychain, never on disk in plaintext
- WAL journal mode, foreign keys enabled
- 7 tables: accounts, messages, attachments, classification_rules, audit_events, consents, settings

### Classification Engine (`classification/`)
- Rules evaluated first, in priority order
- AI pass only when no rule matches or confidence is low
- Only metadata + subject fed to classifier (never body — reduces injection surface)
- Body content treated as untrusted; wrapped in clear delimiters if used

### Voice Pipeline (`voice/`)
- Audio captured in memory only (cpal)
- Transcribed locally via whisper-rs (feature-gated)
- Buffer zeroized after transcription
- Cloud ASR requires explicit per-session consent + audit record

### Audit & Policy (`audit/`, `policy/`)
- All events written to append-only JSONL, signed with HMAC-SHA256
- Key stored in OS keychain
- Every irreversible action checked by `PolicyEngine::authorize()` before execution
- AI-triggered actions blocked from irreversible operations (prompt injection protection)

## Data flow: incoming message

```
Provider API → sync_delta() → RawMessage
  → save .eml to disk (canonical copy)
  → compute SHA-256 content hash
  → parse envelope (headers only)
  → upsert into messages table
  → classify via RuleEngine
  → write audit event: message_downloaded + message_classified
  → notify UI via Tauri event
```

## Data flow: voice reply

```
UI: "Record"
  → policy check (allowed)
  → audit: voice_recording_started
  → VoiceRecorder::start()

UI: "Stop"
  → VoiceRecorder::stop() → AudioBuffer (in memory)
  → Transcriber::transcribe(buffer) → Transcript
  → zeroize buffer
  → audit: transcription_completed
  → UI shows transcript for editing

User edits → "Generate Draft"
  → wrap transcript in [USER_VOICE_INPUT] ... [/USER_VOICE_INPUT]
  → generate RFC 5322 draft (local or local AI)
  → audit: draft_generated
  → UI shows full preview (from, to, subject, body)

User reviews → "Send"
  → policy check: SendEmail + user_approved=true
  → provider.send_message()
  → audit: send_approved → send_succeeded
```

## Security boundaries

- Renderer cannot call `fs`, `net`, or `shell` directly
- Renderer receives only sanitized, typed structs from IPC
- Email body is never passed to renderer as raw HTML — served via asset protocol from local .eml
- All external content (subject, body, filenames, headers) treated as untrusted
- Prompt injection mitigations: delimiter wrapping, size limits, sanitization, no raw tool execution from content

## File storage structure

```
$APP_DATA/
├── mail_agent.db          ← encrypted SQLCipher
├── audit.jsonl            ← append-only, HMAC-signed
└── accounts/
    └── {provider}/{alias}/{year}/{month}/{taxonomy}/{message_id}/
        ├── message.eml
        ├── attachments/
        │   └── {filename}
        └── meta.json
```
