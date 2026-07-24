"""
Gmail -> Local Mail Archive downloader (cross-platform)
=======================================================
Downloads emails from Gmail, organises by sender, extracts attachments
(PDFs, images, docs, etc.), and generates browser-readable HTML files.

  {BASE_DIR}/
    {your@gmail.com}/
      {Sender Name (sender@email.com)}/
        {date}_{subject}.eml           <- raw email
        {date}_{subject}.html          <- open in browser
        attachments/
          {date}_{original_filename}   <- PDF, DOCX, images, etc.

Default storage locations:
  - Windows: C:\\MailAgentEmails\\accounts\\
  - macOS:   ~/Library/Application Support/MailAgent/emails/accounts/
  - Linux:   ~/.local/share/mailagent/emails/accounts/

Features:
  - INCREMENTAL: remembers the last sync date and only fetches new emails
  - RESUME: if interrupted, re-run and it skips already-downloaded emails
  - GENERAL: works for any Gmail account — pass email/password via CLI,
    credentials file, or interactive prompt
  - SCHEDULED: can register automatic monthly sync (Task Scheduler on
    Windows, launchd on macOS, cron on Linux)
  - AUTO-CLEANUP: removes commercial/promotional emails after sync

Requirements:
  - Gmail IMAP enabled:
      Gmail -> Settings -> See all settings -> Forwarding and POP/IMAP
      -> Enable IMAP -> Save Changes
  - App Password (not your normal Gmail password):
      Google Account -> Security -> 2-Step Verification -> App Passwords
      -> Select app: Mail -> Generate
      Use the 16-character password shown.

Usage:
  # Interactive (prompts for email & password):
  python sync_gmail.py

  # CLI arguments (for automation):
  python sync_gmail.py --email you@gmail.com --password YOUR_APP_PASSWORD

  # Credentials file (safest for automation):
  python sync_gmail.py --credentials /path/to/credentials.json

  # First run for a new account (downloads ALL emails):
  python sync_gmail.py --email you@gmail.com --password PASS --full

  # Install scheduled sync job (monthly):
  python sync_gmail.py --install-scheduler --email you@gmail.com --credentials creds.json
"""

import argparse
import imaplib
import email
import html as html_mod
import json
import os
import re
import sys
import time
import getpass
from datetime import datetime, timedelta
from email.header import decode_header, make_header
from email.utils import parseaddr

# ── CRITICAL: raise imaplib response size limit ──────────────────────────────
# Default is 10,000 bytes which truncates the UID list for large mailboxes,
# causing only a fraction of emails to be downloaded.
imaplib._MAXLINE = 10_000_000

def _default_base_dir() -> str:
    """Resolve the platform-appropriate mail data directory."""
    if sys.platform == "win32":
        return r"C:\MailAgentEmails\accounts"
    elif sys.platform == "darwin":
        return os.path.expanduser("~/Library/Application Support/MailAgent/emails/accounts")
    else:
        xdg = os.environ.get("XDG_DATA_HOME", os.path.expanduser("~/.local/share"))
        return os.path.join(xdg, "mailagent", "emails", "accounts")


BASE_DIR = os.environ.get("MAIL_AGENT_BASE_DIR", _default_base_dir())


# ═══════════════════════════════════════════════════════════════════════════════
# Resume tracker — persists completed UIDs to disk so re-runs skip them
# ═══════════════════════════════════════════════════════════════════════════════

class ResumeTracker:
    """Tracks which UIDs have been downloaded and last sync date.
    Saved to a JSON file on disk."""

    def __init__(self, account_dir: str):
        self.path = os.path.join(account_dir, "_sync_progress.json")
        self.done_uids = set()
        self.last_sync_date = None  # ISO date string (YYYY-MM-DD)
        self._load()

    def _load(self):
        if os.path.exists(self.path):
            try:
                with open(self.path, "r") as f:
                    data = json.load(f)
                self.done_uids = set(data.get("done_uids", []))
                self.last_sync_date = data.get("last_sync_date")
            except Exception:
                self.done_uids = set()

    def save(self):
        tmp = self.path + ".tmp"
        with open(tmp, "w") as f:
            json.dump({
                "done_uids": list(self.done_uids),
                "last_sync_date": self.last_sync_date,
            }, f)
        # Atomic rename
        if os.path.exists(self.path):
            os.remove(self.path)
        os.rename(tmp, self.path)

    def is_done(self, uid: str) -> bool:
        return uid in self.done_uids

    def mark_done(self, uid: str):
        self.done_uids.add(uid)

    def count(self) -> int:
        return len(self.done_uids)

    def update_sync_date(self):
        """Set last_sync_date to today."""
        self.last_sync_date = datetime.now().strftime("%Y-%m-%d")

    def get_imap_since(self) -> str | None:
        """Return IMAP SINCE date string (e.g. '01-Jul-2026') or None for full sync.
        Uses 2 days before last_sync_date as safety margin."""
        if not self.last_sync_date:
            return None
        try:
            dt = datetime.strptime(self.last_sync_date, "%Y-%m-%d")
            dt -= timedelta(days=2)  # overlap to catch stragglers
            return dt.strftime("%d-%b-%Y")
        except (ValueError, TypeError):
            return None


