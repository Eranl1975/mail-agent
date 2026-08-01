"""
Generate PDF from the user manual (docs/user-manual.md).

Usage:
  python scripts/generate_manual_pdf.py

Requires:
  pip install fpdf2 markdown

Output:
  docs/Mail_Agent_User_Manual.pdf
"""

import json
import re
import subprocess
import sys
from html.parser import HTMLParser
from pathlib import Path

# ── Paths ────────────────────────────────────────────────────────────────────
PROJECT_ROOT = Path(__file__).resolve().parent.parent
MANUAL_MD = PROJECT_ROOT / "docs" / "user-manual.md"
OUTPUT_PDF = PROJECT_ROOT / "docs" / "Mail_Agent_User_Manual.pdf"


def ensure_dependencies():
    """Install fpdf2 and markdown if missing."""
    for pkg in ("fpdf", "markdown"):
        try:
            __import__(pkg)
        except ImportError:
            pip_name = "fpdf2" if pkg == "fpdf" else pkg
            print(f"Installing {pip_name}...")
            subprocess.check_call(
                [sys.executable, "-m", "pip", "install", pip_name]
            )


def read_version() -> str:
    """Read current version from package.json."""
    pkg = PROJECT_ROOT / "package.json"
    if pkg.exists():
        with open(pkg, encoding="utf-8") as f:
            return json.load(f).get("version", "unknown")
    return "unknown"


def md_to_html(md_text: str) -> str:
    """Convert markdown to HTML."""
    import markdown
    return markdown.markdown(
        md_text,
        extensions=["tables", "fenced_code", "toc"],
    )


# ── HTML-to-FPDF renderer ───────────────────────────────────────────────────

