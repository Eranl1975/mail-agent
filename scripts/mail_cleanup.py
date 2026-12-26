"""
Automated Email Cleanup Tool (Phase 1)
=======================================
Scores local .eml files using header signals + body patterns,
quarantines commercial/promotional emails, and supports safe
deletion after a retention window.

Pipeline:
  scan → report → quarantine → [wait] → delete
                      ↕
                   restore

Usage:
  python scripts/mail_cleanup.py scan         [--account EMAIL] [--limit N]
  python scripts/mail_cleanup.py report       [--account EMAIL]
  python scripts/mail_cleanup.py quarantine   [--account EMAIL] [--dry-run | --execute] [--limit N] [--include-review]
  python scripts/mail_cleanup.py restore      (--account EMAIL | --manifest PATH) [--dry-run | --execute]
  python scripts/mail_cleanup.py delete       (--account EMAIL | --manifest PATH) [--older-than-days N] [--dry-run | --execute]
  python scripts/mail_cleanup.py stats        [--account EMAIL]
  python scripts/mail_cleanup.py auto-cleanup [--account EMAIL] [--dry-run] [--delete-this-run]

restore, quarantine and delete default to --dry-run.
auto-cleanup scans and quarantines. It deletes nothing unless --delete-this-run is
given, and then only what that same run quarantined.
"""

import argparse
import csv
import hashlib
import json
import os
import re
import shutil
import sys
import tempfile
import time
import uuid
from datetime import datetime, timezone
from email.parser import BytesHeaderParser
from email.header import decode_header
from email.utils import parseaddr, parsedate_to_datetime
from pathlib import Path
from typing import Optional

# ── Windows UTF-8 fix ────────────────────────────────────────────────────────
sys.stdout.reconfigure(encoding="utf-8", errors="replace")
sys.stderr.reconfigure(encoding="utf-8", errors="replace")

# ── Configuration ─────────────────────────────────────────────────────────────


def _default_mail_root() -> Path:
    """Resolve platform-appropriate root for mail data."""
    if sys.platform == "win32":
        return Path(r"C:\MailAgentEmails")
    elif sys.platform == "darwin":
        return Path.home() / "Library" / "Application Support" / "MailAgent" / "emails"
    else:
        xdg = os.environ.get("XDG_DATA_HOME", str(Path.home() / ".local" / "share"))
        return Path(xdg) / "mailagent" / "emails"


_MAIL_ROOT = Path(os.environ.get("MAIL_AGENT_BASE_DIR", str(_default_mail_root())))
ARCHIVE_BASE = _MAIL_ROOT / "accounts"
CLEANUP_BASE = _MAIL_ROOT / "_cleanup" / "accounts"
DEFAULT_ACCOUNT = "eran1975@gmail.com"
QUARANTINE_RETENTION_DAYS = 30

# Hard-block senders (always keep)
ALLOWLIST_SENDERS = {
    "eran1975@gmail.com",
}

# Hard-block domains (always keep)
ALLOWLIST_DOMAINS = {
    "gov.il",
    "court.gov.il",
    "taxes.gov.il",
    "btl.gov.il",
    "health.gov.il",
    "justice.gov.il",
    "police.gov.il",
    "idf.il",
    "bankhapoalim.co.il",
    "leumi.co.il",
    "mizrahi-tefahot.co.il",
    "fibi.co.il",
    "discountbank.co.il",
    "bfrcard.co.il",
    "cal-online.co.il",
    "max.co.il",
    "isracard.co.il",
    "paypal.com",
}

# Force-delete domains — commercial stores & advertising.
# Emails from these domains ALWAYS classify as candidate_delete,
# overriding transactional hard blocks (order confirmations etc. are
# also deleted — user explicitly requested full cleanup).
FORCE_DELETE_DOMAINS = {
    # Marketplaces
    "ebay.com", "ebay.co.uk", "ebay.com.au", "ebay.de", "ebay.fr",
    "reply.ebay.com", "reply.ebay.co.uk", "reply2.ebay.co.uk",
    "noreply1.ebay.com",
    "aliexpress.com", "mail.aliexpress.com", "notice.aliexpress.com",
    "info.aliexpress.com",
    "alibaba.com", "email.alibaba.com", "service.alibaba.com",
    "member.alibaba.com",
    "amazon.com", "amazon.co.uk", "amazon.de",
    "wish.com",
    # Job sites
    "jobnet.co.il", "alljob.co.il", "jobmaster.co.il",
    "glassdoor.com", "sahbak.co.il",
    # Israeli stores & commercial
    "1plus1.co.il",
    "kspmail.co.il", "ksp.co.il",
    "ivory.co.il",
    "zapta.co.il",
    "ace.co.il",
    "dominos.co.il", "pizza.dominos.co.il",
    "pizzahut.co.il",
    "renuar.co.il", "marketing.renuar.co.il",
    "mybodysport.co.il",
    "4sport.co.il",
    "daka90.co.il",
    "vitamins-ninja.com",
    "greenbear.co.il",
    "buyme.co.il",
    "zipy.co.il",
    "nisha.co.il",
    "haturki.com",
    "ti-swim.co.il",
    "xbody.co.il",
    "lovely.co.il",
    "getit.co.il",
    "e-shops.co.il",
    "fashion-mortgage.com",
    # International stores & services
    "booking.com", "sg.booking.com",
    "getyourguide.com", "mkt.getyourguide.com",
    "bookdepository.com", "support.bookdepository.com",
    "iherb.com", "info.iherb.com",
    "wolt.com", "mail.wolt.com",
    # Newsletters & marketing platforms
    "sepscience.com",
    "sinemail.in",
    "mail2click.com",
    "return10.com", "return-email.com",
    "online4mail.com",
    "emailcampaign.co.il",
    "chtah.com", "seajin.chtah.com",
    "publicators.com",
    "printernet.co.il",
    "outbox.co.il",
    # Social / content
    "zorpia.com",
    "wordpress.com",
    "pinterest.com", "discover.pinterest.com",
    "wattpadmail.com",
    "fitonapp.com", "newsletters.fitonapp.com",
    # Telecom marketing
    "bezeq.co.il", "bezeqint.co.il",
    "orange.co.il",
    "partner.co.il", "partner.net.il",
    "cellcom.co.il",
    "yes.co.il", "newsletter.yes.co.il",
    # Israeli commercial misc
    "marathonisrael.co.il",
    "kapaim.co.il",
    "wr1993.co.il",
    "mymeser.com",
    # Travel
    "enews-airfrance.com",
    "arkia.co.il",
    # Fitness/health apps
    "underarmour.com", "mfp.underarmour.com",
    "garmin.com",
    # Misc
    "atzuma.co.il",
    "tostudy.co.il",
    "samsung-mail.com",
    "yad2.co.il",
    "hp8.us",
    "ran-rahav.co.il",
    "meda-conferences.co.il",
    "psagot.org",
    "oryarok.org.il",
    "parkssales.org.il",
    "leafly.com",
}

