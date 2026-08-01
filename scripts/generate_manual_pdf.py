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
        extensions=["tables", "fenced_code", "toc", "sane_lists"],
    )


# ── Custom FPDF with page numbers ────────────────────────────────────────────

class ManualPDF:
    """Wrapper that creates an FPDF with page footers."""

    @staticmethod
    def create(version: str):
        from fpdf import FPDF

        class PDF(FPDF):
            def footer(self):
                if self.page_no() == 1:
                    return  # no footer on cover page
                self.set_y(-15)
                self.set_font("Helvetica", "I", 8)
                self.set_text_color(160, 160, 160)
                self.cell(
                    w=0,
                    text=(
                        f"Mail Agent User Manual v{version}"
                        f"    |    Page {self.page_no()}"
                    ),
                    align="C",
                )

        return PDF()


# ── HTML-to-FPDF renderer ───────────────────────────────────────────────────

class ManualPDFRenderer(HTMLParser):
    """Parse HTML from markdown and render into an FPDF document.

    Improvements over the original:
      - Ordered lists with proper numbering (1. 2. 3.)
      - Hanging indent: wrapped text aligns under the first word, not the
        bullet/number
      - Nested list support with increasing indentation
      - Auto-width table columns based on content length
      - Inline bold and code rendered inside list items and paragraphs
      - Alternating row shading in tables
      - Proper paragraph spacing
    """

    # ── Colors ───────────────────────────────────────────────────────────
    BLUE = (26, 82, 118)
    DARK = (34, 34, 34)
    GRAY = (136, 136, 136)
    CODE_BG = (244, 244, 244)
    TH_BG = (26, 82, 118)
    TH_FG = (255, 255, 255)
    ROW_EVEN = (250, 250, 250)
    ROW_ODD = (255, 255, 255)
    QUOTE_BG = (254, 249, 231)
    QUOTE_BORDER = (230, 126, 34)
    LINK_COLOR = (41, 128, 185)

    # ── Layout constants ─────────────────────────────────────────────────
    LINE_H = 5          # default line height
    INDENT_PER_LEVEL = 8   # px indent per nesting level
    BULLET_W = 8        # width reserved for bullet / number label
    PARA_SPACING = 4    # spacing after paragraphs

    def __init__(self, pdf):
        super().__init__()
        self.pdf = pdf

        # Tag tracking
        self.tag_stack = []

        # ── Inline content accumulator ───────────────────────────────
        # Instead of a flat text_buf, we accumulate *segments* so we can
        # render mixed bold / code / normal inline text.
        self.segments = []  # list of (style, text)
        #   style: "normal", "bold", "code", "link"

        self.current_style = "normal"

        # ── Pre / code block ─────────────────────────────────────────
        self.in_pre = False
        self.pre_buf = ""

        # ── Lists ────────────────────────────────────────────────────
        self.list_stack = []   # stack of ("ol"|"ul", counter)
        self.in_li = False
        self.li_segments = []

        # ── Tables ───────────────────────────────────────────────────
        self.in_table = False
        self.in_th = False
        self.in_td = False
        self.table_rows = []   # list of rows; each row = list of (type, text)
        self.current_row = []
        self.cell_buf = ""

        # ── Blockquote ───────────────────────────────────────────────
        self.in_blockquote = False
        self.bq_buf = ""

        # ── TOC skip ─────────────────────────────────────────────────
        self.skip_toc = False

    # ── Helpers ──────────────────────────────────────────────────────────

    def _push_segment(self, text):
        """Push current text into the segment list."""
        if text:
            self.segments.append((self.current_style, text))

    def _collect_segments(self):
        """Return accumulated segments and reset."""
        segs = self.segments
        self.segments = []
        return segs

    def _render_segments(self, segs, x_start=None, width=None):
        """Render a list of (style, text) segments as flowing inline text
        using multi_cell for proper wrapping."""
        if not segs:
            return

        # Merge into a single string (for multi_cell wrapping) and render
        # with style changes via write().
        # fpdf2's write() handles wrapping naturally.
        if x_start is not None:
            self.pdf.set_x(x_start)

        for style, text in segs:
            if style == "bold":
                self.pdf.set_font("Helvetica", "B", 10)
                self.pdf.set_text_color(*self.DARK)
                self.pdf.write(self.LINE_H, text)
            elif style == "code":
                self.pdf.set_font("Courier", "", 9)
                self.pdf.set_fill_color(*self.CODE_BG)
                self.pdf.set_text_color(*self.DARK)
                self.pdf.write(self.LINE_H, text)
            elif style == "link":
                self.pdf.set_font("Helvetica", "", 10)
                self.pdf.set_text_color(*self.LINK_COLOR)
                self.pdf.write(self.LINE_H, text)
            else:
                self.pdf.set_font("Helvetica", "", 10)
                self.pdf.set_text_color(*self.DARK)
                self.pdf.write(self.LINE_H, text)

        self._reset_font()

    def _flush_segments(self):
        """Flush any pending inline segments as a paragraph."""
        segs = self._collect_segments()
        # Strip leading/trailing whitespace from first/last segment
        if segs:
            first_style, first_text = segs[0]
            segs[0] = (first_style, first_text.lstrip())
        if segs:
            last_style, last_text = segs[-1]
            segs[-1] = (last_style, last_text.rstrip())
        # Skip if only whitespace
        full_text = "".join(t for _, t in segs).strip()
        if not full_text:
            return
        self._render_segments(segs)
        self.pdf.ln(self.LINE_H)

    def _reset_font(self):
        self.pdf.set_font("Helvetica", "", 10)
        self.pdf.set_text_color(*self.DARK)

    def _list_indent(self):
        """Current indentation in mm based on list nesting depth."""
        return len(self.list_stack) * self.INDENT_PER_LEVEL

    # ── HTMLParser callbacks ─────────────────────────────────────────────

    def handle_starttag(self, tag, attrs):
        self.tag_stack.append(tag)

        if tag == "div":
            attr_dict = dict(attrs)
            if "toc" in attr_dict.get("class", ""):
                self.skip_toc = True
        if self.skip_toc:
            return

        if tag in ("h1", "h2", "h3", "h4"):
            self._flush_segments()

        elif tag == "pre":
            self._flush_segments()
            self.in_pre = True
            self.pre_buf = ""

        elif tag == "code":
            if not self.in_pre:
                # Push any pending normal text first
                self.current_style = "code"

        elif tag == "table":
            self._flush_segments()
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
            self._flush_segments()
            self.in_blockquote = True
            self.bq_buf = ""

        elif tag == "ol":
            self._flush_segments()
            self.list_stack.append(("ol", 0))

        elif tag == "ul":
            self._flush_segments()
            self.list_stack.append(("ul", 0))

        elif tag == "li":
            self._flush_segments()
            self.in_li = True
            self.li_segments = []
            # Increment counter for ordered lists
            if self.list_stack:
                kind, count = self.list_stack[-1]
                self.list_stack[-1] = (kind, count + 1)

        elif tag in ("strong", "b"):
            self.current_style = "bold"

        elif tag == "a":
            self.current_style = "link"

        elif tag == "hr":
            self._flush_segments()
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
            elif self.in_li:
                self.li_segments.append(("normal", "\n"))
            else:
                self.segments.append(("normal", "\n"))

    def handle_endtag(self, tag):
        if self.tag_stack and self.tag_stack[-1] == tag:
            self.tag_stack.pop()

        if tag == "div" and self.skip_toc:
            self.skip_toc = False
            return
        if self.skip_toc:
            return

        if tag == "h1":
            segs = self._collect_segments()
            text = "".join(t for _, t in segs).strip()
            self.pdf.ln(6)
            self.pdf.set_font("Helvetica", "B", 22)
            self.pdf.set_text_color(*self.BLUE)
            self.pdf.cell(text=text, new_x="LMARGIN", new_y="NEXT")
            y = self.pdf.get_y() + 1
            self.pdf.set_draw_color(*self.BLUE)
            self.pdf.set_line_width(0.8)
            self.pdf.line(
                self.pdf.l_margin, y,
                self.pdf.l_margin + self.pdf.epw, y,
            )
            self.pdf.ln(8)
            self._reset_font()

        elif tag == "h2":
            segs = self._collect_segments()
            text = "".join(t for _, t in segs).strip()
            self.pdf.ln(8)
            self.pdf.set_font("Helvetica", "B", 15)
            self.pdf.set_text_color(*self.BLUE)
            self.pdf.cell(text=text, new_x="LMARGIN", new_y="NEXT")
            y = self.pdf.get_y() + 1
            self.pdf.set_draw_color(200, 200, 200)
            self.pdf.set_line_width(0.3)
            self.pdf.line(
                self.pdf.l_margin, y,
                self.pdf.l_margin + self.pdf.epw, y,
            )
            self.pdf.ln(5)
            self._reset_font()

        elif tag == "h3":
            segs = self._collect_segments()
            text = "".join(t for _, t in segs).strip()
            self.pdf.ln(5)
            self.pdf.set_font("Helvetica", "B", 12)
            self.pdf.set_text_color(44, 62, 80)
            self.pdf.cell(text=text, new_x="LMARGIN", new_y="NEXT")
            self.pdf.ln(3)
            self._reset_font()

        elif tag == "h4":
            segs = self._collect_segments()
            text = "".join(t for _, t in segs).strip()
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
            self.current_style = "normal"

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

        elif tag == "ol":
            if self.list_stack:
                self.list_stack.pop()
            if not self.list_stack:
                self.pdf.ln(2)

        elif tag == "ul":
            if self.list_stack:
                self.list_stack.pop()
            if not self.list_stack:
                self.pdf.ln(2)

        elif tag == "li":
            self.in_li = False
            self._render_list_item()

        elif tag in ("strong", "b"):
            self.current_style = "normal"

        elif tag == "a":
            self.current_style = "normal"

        elif tag == "p":
            if self.in_li:
                # paragraph inside list item -- just add line break
                self.li_segments.append(("normal", "\n"))
            elif self.in_blockquote:
                self.bq_buf += "\n"
            else:
                self._flush_segments()
                self.pdf.ln(self.PARA_SPACING)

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
            self.li_segments.append((self.current_style, data))
        else:
            self.segments.append((self.current_style, data))

    # ── List item rendering ──────────────────────────────────────────────

    def _render_list_item(self):
        """Render a single list item with proper bullet/number and hanging
        indent so wrapped lines align under the text, not under the
        bullet."""
        segs = self.li_segments
        self.li_segments = []

        # Strip leading/trailing whitespace
        if segs:
            first_style, first_text = segs[0]
            segs[0] = (first_style, first_text.lstrip())
        if segs:
            last_style, last_text = segs[-1]
            segs[-1] = (last_style, last_text.rstrip())

        full_text = "".join(t for _, t in segs).strip()
        if not full_text:
            return

        indent = self.pdf.l_margin + self._list_indent()

        # Determine bullet/number label
        if self.list_stack:
            kind, count = self.list_stack[-1]
            if kind == "ol":
                label = f"{count}."
            else:
                label = "-"
        else:
            label = "-"

        # ── Render the label ─────────────────────────────────────────
        self.pdf.set_x(indent)
        self.pdf.set_font("Helvetica", "B", 10)
        self.pdf.set_text_color(*self.DARK)
        self.pdf.cell(w=self.BULLET_W, text=label)

        # ── Render text content on a new line, indented past the label ──
        text_indent = indent + self.BULLET_W
        self.pdf.set_x(text_indent)

        # Use write() for inline styling; set left margin temporarily
        # so that wrapped text aligns to text_indent.
        old_l_margin = self.pdf.l_margin
        self.pdf.l_margin = text_indent

        for style, text in segs:
            if style == "bold":
                self.pdf.set_font("Helvetica", "B", 10)
                self.pdf.set_text_color(*self.DARK)
            elif style == "code":
                self.pdf.set_font("Courier", "", 9)
                self.pdf.set_text_color(*self.DARK)
            elif style == "link":
                self.pdf.set_font("Helvetica", "", 10)
                self.pdf.set_text_color(*self.LINK_COLOR)
            else:
                self.pdf.set_font("Helvetica", "", 10)
                self.pdf.set_text_color(*self.DARK)
            self.pdf.write(self.LINE_H, text)

        self.pdf.l_margin = old_l_margin
        self.pdf.ln(self.LINE_H + 1)
        self._reset_font()

    # ── Table rendering ──────────────────────────────────────────────────

    def _render_table(self):
        """Render table with auto-sized columns and alternating row colors."""
        if not self.table_rows:
            return

        num_cols = max(len(r) for r in self.table_rows)
        if num_cols == 0:
            return

        # ── Compute column widths proportional to max content length ──
        col_max_len = [0] * num_cols
        for row in self.table_rows:
            for i, (_, cell_text) in enumerate(row):
                col_max_len[i] = max(col_max_len[i], len(cell_text))

        total_len = sum(col_max_len) or 1
        # Minimum column width of 15mm, distribute remaining proportionally
        min_w = 15
        available = self.pdf.epw
        col_widths = []
        for length in col_max_len:
            w = max(min_w, (length / total_len) * available)
            col_widths.append(w)
        # Normalize to fit exactly into available width
        scale = available / sum(col_widths)
        col_widths = [w * scale for w in col_widths]

        self.pdf.ln(3)
        row_h = 7

        for row_idx, row in enumerate(self.table_rows):
            is_header = row and row[0][0] == "th"

            if is_header:
                self.pdf.set_font("Helvetica", "B", 9)
                self.pdf.set_fill_color(*self.TH_BG)
                self.pdf.set_text_color(*self.TH_FG)
            else:
                self.pdf.set_font("Helvetica", "", 9)
                if row_idx % 2 == 0:
                    self.pdf.set_fill_color(*self.ROW_EVEN)
                else:
                    self.pdf.set_fill_color(*self.ROW_ODD)
                self.pdf.set_text_color(*self.DARK)

            self.pdf.set_draw_color(210, 210, 210)

            for i in range(num_cols):
                if i < len(row):
                    _, cell_text = row[i]
                else:
                    cell_text = ""
                self.pdf.cell(
                    w=col_widths[i], h=row_h, text=cell_text,
                    border=1, fill=True,
                )
            self.pdf.ln(row_h)

        self.pdf.ln(3)
        self._reset_font()
        self.table_rows = []