class ManualPDFRenderer(HTMLParser):
    """Parse HTML from markdown and render it into an FPDF document."""

    # Colors
    BLUE = (26, 82, 118)
    DARK = (34, 34, 34)
    GRAY = (136, 136, 136)
    CODE_BG = (244, 244, 244)
    TH_BG = (26, 82, 118)
    TH_FG = (255, 255, 255)
    QUOTE_BG = (254, 249, 231)
    QUOTE_BORDER = (230, 126, 34)

    def __init__(self, pdf):
        super().__init__()
        self.pdf = pdf
        self.tag_stack = []
        self.text_buf = ""
        self.in_code = False
        self.in_pre = False
        self.pre_buf = ""
        self.in_table = False
        self.in_th = False
        self.in_td = False
        self.table_rows = []
        self.current_row = []
        self.cell_buf = ""
        self.in_blockquote = False
        self.bq_buf = ""
        self.in_li = False
        self.li_buf = ""
        self.in_bold = False
        self.in_a = False
        self.skip_toc = False

    def handle_starttag(self, tag, attrs):
        self.tag_stack.append(tag)

        if tag == "div":
            attr_dict = dict(attrs)
            if "toc" in attr_dict.get("class", ""):
                self.skip_toc = True

        if self.skip_toc:
            return

        if tag == "h1":
            self._flush_text()
        elif tag == "h2":
            self._flush_text()
        elif tag == "h3":
            self._flush_text()
        elif tag == "h4":
            self._flush_text()
        elif tag == "pre":
            self._flush_text()
            self.in_pre = True
            self.pre_buf = ""
        elif tag == "code":
            if self.in_pre:
                pass  # code inside pre
            else:
                self._flush_text()
                self.in_code = True
        elif tag == "table":
            self._flush_text()
            self.in_table = True
            self.table_rows = []
        elif tag == "th":
            self.in_th = True
            self.cell_buf = ""
        elif tag == "td":
            self.in_td = True
            self.cell_buf = ""
        elif tag == "tr":
            self.current_row = []
        elif tag == "blockquote":
            self._flush_text()
            self.in_blockquote = True
            self.bq_buf = ""
        elif tag == "li":
            self._flush_text()
            self.in_li = True
            self.li_buf = ""
        elif tag in ("strong", "b"):
            self._flush_text()
            self.in_bold = True
        elif tag == "a":
            self._flush_text()
            self.in_a = True
        elif tag == "hr":
            self._flush_text()
            self.pdf.ln(4)
            x = self.pdf.get_x()
            y = self.pdf.get_y()
            self.pdf.set_draw_color(200, 200, 200)
            self.pdf.line(x, y, x + self.pdf.epw, y)
            self.pdf.ln(4)
        elif tag == "br":
            if self.in_pre:
                self.pre_buf += "\n"
            elif self.in_blockquote:
                self.bq_buf += "\n"
            else:
                self._flush_text()
                self.pdf.ln(4)

    def handle_endtag(self, tag):
        if self.tag_stack and self.tag_stack[-1] == tag:
            self.tag_stack.pop()

        if tag == "div" and self.skip_toc:
            self.skip_toc = False
            return

        if self.skip_toc:
            return

        if tag == "h1":
            text = self.text_buf.strip()
            self.text_buf = ""
            self.pdf.ln(6)
            self.pdf.set_font("Helvetica", "B", 22)
            self.pdf.set_text_color(*self.BLUE)
            self.pdf.cell(text=text, new_x="LMARGIN", new_y="NEXT")
            # underline
            y = self.pdf.get_y() + 1
            self.pdf.set_draw_color(*self.BLUE)
            self.pdf.set_line_width(0.8)
            self.pdf.line(self.pdf.l_margin, y, self.pdf.l_margin + self.pdf.epw, y)
            self.pdf.ln(8)
            self._reset_font()

        elif tag == "h2":
            text = self.text_buf.strip()
            self.text_buf = ""
            self.pdf.ln(8)
            self.pdf.set_font("Helvetica", "B", 15)
            self.pdf.set_text_color(*self.BLUE)
            self.pdf.cell(text=text, new_x="LMARGIN", new_y="NEXT")
            y = self.pdf.get_y() + 1
            self.pdf.set_draw_color(200, 200, 200)
            self.pdf.set_line_width(0.3)
            self.pdf.line(self.pdf.l_margin, y, self.pdf.l_margin + self.pdf.epw, y)
            self.pdf.ln(5)
            self._reset_font()

        elif tag == "h3":
            text = self.text_buf.strip()
            self.text_buf = ""
            self.pdf.ln(5)
            self.pdf.set_font("Helvetica", "B", 12)
            self.pdf.set_text_color(44, 62, 80)
            self.pdf.cell(text=text, new_x="LMARGIN", new_y="NEXT")
            self.pdf.ln(3)
            self._reset_font()

        elif tag == "h4":
            text = self.text_buf.strip()
            self.text_buf = ""
            self.pdf.ln(4)
            self.pdf.set_font("Helvetica", "B", 11)
            self.pdf.set_text_color(52, 73, 94)
            self.pdf.cell(text=text, new_x="LMARGIN", new_y="NEXT")
            self.pdf.ln(3)
            self._reset_font()

        elif tag == "pre":
            self.in_pre = False
            code = self.pre_buf.rstrip("\n")
            self.pre_buf = ""
            self.pdf.ln(2)
            self.pdf.set_fill_color(*self.CODE_BG)
            self.pdf.set_font("Courier", "", 8.5)
            self.pdf.set_text_color(*self.DARK)
            # draw background + left border
            x = self.pdf.get_x()
            y_start = self.pdf.get_y()
            self.pdf.set_draw_color(*self.BLUE)
            self.pdf.set_line_width(1.0)
            for line in code.split("\n"):
                self.pdf.cell(
                    w=self.pdf.epw, text="  " + line,
                    new_x="LMARGIN", new_y="NEXT", fill=True,
                )
            y_end = self.pdf.get_y()
            self.pdf.line(x, y_start, x, y_end)
            self.pdf.ln(3)
            self._reset_font()

        elif tag == "code" and not self.in_pre:
            text = self.text_buf.strip()
            self.text_buf = ""
            self.in_code = False
            self.pdf.set_font("Courier", "", 9)
            self.pdf.set_fill_color(*self.CODE_BG)
            self.pdf.write(5, " " + text + " ")
            self._reset_font()

        elif tag == "table":
            self.in_table = False
            self._render_table()

        elif tag == "th":
            self.in_th = False
            self.current_row.append(("th", self.cell_buf.strip()))
            self.cell_buf = ""

        elif tag == "td":
            self.in_td = False
            self.current_row.append(("td", self.cell_buf.strip()))
            self.cell_buf = ""

        elif tag == "tr":
            if self.current_row:
                self.table_rows.append(self.current_row)
            self.current_row = []

        elif tag == "blockquote":
            self.in_blockquote = False
            text = self.bq_buf.strip()
            self.bq_buf = ""
            self.pdf.ln(2)
            self.pdf.set_fill_color(*self.QUOTE_BG)
            self.pdf.set_draw_color(*self.QUOTE_BORDER)
            self.pdf.set_line_width(1.0)
            x = self.pdf.get_x()
            y_start = self.pdf.get_y()
            self.pdf.set_font("Helvetica", "I", 9.5)
            self.pdf.set_text_color(125, 102, 8)
            self.pdf.multi_cell(
                w=self.pdf.epw, text=text,
                new_x="LMARGIN", new_y="NEXT", fill=True,
            )
            y_end = self.pdf.get_y()
            self.pdf.line(x, y_start, x, y_end)
            self.pdf.ln(3)
            self._reset_font()

        elif tag == "li":
            self.in_li = False
            text = self.li_buf.strip()
            self.li_buf = ""
            self.pdf.set_x(self.pdf.l_margin + 6)
            self.pdf.set_font("Helvetica", "", 10)
            self.pdf.set_text_color(*self.DARK)
            bullet = "-  "
            self.pdf.multi_cell(
                w=self.pdf.epw - 6, text=bullet + text,
                new_x="LMARGIN", new_y="NEXT",
            )
            self.pdf.ln(1)

        elif tag in ("strong", "b"):
            text = self.text_buf.strip()
            self.text_buf = ""
            self.in_bold = False
            self.pdf.set_font("Helvetica", "B", 10)
            self.pdf.write(5, text)
            self._reset_font()

        elif tag == "a":
            self.in_a = False
            text = self.text_buf.strip()
            self.text_buf = ""
            self.pdf.set_text_color(41, 128, 185)
            self.pdf.write(5, text)
            self._reset_font()

        elif tag == "p":
            self._flush_text()
            self.pdf.ln(3)

    def handle_data(self, data):
        if self.skip_toc:
            return

        if self.in_pre:
            self.pre_buf += data
        elif self.in_th or self.in_td:
            self.cell_buf += data
        elif self.in_blockquote:
            self.bq_buf += data
        elif self.in_li:
            self.li_buf += data
        else:
            self.text_buf += data

    def _flush_text(self):
        text = self.text_buf.strip()
        self.text_buf = ""
        if not text:
            return
        self.pdf.set_font("Helvetica", "", 10)
        self.pdf.set_text_color(*self.DARK)
        self.pdf.multi_cell(
            w=self.pdf.epw, text=text,
            new_x="LMARGIN", new_y="NEXT",
        )

    def _reset_font(self):
        self.pdf.set_font("Helvetica", "", 10)
        self.pdf.set_text_color(*self.DARK)

    def _render_table(self):
        """Render accumulated table rows."""
        if not self.table_rows:
            return

        num_cols = max(len(r) for r in self.table_rows)
        if num_cols == 0:
            return

        col_w = self.pdf.epw / num_cols
        self.pdf.ln(3)

        for row in self.table_rows:
            is_header = row and row[0][0] == "th"

            if is_header:
                self.pdf.set_font("Helvetica", "B", 9)
                self.pdf.set_fill_color(*self.TH_BG)
                self.pdf.set_text_color(*self.TH_FG)
            else:
                self.pdf.set_font("Helvetica", "", 9)
                self.pdf.set_fill_color(245, 245, 245)
                self.pdf.set_text_color(*self.DARK)

            self.pdf.set_draw_color(187, 187, 187)
            row_height = 7
            for _, cell_text in row:
                self.pdf.cell(
                    w=col_w, h=row_height, text=cell_text,
                    border=1, fill=True,
                )
            # fill remaining cells if row is short
            for _ in range(num_cols - len(row)):
                self.pdf.cell(w=col_w, h=row_height, text="", border=1, fill=True)
            self.pdf.ln(row_height)

        self.pdf.ln(3)
        self._reset_font()
        self.table_rows = []