# ── Scoring Weights ───────────────────────────────────────────────────────────

W_LIST_UNSUBSCRIBE = 4.0
W_LIST_ID = 3.0
W_LIST_UNSUBSCRIBE_POST = 1.0
W_PRECEDENCE_BULK = 1.5
W_XSPAM_YES = 3.0
W_BODY_UNSUB_URL = 2.0
W_DKIM = 0.25
W_ARC_PASS = 0.25

W_FOLDER_GT100 = 3.0
W_FOLDER_50_100 = 2.0
W_FOLDER_20_50 = 1.0

THRESHOLD_DELETE = 8.0
THRESHOLD_REVIEW = 4.0
PASS2_THRESHOLD = 3.0  # minimum header score to trigger body scan

# ── Promo Patterns (English + Hebrew) ────────────────────────────────────────

PROMO_SUBJECT_PATTERNS = [
    # English
    (re.compile(r"(?i)\b(sale|clearance|% off|percent off|flash sale)\b"), 2.0),
    (re.compile(r"(?i)\b(offer|deal|discount|coupon|promo(?:tion)?|voucher)\b"), 2.0),
    (re.compile(r"(?i)\b(free shipping|buy one get one|bogo|limited.?time)\b"), 2.0),
    (re.compile(r"(?i)\b(newsletter|digest|weekly update|monthly update|roundup)\b"), 1.5),
    (re.compile(r"(?i)\b(unsubscribe|opt.?out|email preferences)\b"), 2.0),
    (re.compile(r"(?i)\b(act now|don.?t miss|hurry|last chance|ending soon)\b"), 1.5),
    (re.compile(r"(?i)\b(win|winner|congratulations|you.?ve been selected)\b"), 3.0),
    (re.compile(r"(?i)\b(earn (?:points|miles|rewards|cashback))\b"), 1.5),
    # Hebrew
    (re.compile(r"מבצע|סייל|הנחה|הנחות|אחוז הנחה"), 2.0),
    (re.compile(r"קופון|שובר|הטבה|הטבות"), 2.0),
    (re.compile(r"חינם|משלוח חינם|מתנה"), 2.0),
    (re.compile(r"ניוזלטר|עדכון שבועי|עדכון חודשי|סקירה"), 1.5),
    (re.compile(r"פרסומת|דיוור|שיווק|תוכן שיווקי"), 3.0),
    (re.compile(r"לחץ כאן|הירשם עכשיו|אל תפספס|הזדמנות אחרונה"), 1.5),
    (re.compile(r"זכית|מזל טוב|נבחרת"), 3.0),
]

PROMO_BODY_PATTERNS = [
    (re.compile(r"(?i)unsubscribe|opt.?out|email preferences|manage.?subscriptions"), 2.0),
    (re.compile(r"(?i)click here to unsubscribe"), 2.0),
    (re.compile(r"(?i)this (?:email|message) (?:was|is) sent (?:to|by)"), 1.0),
    (re.compile(r"(?i)you (?:are )?receiv(?:ing|ed) this (?:email|message) because"), 1.0),
    (re.compile(r"להסרה מרשימת התפוצה|הסרה מדיוור|לביטול הרשמה"), 2.0),
    (re.compile(r"הודעה זו נשלחה|קיבלת הודעה זו"), 1.0),
]

# Protection patterns — match in subject triggers hard block
KEEP_PROTECT_PATTERNS = [
    # English transactional
    re.compile(r"(?i)\b(invoice|receipt|order confirm|statement|billing)\b"),
    re.compile(r"(?i)\b(payment|refund|transaction|wire transfer)\b"),
    re.compile(r"(?i)\b(ticket|booking|reservation|itinerary|boarding)\b"),
    re.compile(r"(?i)\b(account.?(?:verif|alert|security|suspi)|password|2fa|two.?factor)\b"),
    re.compile(r"(?i)\b(tax|legal|contract|agreement|court|summons|notice)\b"),
    re.compile(r"(?i)\b(medical|lab.?result|prescription|appointment|doctor)\b"),
    re.compile(r"(?i)\b(insurance|claim|policy.?(?:number|renewal))\b"),
    re.compile(r"(?i)\b(shipping confirm|tracking|your (?:order|package))\b"),
    # Hebrew transactional
    re.compile(r"חשבונית|קבלה|הזמנה|אישור הזמנה|דף חשבון"),
    re.compile(r"תשלום|החזר|העברה בנקאית"),
    re.compile(r"כרטיס|הזמנת טיסה|הזמנת מלון|כרטיס עלייה"),
    re.compile(r"חשבון|סיסמה|אימות|אבטחה"),
    re.compile(r"מיסים|משפטי|חוזה|הסכם|בית משפט|הזמנה לדין"),
    re.compile(r"רפואי|תוצאות בדיקה|מרשם|תור|רופא"),
    re.compile(r"ביטוח|תביעה|פוליסה"),
    re.compile(r"משלוח|מעקב חבילה|ההזמנה שלך"),
]