# ── PDF generation ───────────────────────────────────────────────────────────

def generate_pdf():
    """Main entry point: read markdown, convert to PDF."""
    ensure_dependencies()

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
        .replace("\u2022", "-")    # bullet
        .replace("\u2192", "->")   # arrow
        .replace("\u2190", "<-")   # arrow
        .replace("\u2261", "=")    # identical to
        .replace("\u00a0", " ")    # non-breaking space
    )

    # ── Build PDF ────────────────────────────────────────────────────────
    pdf = ManualPDF.create(version)
    pdf.set_auto_page_break(auto=True, margin=20)
    pdf.add_page()

    # ── Cover page ───────────────────────────────────────────────────────
    pdf.ln(60)
    pdf.set_font("Helvetica", "B", 36)
    pdf.set_text_color(26, 82, 118)
    pdf.cell(
        w=0, text="Mail Agent",
        align="C", new_x="LMARGIN", new_y="NEXT",
    )
    pdf.ln(10)
    pdf.set_font("Helvetica", "", 18)
    pdf.set_text_color(85, 85, 85)
    pdf.cell(
        w=0, text="User Manual",
        align="C", new_x="LMARGIN", new_y="NEXT",
    )
    pdf.ln(6)
    pdf.set_font("Helvetica", "", 14)
    pdf.cell(
        w=0, text=f"Version {version}",
        align="C", new_x="LMARGIN", new_y="NEXT",
    )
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
        text="Last updated: August 2026",
        align="C", new_x="LMARGIN", new_y="NEXT",
    )

    # ── Content pages ────────────────────────────────────────────────────
    pdf.add_page()
    renderer = ManualPDFRenderer(pdf)
    renderer.feed(html_body)

    # ── Save ─────────────────────────────────────────────────────────────
    OUTPUT_PDF.parent.mkdir(parents=True, exist_ok=True)
    pdf.output(str(OUTPUT_PDF))
    print(f"PDF generated: {OUTPUT_PDF}")
    print(f"Version: {version}")
    size_kb = OUTPUT_PDF.stat().st_size / 1024
    print(f"Size: {size_kb:.0f} KB")

    # Also copy to the local email archive folder so the user always has it
    import shutil
    if sys.platform == "win32":
        local_root = Path(r"C:\MailAgentEmails")
    elif sys.platform == "darwin":
        local_root = (
            Path.home() / "Library" / "Application Support"
            / "MailAgent" / "emails"
        )
    else:
        import os
        xdg = os.environ.get(
            "XDG_DATA_HOME",
            str(Path.home() / ".local" / "share"),
        )
        local_root = Path(xdg) / "mailagent" / "emails"
    LOCAL_COPY = local_root / "Mail_Agent_User_Manual.pdf"
    if LOCAL_COPY.parent.exists():
        shutil.copy2(str(OUTPUT_PDF), str(LOCAL_COPY))
        print(f"Local copy updated: {LOCAL_COPY}")


if __name__ == "__main__":
    generate_pdf()
