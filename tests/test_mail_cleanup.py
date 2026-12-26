"""Regression tests for scripts/mail_cleanup.py. Synthetic mail in temporary folders only."""
import importlib.util
import io
import json
import os
import subprocess
import sys
from datetime import datetime, timedelta, timezone
from pathlib import Path

import pytest

SCRIPT = Path(__file__).parent.parent / "scripts" / "mail_cleanup.py"
ACCT = "test@example.com"


class Box:
    def __init__(self, root):
        self.root = root
        self.archive = root / "accounts" / ACCT / "Shop (news@shop.example)"
        self.cleanup = root / "_cleanup" / "accounts" / ACCT
        self.manifest = self.cleanup / "_manifest.jsonl"

    def mail(self, name, body="x", promo=True):
        self.archive.mkdir(parents=True, exist_ok=True)
        extra = "List-Unsubscribe: <u>\nList-ID: <l>\nPrecedence: bulk\n" if promo else ""
        p = self.archive / f"{name}.eml"
        p.write_text(f"From: n@shop.example\nSubject: hello\n{extra}\nunsubscribe {body}\n", "utf-8")
        return p

    def run(self, *args, ok=True):
        r = subprocess.run([sys.executable, str(SCRIPT), *args], capture_output=True, text=True, encoding="utf-8",
                           env={**os.environ, "MAIL_AGENT_BASE_DIR": str(self.root)})
        assert (r.returncode == 0) == ok, r.stdout + r.stderr
        return r.stdout

    def quarantined(self):
        return sorted(p.name for p in self.cleanup.rglob("*.eml"))

    def tree(self):
        return {str(p): p.read_bytes() for p in self.root.rglob("*") if p.is_file()}

    def age(self, days):
        old = (datetime.now(timezone.utc) - timedelta(days=days)).isoformat()
        lines = [json.loads(x) for x in self.manifest.read_text("utf-8").splitlines()]
        self.manifest.write_text("".join(json.dumps({**x, "timestamp_utc": old}) + "\n" for x in lines), "utf-8")


@pytest.fixture
def box(tmp_path):
    return Box(tmp_path)


def quarantine(box):
    box.run("scan", "--account", ACCT)
    box.run("quarantine", "--account", ACCT, "--execute")


def test_auto_cleanup_quarantines_but_deletes_nothing(box):
    box.mail("a"), box.mail("keep", promo=False)
    box.run("auto-cleanup", "--account", ACCT)
    assert box.quarantined() == ["a.eml"]
    assert (box.archive / "keep.eml").exists()


def test_delete_this_run_spares_earlier_quarantine(box):
    box.mail("earlier"), quarantine(box)
    box.mail("now")
    box.run("auto-cleanup", "--account", ACCT, "--delete-this-run")
    assert box.quarantined() == ["earlier.eml"]


def test_dry_run_changes_no_file(box):
    box.mail("earlier"), quarantine(box), box.age(90)
    box.mail("a")
    before = box.tree()
    out = box.run("auto-cleanup", "--account", ACCT, "--dry-run")
    assert "Quarantine candidates: 1" in out
    box.run("delete", "--account", ACCT, "--dry-run")
    box.run("restore", "--account", ACCT)
    box.run("quarantine", "--account", ACCT)
    assert box.tree() == before


def test_delete_respects_retention(box):
    box.mail("old"), quarantine(box), box.age(31)
    box.mail("recent"), quarantine(box)
    box.run("delete", "--account", ACCT, "--execute")
    assert box.quarantined() == ["recent.eml"]


def test_old_record_cannot_expire_a_new_file_at_the_same_path(box):
    box.mail("a"), quarantine(box), box.age(90)
    box.run("delete", "--account", ACCT, "--execute"), box.age(80)
    box.mail("a", "new message"), quarantine(box)
    box.run("delete", "--account", ACCT, "--execute")
    assert box.quarantined() == ["a.eml"]


def test_same_name_does_not_overwrite_in_quarantine_or_restore(box):
    for body in ("one", "two"):
        box.mail("a", body), quarantine(box)
    assert len(box.quarantined()) == 2
    box.mail("a", "three", promo=False)
    box.run("restore", "--account", ACCT, "--execute")
    texts = "".join(p.read_text("utf-8") for p in box.archive.glob("*.eml"))
    assert all(w in texts for w in ("one", "two", "three")) and box.quarantined() == []