# ── Helpers ───────────────────────────────────────────────────────────────────

_FOLDER_EMAIL_RE = re.compile(r"\(([^)]+@[^)]+)\)\s*$")
_HEADER_PARSER = BytesHeaderParser()


def extract_email_from_folder_name(folder_name: str) -> Optional[str]:
    m = _FOLDER_EMAIL_RE.search(folder_name)
    return m.group(1).lower().strip() if m else None


def decode_header_value(raw) -> str:
    if raw is None:
        return ""
    try:
        parts = decode_header(str(raw))
        decoded = []
        for data, charset in parts:
            if isinstance(data, bytes):
                decoded.append(data.decode(charset or "utf-8", errors="replace"))
            else:
                decoded.append(str(data))
        return " ".join(decoded)
    except Exception:
        return str(raw)


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(65536), b""):
            h.update(chunk)
    return h.hexdigest()


def account_archive(account: str) -> Path:
    """Folder of an account's mail.

    With MAIL_AGENT_BASE_DIR set, sync_gmail.py saves directly under it, without
    the 'accounts' level of the default location.
    """
    path = ARCHIVE_BASE / account
    direct = _MAIL_ROOT / account
    return direct if not path.exists() and direct.exists() else path


def hash_or_none(path: Path) -> Optional[str]:
    """None when the file is missing or cannot be read."""
    try:
        return sha256_file(path)
    except OSError:
        return None


def sender_domain(email_addr: str) -> str:
    parts = email_addr.rsplit("@", 1)
    return parts[1].lower() if len(parts) == 2 else ""


def is_allowlisted(email_addr: str) -> bool:
    if email_addr.lower() in ALLOWLIST_SENDERS:
        return True
    domain = sender_domain(email_addr)
    for d in ALLOWLIST_DOMAINS:
        if domain == d or domain.endswith("." + d):
            return True
    return False


def is_force_delete(email_addr: str) -> bool:
    """Returns True if email is from a force-delete commercial domain."""
    domain = sender_domain(email_addr)
    for d in FORCE_DELETE_DOMAINS:
        if domain == d or domain.endswith("." + d):
            return True
    return False


def parse_headers_only(path: Path):
    try:
        with open(path, "rb") as f:
            chunk = f.read(8192)
        return _HEADER_PARSER.parsebytes(chunk)
    except Exception:
        return None


def extract_body_text(path: Path, max_bytes: int = 4096) -> str:
    try:
        with open(path, "rb") as f:
            raw = f.read()
        import email as email_mod
        msg = email_mod.message_from_bytes(raw)
        for part in msg.walk():
            ct = part.get_content_type()
            if ct == "text/plain":
                payload = part.get_payload(decode=True)
                if payload:
                    charset = part.get_content_charset() or "utf-8"
                    return payload[:max_bytes].decode(charset, errors="replace")
            elif ct == "text/html":
                payload = part.get_payload(decode=True)
                if payload:
                    charset = part.get_content_charset() or "utf-8"
                    text = payload[:max_bytes].decode(charset, errors="replace")
                    text = re.sub(r"<[^>]+>", " ", text)
                    return text
    except Exception:
        pass
    return ""


# ── Scoring ───────────────────────────────────────────────────────────────────

class ScoringResult:
    __slots__ = ("score", "reasons", "hard_block", "classification",
                 "sender_email", "subject", "date_str")

    def __init__(self):
        self.score = 0.0
        self.reasons = []
        self.hard_block = False
        self.classification = "keep"
        self.sender_email = ""
        self.subject = ""
        self.date_str = ""