# ═══════════════════════════════════════════════════════════════════════════════
# Helpers
# ═══════════════════════════════════════════════════════════════════════════════

def safe_name(text: str, max_len: int = 80) -> str:
    text = str(text)
    text = re.sub(r'[\\/:*?"<>|\x00-\x1f]', '_', text)
    text = re.sub(r'\s+', ' ', text)
    text = text.strip(". ")
    return text[:max_len] or "untitled"


def decode_header_value(raw: str) -> str:
    if not raw:
        return ""
    try:
        return str(make_header(decode_header(raw)))
    except Exception:
        return raw


def decode_subject(msg) -> str:
    return decode_header_value(msg.get("Subject", "")) or "(no subject)"


def decode_date(msg) -> str:
    raw = msg.get("Date", "")
    try:
        dt = email.utils.parsedate_to_datetime(raw)
        return dt.strftime("%Y-%m-%d")
    except Exception:
        return "0000-00-00"


def decode_date_full(msg) -> str:
    raw = msg.get("Date", "")
    try:
        dt = email.utils.parsedate_to_datetime(raw)
        return dt.strftime("%Y-%m-%d %H:%M")
    except Exception:
        return ""


def get_sender_folder_name(msg) -> str:
    raw_from = decode_header_value(msg.get("From", ""))
    display_name, addr = parseaddr(raw_from)
    addr = addr.lower().strip()
    display_name = display_name.strip()
    if addr and display_name:
        return safe_name(f"{display_name} ({addr})")
    elif addr:
        return safe_name(addr)
    elif display_name:
        return safe_name(display_name)
    return "unknown_sender"


def get_text_body(msg) -> str:
    if msg.is_multipart():
        html_part = None
        text_part = None
        for part in msg.walk():
            ct = part.get_content_type()
            cd = str(part.get("Content-Disposition", ""))
            if "attachment" in cd:
                continue
            if ct == "text/plain" and text_part is None:
                text_part = part
            elif ct == "text/html" and html_part is None:
                html_part = part
        chosen = html_part or text_part
        if chosen:
            payload = chosen.get_payload(decode=True)
            if payload is None:
                return "(no body)"
            charset = chosen.get_content_charset() or "utf-8"
            try:
                return payload.decode(charset, errors="replace")
            except Exception:
                return payload.decode("utf-8", errors="replace")
        return "(no body)"
    else:
        payload = msg.get_payload(decode=True)
        if payload:
            charset = msg.get_content_charset() or "utf-8"
            try:
                return payload.decode(charset, errors="replace")
            except Exception:
                return payload.decode("utf-8", errors="replace")
        return "(no body)"


# ═══════════════════════════════════════════════════════════════════════════════
# Attachment extraction
# ═══════════════════════════════════════════════════════════════════════════════

def _ext_from_ct(content_type: str) -> str:
    mapping = {
        "application/pdf": "pdf",
        "application/msword": "doc",
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document": "docx",
        "application/vnd.ms-excel": "xls",
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet": "xlsx",
        "application/vnd.ms-powerpoint": "ppt",
        "application/vnd.openxmlformats-officedocument.presentationml.presentation": "pptx",
        "application/zip": "zip",
        "application/x-zip-compressed": "zip",
        "application/x-rar-compressed": "rar",
        "application/x-7z-compressed": "7z",
        "application/gzip": "gz",
        "application/json": "json",
        "application/xml": "xml",
        "application/rtf": "rtf",
        "text/csv": "csv",
        "text/xml": "xml",
        "text/calendar": "ics",
        "image/jpeg": "jpg",
        "image/png": "png",
        "image/gif": "gif",
        "image/bmp": "bmp",
        "image/webp": "webp",
        "image/tiff": "tiff",
        "image/svg+xml": "svg",
        "audio/mpeg": "mp3",
        "audio/wav": "wav",
        "audio/ogg": "ogg",
        "video/mp4": "mp4",
        "video/mpeg": "mpeg",
        "video/quicktime": "mov",
        "message/rfc822": "eml",
    }
    ct = content_type.lower().strip()
    if ct in mapping:
        return mapping[ct]
    if "/" in ct:
        sub = ct.split("/")[-1].replace("x-", "").replace("vnd.", "")
        return sub[:10]
    return "bin"


