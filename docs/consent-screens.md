# Consent Screens Specification

## Principles
- Every cloud feature requires a separate, explicit opt-in.
- Consent is granular: transcription ≠ classification ≠ draft generation.
- Consent records who is receiving data, what data classes, for what purpose, and for how long.
- "Session only" option always available.
- Revoking consent is immediate and recorded in audit log.

---

## CS-01: Cloud ASR (speech-to-text)

**Trigger:** User taps "Record" when cloud ASR is configured.

**Display:**

```
┌──────────────────────────────────────────────────────────────────┐
│  Transcription Consent                                           │
│                                                                  │
│  Your voice recording will be sent to:                          │
│  Provider: [OpenAI Whisper API / Riva Cloud / …]                │
│                                                                  │
│  Data sent: Audio recording (PCM, ~{duration}s)                 │
│  Purpose: Speech-to-text transcription                          │
│  Data retention: [provider retention policy]                    │
│  Attachments: Not sent                                           │
│                                                                  │
│  [x] Session only (forget after app restart)                    │
│  [ ] Remember for this provider                                 │
│                                                                  │
│  [Cancel]                    [Allow this session]               │
└──────────────────────────────────────────────────────────────────┘
```

**On consent:** Write `consents` row with scope=`transcription`, provider, data_classes=`["audio"]`, session_only flag.
**Audit:** `consent_granted` event with consent_ref.
**On revoke:** Write revoked_at, audit `consent_revoked`.

---

## CS-02: Cloud AI Classification

**Trigger:** User enables cloud AI classification in Settings.

**Display:**

```
┌──────────────────────────────────────────────────────────────────┐
│  Cloud AI Classification Consent                                 │
│                                                                  │
│  Your email metadata will be sent to:                           │
│  Provider: [Anthropic Claude API / …]                           │
│                                                                  │
│  Data sent: Subject line, sender, recipient domains             │
│  NOT sent: Email body, attachments, full addresses              │
│  Purpose: Folder classification and urgency detection           │
│  Data retention: [provider retention policy]                    │
│                                                                  │
│  [ ] Remember this choice                                        │
│                                                                  │
│  [Cancel]                    [Allow]                            │
└──────────────────────────────────────────────────────────────────┘
```

---

## CS-03: Cloud AI Draft Generation

**Trigger:** User taps "Generate Draft" with cloud AI enabled.

**Display:**

```
┌──────────────────────────────────────────────────────────────────┐
│  AI Draft Consent                                                │
│                                                                  │
│  Your transcript will be sent to:                               │
│  Provider: [provider name]                                       │
│                                                                  │
│  Data sent: Edited transcript text                              │
│  NOT sent: Audio, original email body, attachments             │
│  Purpose: Compose email draft                                   │
│  Data retention: [provider retention policy]                    │
│                                                                  │
│  [x] Session only                                               │
│                                                                  │
│  [Cancel]                    [Allow this session]               │
└──────────────────────────────────────────────────────────────────┘
```

---

## CS-04: Account Disconnect / Wipe

**Trigger:** User selects "Remove account" or "Wipe all data".

```
┌──────────────────────────────────────────────────────────────────┐
│  Remove Account: {alias}                                         │
│                                                                  │
│  This will:                                                      │
│  ✓ Revoke OAuth access (your email remains intact on server)    │
│  ✓ Delete all locally stored messages and attachments           │
│  ✓ Delete account from encrypted database                       │
│  ✓ Remove tokens from OS keychain                               │
│                                                                  │
│  This cannot be undone.                                         │
│                                                                  │
│  [Cancel]                    [Remove Account]                   │
└──────────────────────────────────────────────────────────────────┘
```

**Audit:** `deletion_requested` → `token_revocation` → `deletion_completed`.