def score_email(eml_path: Path, folder_email_count: int,
                folder_email_addr: Optional[str]) -> ScoringResult:
    result = ScoringResult()

    # ── Force-delete check (overrides everything) ─────────────────────────
    if folder_email_addr and is_force_delete(folder_email_addr):
        result.sender_email = folder_email_addr
        result.score = 99.0
        result.reasons.append(f"force_delete_domain:{folder_email_addr}")
        result.classification = "candidate_delete"
        return result

    # Check folder-level allowlist first
    if folder_email_addr and is_allowlisted(folder_email_addr):
        result.hard_block = True
        result.reasons.append(f"allowlisted_folder:{folder_email_addr}")
        result.sender_email = folder_email_addr
        return result

    # ── Pass 1: Headers only ──────────────────────────────────────────────
    msg = parse_headers_only(eml_path)
    if msg is None:
        return result  # can't parse → keep

    # Extract sender
    _, addr = parseaddr(str(msg.get("From", "")))
    result.sender_email = addr.lower() if addr else (folder_email_addr or "")

    # Force-delete check on parsed sender (overrides allowlist & hard blocks)
    if result.sender_email and is_force_delete(result.sender_email):
        result.score = 99.0
        result.reasons.append(f"force_delete_domain:{result.sender_email}")
        result.classification = "candidate_delete"
        return result

    # Sender allowlist check
    if result.sender_email and is_allowlisted(result.sender_email):
        result.hard_block = True
        result.reasons.append(f"allowlisted_sender:{result.sender_email}")
        return result

    # Subject
    result.subject = decode_header_value(msg.get("Subject", ""))
    result.date_str = str(msg.get("Date", ""))

    # Protection patterns in subject → hard block
    for pat in KEEP_PROTECT_PATTERNS:
        if pat.search(result.subject):
            result.hard_block = True
            result.reasons.append(f"protected_subject:{pat.pattern[:40]}")
            return result

    # Header signals
    if msg.get("List-Unsubscribe"):
        result.score += W_LIST_UNSUBSCRIBE
        result.reasons.append("List-Unsubscribe")

    if msg.get("List-ID") or msg.get("List-Id"):
        result.score += W_LIST_ID
        result.reasons.append("List-ID")

    if msg.get("List-Unsubscribe-Post"):
        result.score += W_LIST_UNSUBSCRIBE_POST
        result.reasons.append("List-Unsubscribe-Post")

    precedence = str(msg.get("Precedence", "")).lower()
    if precedence in ("bulk", "list", "junk"):
        result.score += W_PRECEDENCE_BULK
        result.reasons.append(f"Precedence:{precedence}")

    xspam = str(msg.get("X-Spam-Status", "")).lower()
    if xspam.startswith("yes"):
        result.score += W_XSPAM_YES
        result.reasons.append("X-Spam-Status:Yes")

    if msg.get("DKIM-Signature"):
        result.score += W_DKIM
        result.reasons.append("DKIM")

    arc = str(msg.get("ARC-Authentication-Results", "")).lower()
    if "pass" in arc:
        result.score += W_ARC_PASS
        result.reasons.append("ARC-pass")

    # Folder volume signal
    if folder_email_count > 100:
        result.score += W_FOLDER_GT100
        result.reasons.append(f"folder_count={folder_email_count}")
    elif folder_email_count > 50:
        result.score += W_FOLDER_50_100
        result.reasons.append(f"folder_count={folder_email_count}")
    elif folder_email_count > 20:
        result.score += W_FOLDER_20_50
        result.reasons.append(f"folder_count={folder_email_count}")

    # Subject promo patterns
    for pat, weight in PROMO_SUBJECT_PATTERNS:
        if pat.search(result.subject):
            result.score += weight
            result.reasons.append(f"subject_promo:{pat.pattern[:30]}")
            break  # only count strongest subject match

    # ── Pass 2: Body scan (only if header score warrants it) ──────────────
    if result.score >= PASS2_THRESHOLD:
        body_text = extract_body_text(eml_path)
        if body_text:
            # Unsubscribe URL in body
            if re.search(r"(?i)unsubscri|להסרה מרשימת|לביטול הרשמה", body_text):
                result.score += W_BODY_UNSUB_URL
                result.reasons.append("body_unsubscribe")

            # Body promo patterns
            for pat, weight in PROMO_BODY_PATTERNS:
                if pat.search(body_text):
                    result.score += weight
                    result.reasons.append(f"body_promo:{pat.pattern[:30]}")
                    break  # only count strongest body match

    # ── Classify ──────────────────────────────────────────────────────────
    if result.hard_block:
        result.classification = "keep"
    elif result.score >= THRESHOLD_DELETE:
        result.classification = "candidate_delete"
    elif result.score >= THRESHOLD_REVIEW:
        result.classification = "review"
    else:
        result.classification = "keep"

    return result


# ── Archive Walker ────────────────────────────────────────────────────────────

def iter_sender_folders(account_dir: Path):
    """Yields (folder_path, email_addr, eml_count) for each sender folder."""
    for folder in sorted(account_dir.iterdir()):
        if not folder.is_dir():
            continue
        if folder.name.startswith("_"):
            continue
        email_addr = extract_email_from_folder_name(folder.name)
        eml_files = list(folder.glob("*.eml"))
        yield folder, email_addr, len(eml_files)


def iter_eml_files(folder_path: Path):
    """Yields Path objects for each .eml file in the folder."""
    return sorted(folder_path.glob("*.eml"))


# ── Scan Command ──────────────────────────────────────────────────────────────

def run_scan(account_dir: Path, limit: Optional[int] = None,
             results_path: Optional[Path] = None):
    results_path = results_path or CLEANUP_BASE / account_dir.name / "_scan_results.jsonl"
    results_path.parent.mkdir(parents=True, exist_ok=True)

    # Load already-scanned files for resume
    scanned = set()
    if results_path.exists():
        with open(results_path, "r", encoding="utf-8") as f:
            for line in f:
                try:
                    rec = json.loads(line)
                    scanned.add(rec.get("eml_path", ""))
                except json.JSONDecodeError:
                    continue
        print(f"Resuming: {len(scanned)} files already scanned")

    # Count total
    total_emls = 0
    folders_info = []
    for folder, email_addr, eml_count in iter_sender_folders(account_dir):
        folders_info.append((folder, email_addr, eml_count))
        total_emls += eml_count

    print(f"Archive: {len(folders_info)} sender folders, {total_emls} .eml files")

    if limit:
        print(f"Limit: processing up to {limit} files")

    processed = 0
    candidates = 0
    reviews = 0
    skipped = 0
    start_time = time.time()

    with open(results_path, "a", encoding="utf-8") as out:
        for folder, email_addr, eml_count in folders_info:
            for eml_path in iter_eml_files(folder):
                eml_str = str(eml_path)
                if eml_str in scanned:
                    skipped += 1
                    continue

                if limit and processed >= limit:
                    break

                result = score_email(eml_path, eml_count, email_addr)

                record = {
                    "eml_path": eml_str,
                    "sender_folder": folder.name,
                    "sender_email": result.sender_email,
                    "subject": result.subject[:200],
                    "date": result.date_str[:30],
                    "score": round(result.score, 2),
                    "hard_block": result.hard_block,
                    "classification": result.classification,
                    "reasons": result.reasons,
                    "folder_email_count": eml_count,
                }
                out.write(json.dumps(record, ensure_ascii=False) + "\n")

                processed += 1
                if result.classification == "candidate_delete":
                    candidates += 1
                elif result.classification == "review":
                    reviews += 1

                if processed % 100 == 0:
                    elapsed = time.time() - start_time
                    rate = processed / elapsed if elapsed > 0 else 0
                    print(
                        f"\r  [{processed}/{total_emls - skipped}] "
                        f"{rate:.0f} emails/sec | "
                        f"candidates={candidates} review={reviews}",
                        end="", flush=True,
                    )

            if limit and processed >= limit:
                break

    elapsed = time.time() - start_time
    print(f"\n\nScan complete in {elapsed:.1f}s")
    print(f"  Processed: {processed}")
    print(f"  Skipped (already scanned): {skipped}")
    print(f"  candidate_delete: {candidates}")
    print(f"  review: {reviews}")
    print(f"  keep: {processed - candidates - reviews}")
    print(f"  Results: {results_path}")