def extract_attachments(msg, attach_dir: str, date_str: str) -> list:
    """Extract and save ALL attachments from an email."""
    saved = []

    if not msg.is_multipart():
        ct = msg.get_content_type()
        if ct not in ("text/plain", "text/html"):
            payload = msg.get_payload(decode=True)
            if payload and len(payload) > 0:
                fn = msg.get_filename()
                fn = decode_header_value(fn) if fn else f"attachment.{_ext_from_ct(ct)}"
                saved.append(_save_attachment(attach_dir, date_str, fn, payload))
        return saved

    for part in msg.walk():
        if part.get_content_maintype() == "multipart":
            continue

        ct = part.get_content_type()
        cd = str(part.get("Content-Disposition", "")).lower()
        fn = part.get_filename()
        if fn:
            fn = decode_header_value(fn)

        is_attachment = False

        if "attachment" in cd:
            is_attachment = True
        elif fn and ct not in ("text/plain", "text/html"):
            is_attachment = True
        elif "inline" in cd and fn:
            is_attachment = True
        elif ct.startswith(("application/", "image/", "audio/", "video/")) or ct == "message/rfc822":
            payload_check = part.get_payload(decode=True)
            if payload_check and len(payload_check) > 500:
                is_attachment = True
                fn = fn or f"file.{_ext_from_ct(ct)}"
        elif ct == "text/calendar":
            is_attachment = True
            fn = fn or "invite.ics"

        if not is_attachment:
            continue

        payload = part.get_payload(decode=True)
        if payload is None or len(payload) == 0:
            continue

        if not fn:
            fn = f"attachment.{_ext_from_ct(ct)}"

        saved.append(_save_attachment(attach_dir, date_str, fn, payload))

    return saved


def _save_attachment(attach_dir: str, date_str: str, filename: str, data: bytes):
    safe_fn = safe_name(filename, max_len=120)
    full_fn = f"{date_str}_{safe_fn}"

    os.makedirs(attach_dir, exist_ok=True)
    path = os.path.join(attach_dir, full_fn)

    if os.path.exists(path):
        base, ext = os.path.splitext(full_fn)
        n = 1
        while os.path.exists(path):
            path = os.path.join(attach_dir, f"{base}_{n}{ext}")
            n += 1

    with open(path, "wb") as f:
        f.write(data)
    return (filename, path)


# ═══════════════════════════════════════════════════════════════════════════════
# HTML generation
# ═══════════════════════════════════════════════════════════════════════════════