def test_cleanup_leaves_restored_mail_alone(box):
    box.mail("a"), quarantine(box)
    assert "\n  Restored: 1\n  Hash mismatches (skipped): 0\n  Errors: 0\n" in box.run("restore", "--account", ACCT, "--execute")
    box.mail("b", "other")
    box.run("auto-cleanup", "--account", ACCT)
    assert (box.archive / "a.eml").exists() and box.quarantined() == ["b.eml"]


def test_restored_mail_does_not_use_up_the_limit(box):
    box.mail("a"), quarantine(box)
    box.run("restore", "--account", ACCT, "--execute")
    box.mail("b", "other"), box.run("scan", "--account", ACCT)
    assert "Quarantine candidates: 1\n" in box.run("quarantine", "--account", ACCT)
    box.run("quarantine", "--account", ACCT, "--limit", "1", "--execute")
    assert box.quarantined() == ["b.eml"]


def test_a_restored_message_that_was_locked_for_a_moment_stays(box, monkeypatch):
    box.mail("a"), quarantine(box)
    box.run("restore", "--account", ACCT, "--execute"), box.run("scan", "--account", ACCT)
    spec = importlib.util.spec_from_file_location("mail_cleanup", SCRIPT)
    mod = importlib.util.module_from_spec(spec)
    monkeypatch.setattr(sys, "stdout", io.TextIOWrapper(io.BytesIO()))
    monkeypatch.setattr(sys, "stderr", io.TextIOWrapper(io.BytesIO()))
    spec.loader.exec_module(mod)
    monkeypatch.setattr(mod, "CLEANUP_BASE", box.cleanup.parent)
    real, reads = mod.sha256_file, []

    def locked_once(path):
        reads.append(path)
        if len(reads) == 1:
            raise PermissionError(path)
        return real(path)

    monkeypatch.setattr(mod, "sha256_file", locked_once)
    mod.run_quarantine(box.root / "accounts" / ACCT, dry_run=False)
    assert len(reads) == 2 and (box.archive / "a.eml").exists() and box.quarantined() == []


def test_finds_mail_that_sync_saved_directly_under_the_base_folder(box):
    box.archive.mkdir(parents=True)  # left from an older setup, and empty
    box.archive = box.root / ACCT / "Shop (news@shop.example)"
    box.mail("a")
    box.run("auto-cleanup", "--account", ACCT)
    assert box.quarantined() == ["a.eml"]
    box.run("restore", "--account", ACCT, "--execute")
    assert (box.archive / "a.eml").exists()


def test_an_unreadable_message_does_not_stop_the_cleanup(box):
    box.mail("a"), quarantine(box)
    box.run("restore", "--account", ACCT, "--execute")
    bad = box.mail("b", "other")
    box.mail("c", "third"), box.run("scan", "--account", ACCT)
    bad.unlink(), bad.mkdir()  # exists, but reading it fails on every system
    box.run("quarantine", "--account", ACCT)
    assert "Errors: 1\n" in box.run("quarantine", "--account", ACCT, "--execute")
    assert box.quarantined() == ["c.eml"] and bad.exists()


def test_counts_the_app_reads(box):
    """src/api/quarantine.ts reads these lines."""
    box.mail("old"), quarantine(box), box.age(31)
    box.mail("new", "other"), quarantine(box)
    assert box.run("restore", "--account", ACCT, "--dry-run").startswith("Restore candidates: 2\n")
    assert box.run("delete", "--account", ACCT, "--dry-run").startswith(
        "Delete candidates (quarantined > 30 days ago): 1\n")
    assert "\n  Deleted: 1\n" in box.run("delete", "--account", ACCT, "--execute")


def test_restore_and_delete_accept_account_or_manifest(box):
    box.mail("a"), quarantine(box)
    box.run("restore", "--manifest", str(box.manifest), "--execute")
    assert (box.archive / "a.eml").exists()
    box.run("restore", ok=False)
    box.run("restore", "--account", "missing@example.com", "--execute", ok=False)
    box.run("scan", "--account", "../x@y", ok=False)