# ── Report Command ────────────────────────────────────────────────────────────

def run_report(account_dir: Path):
    cleanup_dir = CLEANUP_BASE / account_dir.name
    results_path = cleanup_dir / "_scan_results.jsonl"
    report_path = cleanup_dir / "_cleanup_report.csv"

    if not results_path.exists():
        print(f"No scan results found. Run 'scan' first.\n  Expected: {results_path}")
        return

    records = []
    with open(results_path, "r", encoding="utf-8") as f:
        for line in f:
            try:
                records.append(json.loads(line))
            except json.JSONDecodeError:
                continue

    # Sort by score descending
    records.sort(key=lambda r: r.get("score", 0), reverse=True)

    with open(report_path, "w", encoding="utf-8-sig", newline="") as f:
        writer = csv.writer(f)
        writer.writerow([
            "classification", "score", "sender_email", "subject",
            "date", "reasons", "folder_email_count", "sender_folder", "eml_path"
        ])
        for r in records:
            writer.writerow([
                r.get("classification", ""),
                r.get("score", 0),
                r.get("sender_email", ""),
                r.get("subject", "")[:100],
                r.get("date", ""),
                "; ".join(r.get("reasons", [])),
                r.get("folder_email_count", 0),
                r.get("sender_folder", ""),
                r.get("eml_path", ""),
            ])

    # Summary
    by_class = {}
    for r in records:
        c = r.get("classification", "keep")
        by_class[c] = by_class.get(c, 0) + 1

    print(f"Report written: {report_path}")
    print(f"  Total: {len(records)}")
    for cls, count in sorted(by_class.items()):
        print(f"  {cls}: {count}")

    # Top 20 candidate_delete senders
    sender_scores = {}
    for r in records:
        if r.get("classification") == "candidate_delete":
            se = r.get("sender_email", "unknown")
            sender_scores[se] = sender_scores.get(se, 0) + 1

    if sender_scores:
        print("\nTop 20 candidate_delete senders:")
        for se, count in sorted(sender_scores.items(), key=lambda x: -x[1])[:20]:
            print(f"  {count:5d}  {se}")


# ── Quarantine Command ────────────────────────────────────────────────────────

def free_path(path: Path) -> Path:
    """path itself if unused, otherwise the first free 'name_N.ext'.

    The paired .html must be free as well, because it follows the .eml name.
    """
    candidate, n = path, 0
    while candidate.exists() or candidate.with_suffix(".html").exists():
        n += 1
        candidate = path.with_name(f"{path.stem}_{n}{path.suffix}")
    return candidate


def active_quarantine(manifest_path: Path) -> list:
    """Replay the manifest and return the records of files that are in quarantine now.

    A path can be used again after a restore or a delete. Only its latest record
    counts, so an old record can never expire a newer file.
    """
    active = {}
    with open(manifest_path, "r", encoding="utf-8") as f:
        for line in f:
            try:
                rec = json.loads(line)
            except json.JSONDecodeError:
                continue
            event = rec.get("event")
            if event == "quarantine" and rec.get("dst_eml"):
                active.pop(rec["dst_eml"], None)
                active[rec["dst_eml"]] = rec
            elif event == "restore":
                active.pop(rec.get("restored_from"), None)
            elif event == "delete":
                active.pop(rec.get("deleted_path"), None)
    return list(active.values())


def restored_hashes(manifest_path: Path) -> set:
    """Hashes of the messages the user restored. Cleanup must not take them again."""
    hashes = set()
    if manifest_path.exists():
        with open(manifest_path, "r", encoding="utf-8") as f:
            for line in f:
                try:
                    rec = json.loads(line)
                except json.JSONDecodeError:
                    continue
                if rec.get("event") == "restore" and rec.get("sha256_eml"):
                    hashes.add(rec["sha256_eml"])
    return hashes