def generate_html(msg, attachment_files) -> str:
    subject = decode_subject(msg)
    from_addr = decode_header_value(msg.get("From", ""))
    to_addr = decode_header_value(msg.get("To", ""))
    cc_addr = decode_header_value(msg.get("Cc", ""))
    date_str = decode_date_full(msg)
    body = get_text_body(msg)

    is_html_body = "<html" in body.lower() or "<body" in body.lower() or "<div" in body.lower()
    if is_html_body:
        body_match = re.search(r'<body[^>]*>(.*?)</body>', body, re.DOTALL | re.IGNORECASE)
        body_content = body_match.group(1) if body_match else body
    else:
        body_content = f'<pre style="white-space:pre-wrap;word-wrap:break-word;font-family:inherit">{html_mod.escape(body)}</pre>'

    att_html = ""
    if attachment_files:
        att_items = []
        for orig_name, saved_path in attachment_files:
            rel_path = os.path.join("attachments", os.path.basename(saved_path))
            att_items.append(
                f'<li><a href="{html_mod.escape(rel_path)}">{html_mod.escape(orig_name)}</a>'
                f' <span style="color:#888;font-size:0.85em">({_human_size(saved_path)})</span></li>'
            )
        att_html = f'<div class="attachments"><strong>Attachments ({len(attachment_files)}):</strong><ul>{"".join(att_items)}</ul></div>'

    cc_line = f'<div class="field"><span class="label">Cc:</span> {html_mod.escape(cc_addr)}</div>' if cc_addr else ""

    return f"""<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="UTF-8">
<meta name="viewport" content="width=device-width, initial-scale=1.0">
<title>{html_mod.escape(subject)}</title>
<style>
  body {{
    font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif;
    max-width: 900px; margin: 20px auto; padding: 20px;
    background: #f5f5f5; color: #333;
  }}
  .header {{
    background: #fff; border: 1px solid #ddd; border-radius: 8px;
    padding: 20px; margin-bottom: 16px;
  }}
  .subject {{ font-size: 1.4em; font-weight: 600; margin-bottom: 12px; color: #1a1a1a; }}
  .field {{ margin: 4px 0; font-size: 0.95em; }}
  .label {{ font-weight: 600; color: #555; }}
  .body-content {{
    background: #fff; border: 1px solid #ddd; border-radius: 8px;
    padding: 20px; line-height: 1.6;
  }}
  .attachments {{
    background: #e8f5e9; border: 1px solid #4caf50; border-radius: 8px;
    padding: 12px 20px; margin-top: 16px; font-size: 0.9em;
  }}
  .attachments ul {{ margin: 6px 0 0 0; padding-left: 20px; }}
  .attachments a {{ color: #1565c0; text-decoration: none; }}
  .attachments a:hover {{ text-decoration: underline; }}
  img {{ max-width: 100%; height: auto; }}
</style>
</head>
<body>
<div class="header">
  <div class="subject">{html_mod.escape(subject)}</div>
  <div class="field"><span class="label">From:</span> {html_mod.escape(from_addr)}</div>
  <div class="field"><span class="label">To:</span> {html_mod.escape(to_addr)}</div>
  {cc_line}
  <div class="field"><span class="label">Date:</span> {html_mod.escape(date_str)}</div>
</div>
<div class="body-content">
{body_content}
</div>
{att_html}
</body>
</html>"""


def _human_size(path):
    try:
        size = os.path.getsize(path)
    except OSError:
        return "?"
    for unit in ("B", "KB", "MB", "GB"):
        if size < 1024:
            return f"{size:.0f} {unit}" if unit == "B" else f"{size:.1f} {unit}"
        size /= 1024
    return f"{size:.1f} TB"


def save_unique(directory: str, filename: str, write_fn):
    path = os.path.join(directory, filename)
    if not os.path.exists(path):
        write_fn(path)
        return path
    base, ext = os.path.splitext(filename)
    n = 1
    while os.path.exists(path):
        path = os.path.join(directory, f"{base}_{n}{ext}")
        n += 1
    write_fn(path)
    return path


# ═══════════════════════════════════════════════════════════════════════════════
# IMAP connection + fetching (with robust reconnect)
# ═══════════════════════════════════════════════════════════════════════════════

def connect_imap(email_addr, password, max_attempts=5):
    """Connect and login to Gmail IMAP with retries."""
    for attempt in range(1, max_attempts + 1):
        try:
            imap = imaplib.IMAP4_SSL("imap.gmail.com", 993)
            imap.login(email_addr, password)
            return imap
        except Exception as e:
            if attempt == max_attempts:
                raise
            wait = min(30, 5 * attempt)
            print(f"\n    [connect] attempt {attempt}/{max_attempts} failed: {e}")
            print(f"    waiting {wait}s before retry...", end="", flush=True)
            time.sleep(wait)
            print(" retrying")
    raise RuntimeError("unreachable")


def fetch_all_uids(imap, folder, since_date=None):
    """Select folder and return UIDs using UID SEARCH.
    If since_date is provided (IMAP format, e.g. '01-Jul-2026'), only
    fetches emails received on or after that date (incremental sync)."""
    try:
        status, data = imap.select(f'"{folder}"', readonly=True)
        if status != "OK":
            print(f"  [skip] cannot select folder: {folder}")
            return []
    except Exception as e:
        print(f"  [skip] {folder}: {e}")
        return []

    if since_date:
        criteria = f'(SINCE {since_date})'
        status, data = imap.uid("search", None, criteria)
    else:
        status, data = imap.uid("search", None, "ALL")

    if status != "OK":
        return []

    uid_list = data[0].split()
    return uid_list