def generate_pdf():
    """Main entry point: read markdown, convert to PDF."""
    ensure_dependencies()
    from fpdf import FPDF

    if not MANUAL_MD.exists():
        print(f"ERROR: {MANUAL_MD} not found")
        sys.exit(1)

    version = read_version()
    md_text = MANUAL_MD.read_text(encoding="utf-8")

    # Update version in the markdown header
    md_text = re.sub(
        r"\*\*Version [\d.]+\*\*",
        f"**Version {version}**",
        md_text,
        count=1,
    )

    html_body = md_to_html(md_text)

    # Replace Unicode characters that core PDF fonts can't handle
    html_body = (
        html_body
        .replace("\u2014", "--")   # em dash
        .replace("\u2013", "-")    # en dash
        .replace("\u2019", "'")    # right single quote
        .replace("\u2018", "'")    # left single quote
        .replace("\u201c", '"')    # left double quote
        .replace("\u201d", '"')    # right double quote
        .replace("\u2026", "...")  # ellipsis
        .replace("\u2022", "-")    # bullet (we add our own)
        .replace("\u2192", "->")   # arrow
        .replace("\u2190", "<-")   # arrow
        .replace("\u2261", "=")    # identical to
        .replace("\u00a0", " ")    # non-breaking space
    )

    # ── Build PDF ────────────────────────────────────────────────────────
    pdf = FPDF()
    pdf.set_auto_page_break(auto=True, margin=20)
    pdf.add_page()

    # ── Cover page ───────────────────────────────────────────────────────
    pdf.ln(60)
    pdf.set_font("Helvetica", "B", 36)
    pdf.set_text_color(26, 82, 118)
    pdf.cell(w=0, text="Mail Agent", align="C", new_x="LMARGIN", new_y="NEXT")
    pdf.ln(10)
    pdf.set_font("Helvetica", "", 18)
    pdf.set_text_color(85, 85, 85)
    pdf.cell(w=0, text="User Manual", align="C", new_x="LMARGIN", new_y="NEXT")
    pdf.ln(6)
    pdf.set_font("Helvetica", "", 14)
    pdf.cell(w=0, text=f"Version {version}", align="C", new_x="LMARGIN", new_y="NEXT")
    pdf.ln(20)
    pdf.set_font("Helvetica", "I", 11)
    pdf.set_text_color(136, 136, 136)
    pdf.cell(
        w=0,
        text="A free, open-source tool for downloading,",
        align="C", new_x="LMARGIN", new_y="NEXT",
    )
    pdf.cell(
        w=0,
        text="organizing, and cleaning up your email archive",
        align="C", new_x="LMARGIN", new_y="NEXT",
    )
    pdf.ln(30)
    pdf.set_font("Helvetica", "", 10)
    pdf.set_text_color(136, 136, 136)
    pdf.cell(
        w=0,
        text=f"Last updated: August 2026",
        align="C", new_x="LMARGIN", new_y="NEXT",
    )

    # ── Content pages ────────────────────────────────────────────────────
    pdf.add_page()
    renderer = ManualPDFRenderer(pdf)
    renderer.feed(html_body)

    # ── Footer on every page ─────────────────────────────────────────────
    # fpdf2 doesn't have automatic page footers, so we skip that

    # ── Save ─────────────────────────────────────────────────────────────
    OUTPUT_PDF.parent.mkdir(parents=True, exist_ok=True)
    pdf.output(str(OUTPUT_PDF))
    print(f"PDF generated: {OUTPUT_PDF}")
    print(f"Version: {version}")
    size_kb = OUTPUT_PDF.stat().st_size / 1024
    print(f"Size: {size_kb:.0f} KB")

    # Also copy to the local email archive folder so the user always has it
    import shutil
    import sys
    if sys.platform == "win32":
        local_root = Path(r"C:\MailAgentEmails")
    elif sys.platform == "darwin":
        local_root = Path.home() / "Library" / "Application Support" / "MailAgent" / "emails"
    else:
        import os
        xdg = os.environ.get("XDG_DATA_HOME", str(Path.home() / ".local" / "share"))
        local_root = Path(xdg) / "mailagent" / "emails"
    LOCAL_COPY = local_root / "Mail_Agent_User_Manual.pdf"
    if LOCAL_COPY.parent.exists():
        shutil.copy2(str(OUTPUT_PDF), str(LOCAL_COPY))
        print(f"Local copy updated: {LOCAL_COPY}")


if __name__ == "__main__":
    generate_pdf()