def run_quarantine(account_dir: Path, dry_run: bool = True,
                   limit: Optional[int] = None, include_review: bool = False,
                   results_path: Optional[Path] = None) -> Optional[str]:
    """Returns the run_id of a live run, or None if nothing could be moved."""
    cleanup_dir = CLEANUP_BASE / account_dir.name
    results_path = results_path or cleanup_dir / "_scan_results.jsonl"
    manifest_path = cleanup_dir / "_manifest.jsonl"
    quarantine_dir = cleanup_dir / "quarantine"

    if not results_path.exists():
        print(f"No scan results found. Run 'scan' first.\n  Expected: {results_path}")
        return

    target_classes = {"candidate_delete"}
    if include_review:
        target_classes.add("review")
        print("Including 'review' emails in quarantine targets.")

    # Load scan results, filter to target classifications
    candidates = []
    with open(results_path, "r", encoding="utf-8") as f:
        for line in f:
            try:
                rec = json.loads(line)
                if rec.get("classification") in target_classes:
                    candidates.append(rec)
            except json.JSONDecodeError:
                continue

    # Sort by score descending (highest first)
    candidates.sort(key=lambda r: r.get("score", 0), reverse=True)

    # Before the limit and the preview, so both describe what a live run would move
    restored = restored_hashes(manifest_path)
    if restored:
        found = len(candidates)
        candidates = [r for r in candidates if hash_or_none(Path(r["eml_path"])) not in restored]
        print(f"Kept (restored by the user): {found - len(candidates)}")

    if limit:
        candidates = candidates[:limit]

    print(f"Quarantine candidates: {len(candidates)}")

    if dry_run:
        print("[DRY RUN] No files will be moved.")
        for i, rec in enumerate(candidates[:50]):
            print(f"  {i+1}. score={rec['score']} sender={rec.get('sender_email','')} "
                  f"subj={rec.get('subject','')[:60]}")
        if len(candidates) > 50:
            print(f"  ... and {len(candidates) - 50} more")
        return

    # Live quarantine
    run_id = f"{datetime.now(timezone.utc):%Y%m%dT%H%M%SZ}-{uuid.uuid4().hex[:8]}"
    moved = 0
    errors = 0

    manifest_f = open(manifest_path, "a", encoding="utf-8")

    try:
        for rec in candidates:
            src_eml = Path(rec["eml_path"])

            # Compute hash before moving
            eml_hash = hash_or_none(src_eml)
            if eml_hash is None:
                print(f"  WARN: cannot read {src_eml.name}, left in place")
                errors += 1
                continue
            if eml_hash in restored:  # could not be read when the candidates were filtered
                continue

            sender_folder = rec.get("sender_folder", "unknown")
            dst_dir = quarantine_dir / sender_folder
            dst_dir.mkdir(parents=True, exist_ok=True)
            dst_eml = free_path(dst_dir / src_eml.name)

            # Move .eml
            shutil.move(str(src_eml), str(dst_eml))

            # Move paired .html if exists
            src_html = src_eml.with_suffix(".html")
            dst_html = dst_eml.with_suffix(".html") if src_html.exists() else None
            if src_html.exists():
                shutil.move(str(src_html), str(dst_html))

            # Write manifest record
            manifest_rec = {
                "event": "quarantine",
                "timestamp_utc": datetime.now(timezone.utc).isoformat(),
                "run_id": run_id,
                "src_eml": str(src_eml),
                "dst_eml": str(dst_eml),
                "src_html": str(src_html) if dst_html else None,
                "dst_html": str(dst_html) if dst_html else None,
                "sha256_eml": eml_hash,
                "score": rec.get("score", 0),
                "reasons": rec.get("reasons", []),
                "classification": rec.get("classification", ""),
                "sender_email": rec.get("sender_email", ""),
                "sender_folder": sender_folder,
            }
            manifest_f.write(json.dumps(manifest_rec, ensure_ascii=False) + "\n")
            manifest_f.flush()

            moved += 1
            if moved % 100 == 0:
                print(f"\r  Moved {moved}/{len(candidates)}...", end="", flush=True)

    finally:
        manifest_f.close()

    # Clean up empty source folders
    cleaned = 0
    for rec in candidates:
        src_folder = Path(rec["eml_path"]).parent
        if src_folder.exists() and not any(src_folder.iterdir()):
            try:
                src_folder.rmdir()
                cleaned += 1
            except OSError:
                pass

    print(f"\n\nQuarantine complete:")
    print(f"  Moved: {moved}")
    print(f"  Errors: {errors}")
    print(f"  Empty folders removed: {cleaned}")
    print(f"  Manifest: {manifest_path}")
    print(f"  Quarantine dir: {quarantine_dir}")
    return run_id


# ── Restore Command ──────────────────────────────────────────────────────────

def run_restore(manifest_path: Path, dry_run: bool = True):
    if not manifest_path.exists():
        print(f"Manifest not found: {manifest_path}", file=sys.stderr)
        sys.exit(1)

    # Restore in reverse order
    records = active_quarantine(manifest_path)[::-1]
    print(f"Restore candidates: {len(records)}")

    if dry_run:
        print("[DRY RUN] No files will be moved.")
        for i, rec in enumerate(records[:20]):
            print(f"  {i+1}. {rec['dst_eml']} -> {rec['src_eml']}")
        if len(records) > 20:
            print(f"  ... and {len(records) - 20} more")
        return

    restored = 0
    hash_mismatches = 0
    errors = 0

    for rec in records:
        dst_eml = Path(rec["dst_eml"])  # current location (quarantine)
        src_eml = Path(rec["src_eml"])  # original location

        if not dst_eml.exists():
            errors += 1
            continue

        # Verify hash
        current_hash = sha256_file(dst_eml)
        if current_hash != rec.get("sha256_eml", ""):
            print(f"  WARN: hash mismatch: {dst_eml.name}, skipping")
            hash_mismatches += 1
            continue

        # Restore .eml, without replacing a message that took its place meanwhile
        src_eml.parent.mkdir(parents=True, exist_ok=True)
        src_eml = free_path(src_eml)
        shutil.move(str(dst_eml), str(src_eml))

        # Restore .html
        if rec.get("dst_html") and rec.get("src_html"):
            dst_html = Path(rec["dst_html"])
            src_html = src_eml.with_suffix(".html")
            if dst_html.exists():
                shutil.move(str(dst_html), str(src_html))

        # Append restore event
        with open(manifest_path, "a", encoding="utf-8") as mf:
            restore_rec = {
                "event": "restore",
                "timestamp_utc": datetime.now(timezone.utc).isoformat(),
                "restored_from": str(dst_eml),
                "restored_to": str(src_eml),
                "sha256_eml": rec.get("sha256_eml", ""),
            }
            mf.write(json.dumps(restore_rec, ensure_ascii=False) + "\n")

        restored += 1
        if restored % 100 == 0:
            print(f"\r  Restored {restored}/{len(records)}...", end="", flush=True)

    print(f"\n\nRestore complete:")
    print(f"  Restored: {restored}")
    print(f"  Hash mismatches (skipped): {hash_mismatches}")
    print(f"  Errors: {errors}")


# ── Delete Command ────────────────────────────────────────────────────────────