def fetch_folder(imap, folder, account_dir, email_addr, password, tracker,
                 since_date=None):
    """Download messages in `folder`, sort into sender subfolders.
    If since_date is set, only fetches emails after that date (incremental).
    Uses UID commands. Reconnects on timeout. Saves progress to disk after each batch."""

    uid_list = fetch_all_uids(imap, folder, since_date=since_date)
    if not uid_list:
        print(f"  {folder}: empty")
        return 0, imap

    # Convert to strings for comparison with tracker
    uid_strings = [u.decode() if isinstance(u, bytes) else u for u in uid_list]

    # Filter out already-downloaded UIDs (resume support from disk)
    new_uids = [u for u in uid_strings if not tracker.is_done(u)]
    total = len(uid_strings)
    skipped = total - len(new_uids)
    if skipped:
        print(f"  {folder}: {total} total ({skipped} already done, {len(new_uids)} remaining)")
    else:
        print(f"  {folder}: {total} messages")

    if not new_uids:
        print(f"    -> all already downloaded, nothing to do")
        return 0, imap

    saved = 0
    attachment_count = 0
    batch_size = 20  # smaller batches = fewer emails lost on crash
    save_interval = 5  # save progress to disk every N batches
    batch_num = 0

    for i in range(0, len(new_uids), batch_size):
        batch = new_uids[i : i + batch_size]
        # UID fetch needs bytes
        uid_range = ",".join(batch)

        pct = min(100, int((i + len(batch)) / len(new_uids) * 100))
        overall_done = skipped + i + len(batch)
        print(f"\r    [{overall_done}/{total}] ({pct}% of remaining) "
              f"saved: {saved}, attachments: {attachment_count}       ", end="", flush=True)

        # ── Fetch with robust retry + reconnect ──────────────────────────
        msgs = None
        for attempt in range(1, 6):  # up to 5 attempts per batch
            try:
                status, result = imap.uid("fetch", uid_range, "(RFC822)")
                if status == "OK":
                    msgs = result
                    break
                else:
                    print(f"\n    [warn] fetch returned {status}, retrying...")
            except Exception as e:
                print(f"\n    [warn] fetch failed (attempt {attempt}/5): {e}")

            # Reconnect
            wait = min(60, 10 * attempt)
            print(f"    waiting {wait}s then reconnecting...", end="", flush=True)
            time.sleep(wait)
            try:
                try:
                    imap.logout()
                except Exception:
                    pass
                imap = connect_imap(email_addr, password)
                imap.select(f'"{folder}"', readonly=True)
                print(" OK")
            except Exception as e2:
                print(f" reconnect failed: {e2}")
                if attempt == 5:
                    print(f"\n    [ERROR] giving up on batch {i//batch_size + 1} after 5 attempts")

        if msgs is None:
            # Skip this batch, continue with next
            continue

        # ── Process fetched messages ─────────────────────────────────────
        batch_idx = 0
        for item in msgs:
            if not isinstance(item, tuple):
                continue
            raw_bytes = item[1]
            try:
                msg = email.message_from_bytes(raw_bytes)
            except Exception:
                batch_idx += 1
                continue

            sender_folder = get_sender_folder_name(msg)
            sender_dir = os.path.join(account_dir, sender_folder)
            os.makedirs(sender_dir, exist_ok=True)

            subject = safe_name(decode_subject(msg))
            date_str = decode_date(msg)
            base_name = f"{date_str}_{subject}"

            # Save .eml
            save_unique(
                sender_dir,
                f"{base_name}.eml",
                lambda p, rb=raw_bytes: _write_bytes(p, rb),
            )

            # Extract attachments
            attach_dir = os.path.join(sender_dir, "attachments")
            att_files = extract_attachments(msg, attach_dir, date_str)
            attachment_count += len(att_files)

            # Save .html
            html_content = generate_html(msg, att_files)
            save_unique(
                sender_dir,
                f"{base_name}.html",
                lambda p, hc=html_content: _write_text(p, hc),
            )

            saved += 1
            batch_idx += 1

        # Mark all UIDs in this batch as done
        for uid in batch:
            tracker.mark_done(uid)

        # Save progress to disk periodically
        batch_num += 1
        if batch_num % save_interval == 0:
            tracker.save()

    # Final save
    tracker.save()
    print(f"\n    -> saved {saved} emails, {attachment_count} attachments")
    return saved, imap


def _write_bytes(path, data):
    with open(path, "wb") as f:
        f.write(data)


