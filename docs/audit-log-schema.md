# Audit Log Schema

## Format
Append-only JSONL file (`$APP_DATA/audit.jsonl`).
Each line is one JSON object — one audit event.
Each event is HMAC-SHA256 signed (key in OS keychain).

## Event object

```jsonc
{
  "event_id": "550e8400-e29b-41d4-a716-446655440000",  // UUID v4
  "timestamp_utc": "2026-05-15T10:23:45Z",             // RFC 3339
  "actor_type": "user",                                 // user | system | provider | ai
  "actor_id": "user@example.com",                       // optional
  "account_id": "acct-uuid",                            // optional
  "provider": "gmail",                                  // optional
  "message_ref": "msg-uuid",                            // optional — local message ID
  "action": "send_approved",                            // see event list below
  "result": "success",                                  // success | failure | denied
  "reason_code": null,                                  // optional error code
  "policy_version": "1.0",
  "consent_ref": "consent-uuid",                        // optional — references consents table
  "hash_of_artifact": "sha256:abc...",                  // optional — checksum of affected file
  "correlation_id": "corr-uuid",                        // groups related events
  "signature": "hmac-sha256-hex..."                     // always present
}
```

## Constraints
- No raw secret values (tokens, keys, passwords)
- No full message body by default
- No personal data beyond what is listed in this schema
- `actor_id` may be omitted if not meaningful for the event

## Required events

| action | actor_type | When logged |
|--------|-----------|-------------|
| `login_started` | user | OAuth browser flow opened |
| `login_succeeded` | system | Tokens received and stored |
| `login_failed` | system | OAuth error received |
| `token_refreshed` | system | Access token refreshed |
| `token_refresh_failed` | system | Refresh failed |
| `sync_started` | system | Delta/full sync begins |
| `sync_completed` | system | Sync finished (add count in reason_code) |
| `sync_failed` | system | Sync error |
| `message_downloaded` | system | .eml saved to disk |
| `message_classified` | system | Classification rule applied (rule_id in reason_code) |
| `message_moved` | user/ai | Message moved to folder |
| `attachment_saved` | system | Attachment written to disk |
| `voice_recording_started` | user | Mic capture started |
| `voice_recording_stopped` | user | Mic capture ended |
| `transcription_completed` | system | ASR finished (backend in reason_code) |
| `transcription_failed` | system | ASR error |
| `draft_generated` | system/ai | Draft created from transcript |
| `send_approved` | user | User confirmed send in UI |
| `send_rejected` | user | User cancelled send |
| `send_succeeded` | system | Provider accepted message |
| `send_failed` | system | Provider rejected message |
| `deletion_requested` | user | User requested delete |
| `deletion_completed` | system | Local + remote delete confirmed |
| `export_created` | user | Export bundle created |
| `backup_created` | system | Backup created |
| `consent_granted` | user | User opted in to cloud feature |
| `consent_revoked` | user | User opted out |
| `policy_denied` | system | Action blocked by policy engine |

## Verification

To verify a log file:
1. For each line, parse JSON, extract `signature`, set `signature=null`
2. Re-serialize the object (same key order)
3. Compute HMAC-SHA256 with the audit HMAC key from OS keychain
4. Compare to extracted signature

Any mismatch indicates tampering or key rotation.