def run_delete(manifest_path: Path, older_than_days: int = 30,
               dry_run: bool = True, only_run_id: Optional[str] = None):
    """Permanently delete quarantined files older than the retention period.

    only_run_id limits the deletion to one quarantine run, and then its age is
    not checked. Files of other runs are never touched in that case.
    """
    if older_than_days < 0:
        print("--older-than-days cannot be negative", file=sys.stderr)
        sys.exit(2)
    if not manifest_path.exists():
        print(f"Manifest not found: {manifest_path}", file=sys.stderr)
        sys.exit(1)

    cutoff = datetime.now(timezone.utc).timestamp() - (older_than_days * 86400)
    eligible = []
    for rec in active_quarantine(manifest_path):
        if only_run_id is not None:
            if rec.get("run_id") == only_run_id:
                eligible.append(rec)
            continue
        try:
            rec_time = datetime.fromisoformat(rec.get("timestamp_utc", "")).timestamp()
        except (ValueError, TypeError):
            continue
        if rec_time < cutoff:
            eligible.append(rec)

    if only_run_id is not None:
        print(f"Delete candidates (run {only_run_id}): {len(eligible)}")
    else:
        print(f"Delete candidates (quarantined > {older_than_days} days ago): {len(eligible)}")

    if dry_run:
        print("[DRY RUN] No files will be deleted.")
        total_size = 0
        for rec in eligible:
            p = Path(rec["dst_eml"])
            if p.exists():
                total_size += p.stat().st_size
        print(f"  Would free: {total_size / (1024*1024):.1f} MB")
        return

    deleted = 0
    freed_bytes = 0

    for rec in eligible:
        dst_eml = Path(rec["dst_eml"])
        if dst_eml.exists():
            if sha256_file(dst_eml) != rec.get("sha256_eml", ""):
                print(f"  WARN: hash mismatch: {dst_eml.name}, not deleted")
                continue
            freed_bytes += dst_eml.stat().st_size
            dst_eml.unlink()
            deleted += 1

        # Delete paired .html
        if rec.get("dst_html"):
            dst_html = Path(rec["dst_html"])
            if dst_html.exists():
                freed_bytes += dst_html.stat().st_size
                dst_html.unlink()

        # Append delete event
        with open(manifest_path, "a", encoding="utf-8") as mf:
            del_rec = {
                "event": "delete",
                "timestamp_utc": datetime.now(timezone.utc).isoformat(),
                "deleted_path": str(dst_eml),
                "sha256_eml": rec.get("sha256_eml", ""),
            }
            mf.write(json.dumps(del_rec, ensure_ascii=False) + "\n")

    # Clean up empty quarantine folders
    quarantine_dir = manifest_path.parent / "quarantine"
    if quarantine_dir.exists():
        for folder in quarantine_dir.iterdir():
            if folder.is_dir() and not any(folder.iterdir()):
                try:
                    folder.rmdir()
                except OSError:
                    pass

    print(f"\nDelete complete:")
    print(f"  Deleted: {deleted}")
    print(f"  Freed: {freed_bytes / (1024*1024):.1f} MB")


# ── Auto-Cleanup Command ─────────────────────────────────────────────────────

def run_auto_cleanup(account_dir: Path, include_review: bool = True,
                     dry_run: bool = False, delete_this_run: bool = False):
    """Re-scan and quarantine. Permanent deletion needs explicit approval:
    either a separate 'delete' command, or delete_this_run for this run only."""
    if dry_run:
        print("=== AUTO-CLEANUP [DRY RUN]: nothing will be moved or deleted ===\n")
        with tempfile.TemporaryDirectory() as tmp:
            results = Path(tmp) / "scan.jsonl"
            run_scan(account_dir, results_path=results)
            run_quarantine(account_dir, dry_run=True, include_review=include_review,
                           results_path=results)
        return

    print("=== AUTO-CLEANUP: scan → quarantine ===\n")

    # Step 1: Re-scan (clears old results first)
    cleanup_dir = CLEANUP_BASE / account_dir.name
    results_path = cleanup_dir / "_scan_results.jsonl"
    if results_path.exists():
        results_path.unlink()
        print("Cleared old scan results for fresh re-scan.\n")

    print("── Scanning ──")
    run_scan(account_dir)

    # Step 2: Quarantine (execute, not dry-run)
    print("\n── Quarantining ──")
    run_id = run_quarantine(account_dir, dry_run=False, include_review=include_review)

    manifest_path = cleanup_dir / "_manifest.jsonl"
    if delete_this_run and run_id and manifest_path.exists():
        print("\n── Deleting what this run quarantined ──")
        run_delete(manifest_path, dry_run=False, only_run_id=run_id)
    else:
        print(f"\nNothing was deleted. Quarantined mail is kept for {QUARANTINE_RETENTION_DAYS} "
              "days and is deleted only by the 'delete' command.")

    print("\n=== AUTO-CLEANUP COMPLETE ===")


# ── Stats Command ─────────────────────────────────────────────────────────────