def _write_text(path, text):
    with open(path, "w", encoding="utf-8") as f:
        f.write(text)


def list_folders(imap):
    status, folders = imap.list()
    if status != "OK":
        return []

    names = []
    for folder_data in folders:
        if not folder_data:
            continue
        parts = folder_data.decode(errors="replace").split('"')
        if len(parts) >= 3:
            name = parts[-2] if parts[-1].strip() == "" else parts[-1].strip()
        else:
            name = folder_data.decode(errors="replace").rsplit(" ", 1)[-1].strip('"')
        name = name.strip()
        if name:
            names.append(name)
    return names


# ═══════════════════════════════════════════════════════════════════════════════
# Windows Task Scheduler installer
# ═══════════════════════════════════════════════════════════════════════════════

def _resolve_credentials(email_addr, credentials_path=None, password=None):
    """Ensure a credentials file exists for scheduled sync. Returns (cmd_extra_args, creds_path)."""
    if credentials_path:
        return f' --credentials "{os.path.abspath(credentials_path)}"', os.path.abspath(credentials_path)
    elif password:
        creds_dir = os.path.join(BASE_DIR, ".credentials")
        os.makedirs(creds_dir, exist_ok=True)
        creds_path = os.path.join(creds_dir, f"{safe_name(email_addr)}.json")
        with open(creds_path, "w") as f:
            json.dump({"email": email_addr, "password": password}, f)
        print(f"  Credentials saved to: {creds_path}")
        return f' --credentials "{creds_path}"', creds_path
    else:
        print("[ERROR] --credentials or --password required for scheduler.")
        sys.exit(1)


def _install_scheduler_macos(email_addr, credentials_path=None, password=None):
    """Create a macOS launchd plist to run sync monthly."""
    creds_extra, creds_path = _resolve_credentials(email_addr, credentials_path, password)

    label = f"com.mailagent.sync.{safe_name(email_addr)}"
    plist_dir = os.path.expanduser("~/Library/LaunchAgents")
    os.makedirs(plist_dir, exist_ok=True)
    plist_path = os.path.join(plist_dir, f"{label}.plist")

    script_path = os.path.abspath(__file__)
    python_path = sys.executable

    plist_content = f"""<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN"
  "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key>
  <string>{label}</string>
  <key>ProgramArguments</key>
  <array>
    <string>{python_path}</string>
    <string>{script_path}</string>
    <string>--credentials</string>
    <string>{creds_path}</string>
  </array>
  <key>StartCalendarInterval</key>
  <dict>
    <key>Day</key>
    <integer>1</integer>
    <key>Hour</key>
    <integer>3</integer>
    <key>Minute</key>
    <integer>0</integer>
  </dict>
  <key>StandardOutPath</key>
  <string>{os.path.join(BASE_DIR, '_sync_stdout.log')}</string>
  <key>StandardErrorPath</key>
  <string>{os.path.join(BASE_DIR, '_sync_stderr.log')}</string>
</dict>
</plist>
"""
    with open(plist_path, "w") as f:
        f.write(plist_content)

    import subprocess
    # Unload if already loaded, then load
    subprocess.run(["launchctl", "unload", plist_path], capture_output=True)
    result = subprocess.run(["launchctl", "load", plist_path], capture_output=True, text=True)

    if result.returncode == 0:
        print(f"\n  LaunchAgent created: {plist_path}")
        print(f"  Schedule: 1st of every month at 03:00")
        print()
        print(f"  To verify: launchctl list | grep {label}")
        print(f"  To unload: launchctl unload {plist_path}")
        print(f"  To delete: rm {plist_path}")
    else:
        print(f"[ERROR] Failed to load LaunchAgent: {result.stderr}")
        sys.exit(1)


def install_scheduler(email_addr, credentials_path=None, password=None):
    """Create a platform-appropriate scheduled task to run sync monthly."""
    if sys.platform == "darwin":
        return _install_scheduler_macos(email_addr, credentials_path, password)

    # Windows Task Scheduler
    import subprocess
    creds_extra, _ = _resolve_credentials(email_addr, credentials_path, password)

    script_path = os.path.abspath(__file__)
    task_name = f"MailAgent_Sync_{safe_name(email_addr)}"
    cmd_args = f'"{sys.executable}" "{script_path}"{creds_extra}'

    # Delete existing task if any
    subprocess.run(
        ["schtasks", "/Delete", "/TN", task_name, "/F"],
        capture_output=True,
    )

    # Create monthly task (runs on 1st of every month at 03:00)
    result = subprocess.run(
        [
            "schtasks", "/Create",
            "/TN", task_name,
            "/TR", cmd_args,
            "/SC", "MONTHLY",
            "/D", "1",
            "/ST", "03:00",
            "/RL", "HIGHEST",
            "/F",
        ],
        capture_output=True, text=True,
    )

    if result.returncode == 0:
        print(f"\n  Scheduled task created: {task_name}")
        print(f"  Schedule: 1st of every month at 03:00")
        print(f"  Command: {cmd_args}")
        print()
        print("  To verify: schtasks /Query /TN " + task_name)
        print("  To run now: schtasks /Run /TN " + task_name)
        print("  To delete:  schtasks /Delete /TN " + task_name + " /F")
    else:
        print(f"[ERROR] Failed to create scheduled task: {result.stderr}")
        sys.exit(1)


# ═══════════════════════════════════════════════════════════════════════════════
# Post-sync cleanup
# ═══════════════════════════════════════════════════════════════════════════════

def run_post_sync_cleanup(email_addr, total_saved):
    """Run the cleanup tool to remove commercial/promotional emails."""
    if total_saved <= 0:
        return
    print()
    print("Running post-sync cleanup (removing commercial emails)...")
    try:
        import subprocess
        cleanup_script = os.path.join(os.path.dirname(__file__), "mail_cleanup.py")
        if os.path.exists(cleanup_script):
            result = subprocess.run(
                [sys.executable, cleanup_script, "auto-cleanup",
                 "--account", email_addr],
                capture_output=True, text=True, encoding="utf-8", errors="replace",
            )
            if result.returncode == 0:
                for line in result.stdout.splitlines():
                    if any(kw in line for kw in ("Deleted:", "Moved:", "Freed:", "AUTO-CLEANUP COMPLETE")):
                        print(f"  {line.strip()}")
            else:
                print(f"  Cleanup finished with warnings (exit code {result.returncode})")
        else:
            print(f"  Cleanup script not found: {cleanup_script}")
    except Exception as e:
        print(f"  Cleanup error (non-fatal): {e}")


# ═══════════════════════════════════════════════════════════════════════════════
# Main
# ═══════════════════════════════════════════════════════════════════════════════

def parse_args():
    parser = argparse.ArgumentParser(
        description=f"Gmail -> {BASE_DIR} downloader",
        formatter_class=argparse.RawDescriptionHelpFormatter,
    )
    parser.add_argument("--email", help="Gmail address")
    parser.add_argument("--password", help="Gmail App Password")
    parser.add_argument("--credentials", help="Path to credentials JSON file "
                        '(format: {"email": "...", "password": "..."})')
    parser.add_argument("--full", action="store_true",
                        help="Force full sync (ignore last sync date)")
    parser.add_argument("--install-scheduler", action="store_true",
                        help="Install Windows Task Scheduler job (monthly)")
    return parser.parse_args()


def load_credentials(args):
    """Resolve email + password from CLI args, credentials file, or interactive."""
    email_addr = args.email
    password = args.password

    # Try credentials file
    if args.credentials:
        try:
            with open(args.credentials, "r") as f:
                creds = json.load(f)
            email_addr = email_addr or creds.get("email")
            password = password or creds.get("password")
        except Exception as e:
            print(f"[ERROR] Cannot read credentials file: {e}")
            sys.exit(1)

    # Interactive fallback
    if not email_addr:
        print("You need an App Password - NOT your normal Gmail password.")
        print("Get one at: myaccount.google.com -> Security -> App passwords")
        print()
        email_addr = input("Gmail address: ").strip()
        if not email_addr:
            print("No address provided. Exiting.")
            sys.exit(1)

    if not password:
        password = getpass.getpass("App password (16 chars, no spaces): ").replace(" ", "")
        if not password:
            print("No password provided. Exiting.")
            sys.exit(1)

    return email_addr, password