def run_stats(account_dir: Path):
    cleanup_dir = CLEANUP_BASE / account_dir.name
    results_path = cleanup_dir / "_scan_results.jsonl"

    if not results_path.exists():
        print(f"No scan results found. Run 'scan' first.")
        return

    by_class = {}
    by_sender = {}
    total = 0
    score_sum = 0.0

    with open(results_path, "r", encoding="utf-8") as f:
        for line in f:
            try:
                rec = json.loads(line)
            except json.JSONDecodeError:
                continue
            total += 1
            cls = rec.get("classification", "keep")
            by_class[cls] = by_class.get(cls, 0) + 1
            score_sum += rec.get("score", 0)

            if cls == "candidate_delete":
                se = rec.get("sender_email", "unknown")
                by_sender[se] = by_sender.get(se, 0) + 1

    print(f"=== Cleanup Stats for {account_dir.name} ===")
    print(f"  Total scanned: {total}")
    print(f"  Average score: {score_sum / total:.2f}" if total else "")
    print()
    for cls in ["candidate_delete", "review", "keep"]:
        count = by_class.get(cls, 0)
        pct = (count / total * 100) if total else 0
        print(f"  {cls:20s}: {count:6d}  ({pct:.1f}%)")

    # Quarantine status
    quarantine_dir = cleanup_dir / "quarantine"
    if quarantine_dir.exists():
        q_count = sum(1 for _ in quarantine_dir.rglob("*.eml"))
        q_size = sum(f.stat().st_size for f in quarantine_dir.rglob("*") if f.is_file())
        print(f"\n  Quarantined files: {q_count}")
        print(f"  Quarantine size: {q_size / (1024*1024):.1f} MB")

    if by_sender:
        print(f"\n  Top 30 candidate_delete senders:")
        for se, count in sorted(by_sender.items(), key=lambda x: -x[1])[:30]:
            print(f"    {count:5d}  {se}")


# ── Main ──────────────────────────────────────────────────────────────────────

def main():
    parser = argparse.ArgumentParser(
        description="Automated Email Cleanup Tool (Phase 1)",
        formatter_class=argparse.RawDescriptionHelpFormatter,
    )
    sub = parser.add_subparsers(dest="command", required=True)

    # scan
    p_scan = sub.add_parser("scan", help="Score .eml files → _scan_results.jsonl")
    p_scan.add_argument("--account", default=DEFAULT_ACCOUNT)
    p_scan.add_argument("--limit", type=int, default=None,
                        help="Max emails to scan")

    # report
    p_report = sub.add_parser("report", help="Generate CSV from scan results")
    p_report.add_argument("--account", default=DEFAULT_ACCOUNT)

    # quarantine
    p_quar = sub.add_parser("quarantine",
                            help="Move candidate_delete emails to quarantine")
    p_quar.add_argument("--account", default=DEFAULT_ACCOUNT)
    p_quar.add_argument("--limit", type=int, default=None)
    p_quar.add_argument("--include-review", action="store_true", default=False,
                        help="Also quarantine 'review' emails (score 4-8)")
    group_q = p_quar.add_mutually_exclusive_group()
    group_q.add_argument("--dry-run", dest="dry_run", action="store_true",
                         default=True)
    group_q.add_argument("--execute", dest="dry_run", action="store_false")

    # restore
    p_rest = sub.add_parser("restore", help="Reverse quarantine from manifest")
    which = p_rest.add_mutually_exclusive_group(required=True)
    which.add_argument("--manifest", type=Path)
    which.add_argument("--account", help="use the manifest of this account")
    group_r = p_rest.add_mutually_exclusive_group()
    group_r.add_argument("--dry-run", dest="dry_run", action="store_true",
                         default=True)
    group_r.add_argument("--execute", dest="dry_run", action="store_false")

    # delete
    p_del = sub.add_parser("delete",
                           help="Permanently delete quarantined files")
    which = p_del.add_mutually_exclusive_group(required=True)
    which.add_argument("--manifest", type=Path)
    which.add_argument("--account", help="use the manifest of this account")
    p_del.add_argument("--older-than-days", type=int, default=30)
    group_d = p_del.add_mutually_exclusive_group()
    group_d.add_argument("--dry-run", dest="dry_run", action="store_true",
                         default=True)
    group_d.add_argument("--execute", dest="dry_run", action="store_false")

    # stats
    p_stats = sub.add_parser("stats", help="Show cleanup statistics")
    p_stats.add_argument("--account", default=DEFAULT_ACCOUNT)

    # auto-cleanup
    p_auto = sub.add_parser("auto-cleanup",
                            help="Re-scan and quarantine (no confirmation)")
    p_auto.add_argument("--account", default=DEFAULT_ACCOUNT)
    p_auto.add_argument("--skip-review", action="store_true", default=False,
                        help="Only quarantine candidate_delete (skip review)")
    group_a = p_auto.add_mutually_exclusive_group()
    group_a.add_argument("--dry-run", action="store_true", default=False,
                         help="Show what would be quarantined; change nothing")
    group_a.add_argument("--delete-this-run", action="store_true", default=False,
                         help="Permanently delete what this run quarantines")

    args = parser.parse_args()
    account = getattr(args, "account", None)
    if account is not None and (Path(account).name != account or account in ("", ".", "..")):
        parser.error("--account must be a plain folder name")
    account_dir = account_archive(account) if account else None
    if args.command in ("restore", "delete") and not args.manifest:
        args.manifest = CLEANUP_BASE / account / "_manifest.jsonl"

    if args.command == "scan":
        if not account_dir.exists():
            print(f"Account directory not found: {account_dir}")
            sys.exit(1)
        run_scan(account_dir, limit=args.limit)

    elif args.command == "report":
        run_report(account_dir)

    elif args.command == "quarantine":
        if not account_dir.exists():
            print(f"Account directory not found: {account_dir}")
            sys.exit(1)
        run_quarantine(account_dir, dry_run=args.dry_run, limit=args.limit,
                       include_review=args.include_review)

    elif args.command == "restore":
        run_restore(args.manifest, dry_run=args.dry_run)

    elif args.command == "delete":
        run_delete(args.manifest, older_than_days=args.older_than_days,
                   dry_run=args.dry_run)

    elif args.command == "stats":
        run_stats(account_dir)

    elif args.command == "auto-cleanup":
        if not account_dir.exists():
            print(f"Account directory not found: {account_dir}")
            sys.exit(1)
        run_auto_cleanup(account_dir, include_review=not args.skip_review,
                         dry_run=args.dry_run, delete_this_run=args.delete_this_run)


if __name__ == "__main__":
    main()