def main():
    args = parse_args()

    print("=" * 60)
    print(f"  Gmail -> {BASE_DIR}")
    print("  Incremental | By SENDER | Attachments | RESUME support")
    print("  Readable in browser (cross-platform)")
    print("=" * 60)
    print()

    email_addr, password = load_credentials(args)

    # Handle scheduler installation
    if args.install_scheduler:
        install_scheduler(email_addr, args.credentials, password)
        return

    # Connect
    print("Connecting to imap.gmail.com:993 ...", end="", flush=True)
    try:
        imap = connect_imap(email_addr, password)
    except Exception as e:
        print(f"\n[ERROR] Login failed: {e}")
        print("Check your app password and that IMAP is enabled in Gmail settings.")
        sys.exit(1)
    print(" OK")

    # Destination — use email address directly (not safe_name) for consistency
    account_dir = os.path.join(BASE_DIR, safe_name(email_addr))
    os.makedirs(account_dir, exist_ok=True)
    print(f"\nSaving to: {account_dir}")

    # Resume tracker (also holds last sync date)
    tracker = ResumeTracker(account_dir)

    # Determine sync mode: incremental or full
    since_date = None
    if not args.full and tracker.last_sync_date:
        since_date = tracker.get_imap_since()
        print(f"  INCREMENTAL SYNC: fetching emails since {tracker.last_sync_date}")
        print(f"  (IMAP SINCE: {since_date})")
    else:
        if tracker.count() > 0:
            print(f"  FULL SYNC (resuming): {tracker.count()} emails already downloaded")
        else:
            print("  FULL SYNC: first run, downloading all emails")

    if tracker.count() > 0:
        print(f"  {tracker.count()} emails already in tracker, will skip duplicates")
    print()

    # List all folders
    folders = list_folders(imap)
    if not folders:
        print("[ERROR] Could not list Gmail folders.")
        try:
            imap.logout()
        except Exception:
            pass
        sys.exit(1)

    print(f"Found {len(folders)} folders/labels:")
    for f in folders:
        print(f"  * {f}")
    print()

    # Use [Gmail]/All Mail to get EVERY email once (no duplicates)
    all_mail_folder = None
    for f in folders:
        if "All Mail" in f or "כל הדואר" in f or "Tous les messages" in f or "Alle Nachrichten" in f:
            all_mail_folder = f
            break

    if all_mail_folder:
        mode = "new emails" if since_date else "ALL emails"
        print(f"Using '{all_mail_folder}' to download {mode}...")
        print()
        total_saved, imap = fetch_folder(imap, all_mail_folder, account_dir,
                                          email_addr, password, tracker,
                                          since_date=since_date)
    else:
        print("'All Mail' folder not found. Scanning individual folders...")
        print()
        skip = {"[Gmail]/Important", "[Gmail]/Starred"}
        total_saved = 0
        for folder in folders:
            if folder in skip:
                continue
            count, imap = fetch_folder(imap, folder, account_dir,
                                        email_addr, password, tracker,
                                        since_date=since_date)
            total_saved += count

    try:
        imap.logout()
    except Exception:
        pass

    # Update last sync date
    tracker.update_sync_date()
    tracker.save()

    # Final stats from disk
    total_attachments = 0
    for root, dirs, files in os.walk(account_dir):
        if os.path.basename(root) == "attachments":
            total_attachments += len(files)

    sender_folders = [d for d in os.listdir(account_dir)
                      if os.path.isdir(os.path.join(account_dir, d))]

    print()
    print("=" * 60)
    print(f"  DONE!")
    print(f"  {total_saved} new emails saved this run")
    print(f"  {tracker.count()} total emails downloaded (all runs)")
    print(f"  {total_attachments} attachments extracted (PDFs, images, docs...)")
    print(f"  {len(sender_folders)} sender folders created")
    print(f"  Location: {account_dir}")
    print(f"  Last sync: {tracker.last_sync_date}")
    print(f"  Next run will fetch only emails after {tracker.last_sync_date}")
    print()
    print("  To read emails: double-click any .html file")
    print("  To open attachments: go into the 'attachments' subfolder")
    print()
    print("  If interrupted, just re-run - it will resume automatically!")
    print("=" * 60)

    # Post-sync automatic cleanup
    run_post_sync_cleanup(email_addr, total_saved)

    # Update local copy of user manual PDF (keeps it current after upgrades)
    update_local_manual()


def update_local_manual():
    """Regenerate and copy the user manual PDF to the mail data directory."""
    try:
        gen_script = os.path.join(os.path.dirname(__file__), "generate_manual_pdf.py")
        if os.path.exists(gen_script):
            result = subprocess.run(
                [sys.executable, gen_script],
                capture_output=True, text=True, encoding="utf-8", errors="replace",
            )
            if result.returncode == 0:
                print("  User manual PDF updated.")
            # Silent on failure — non-critical
    except Exception:
        pass


if __name__ == "__main__":
    main()
