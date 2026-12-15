"""Generate PDF fixtures for pdf-merge / pdf-split tests (QA-01).

Usage (from tests/fixtures/scripts):
    uv run python gen_pdfs.py

Tools: reportlab (BSD), pypdf (BSD), Pillow (HPND). No PyMuPDF/AGPL.
All text is synthetic. No real documents or personal data.

Korean text uses reportlab's built-in CID fonts (HYSMyeongJo-Medium, HYGothic-Medium).
They are NOT embedded (viewer supplies the font; PDFium substitutes on Linux CI).
Every page carries a machine-readable marker "FIXTURE:<name>:P<n>/<total>" so order checks
after merge/split can use plain text extraction.

Determinism: reportlab output uses invariant mode and is byte-identical across runs.
Encrypted files differ per run (random salt/IV); expectations are still identical.
"""
from __future__ import annotations

import hashlib
import io
import json
import logging
import random
import sys
import unicodedata
from pathlib import Path

from PIL import Image, ImageDraw, ImageFilter, ImageFont
from pypdf import PdfReader, PdfWriter
from pypdf.generic import NameObject, RectangleObject
from reportlab.lib.colors import Color, black, red, white
from reportlab.lib.pagesizes import A3, A4, A5, B5, letter, landscape
from reportlab.lib.units import mm
from reportlab.lib.utils import ImageReader
from reportlab.pdfbase import pdfmetrics
from reportlab.pdfbase.cidfonts import UnicodeCIDFont
from reportlab.pdfgen import canvas

HERE = Path(__file__).resolve().parent
OUT = HERE.parent / "pdf"
SEED = 20261215
logging.getLogger("pypdf").setLevel(logging.CRITICAL)  # corrupt fixtures are expected to warn

pdfmetrics.registerFont(UnicodeCIDFont("HYSMyeongJo-Medium"))
pdfmetrics.registerFont(UnicodeCIDFont("HYGothic-Medium"))
SERIF, SANS = "HYSMyeongJo-Medium", "HYGothic-Medium"

# Synthetic Korean body text (no real organisation data, no personal data).
KO_LINES = [
    "이 문서는 자동 시험용으로 만든 가짜 문서입니다. 실제 공문서가 아닙니다.",
    "가나다라마바사아자차카타파하 ABCDEFG abcdefg 0123456789",
    "다람쥐 헌 쳇바퀴에 타고파. 키스의 고유조건은 입술끼리 만나야 하고 특별한 기술은 필요치 않다.",
    "쪽 순서 검증을 위해 모든 쪽 아래에 FIXTURE 표식이 있습니다.",
    "특수문자: ㈜ ① ② ③ ※ → ← ↑ ↓ 「」『』 · … ‘’ “” ㎡ ℃ ￦",
    "띄어쓰기와 줄바꿈 확인용 긴 문장입니다. 띄어쓰기와 줄바꿈 확인용 긴 문장입니다.",
]


def new_canvas(path: Path, title: str, pagesize=A4) -> canvas.Canvas:
    c = canvas.Canvas(str(path), pagesize=pagesize, invariant=1, pageCompression=1)
    c.setTitle(title)
    c.setAuthor("andomi QA fixtures")
    c.setSubject("synthetic test fixture")
    c.setCreator("tests/fixtures/scripts/gen_pdfs.py")
    return c


def marker(c: canvas.Canvas, name: str, n: int, total: int) -> None:
    w, _ = c._pagesize
    c.setFont("Helvetica", 8)
    c.setFillColor(black)
    c.drawString(15 * mm, 8 * mm, f"FIXTURE:{name}:P{n}/{total}")
    c.drawRightString(w - 15 * mm, 8 * mm, f"- {n} -")


def big_page_number(c: canvas.Canvas, label: str) -> None:
    w, h = c._pagesize
    c.setFont("Helvetica-Bold", min(w, h) / 5)
    c.setFillColor(Color(0.85, 0.85, 0.85))
    c.drawCentredString(w / 2, h / 2 - min(w, h) / 15, label)
    c.setFillColor(black)


def text_page(c: canvas.Canvas, heading: str, lines: list[str], y0: float | None = None) -> None:
    w, h = c._pagesize
    y = y0 if y0 is not None else h - 25 * mm
    c.setFont(SANS, 16)
    c.drawString(20 * mm, y, heading)
    y -= 12 * mm
    c.setFont(SERIF, 10.5)
    for line in lines:
        if y < 20 * mm:
            break
        c.drawString(20 * mm, y, line)
        y -= 6.5 * mm


# ---------------------------------------------------------------- basic text

def gen_text_ko_10p(path: Path, name: str) -> None:
    c = new_canvas(path, "한글 텍스트 10쪽 시험 문서")
    for i in range(1, 11):
        big_page_number(c, str(i))
        text_page(c, f"제{i}쪽: 한글 텍스트 시험", KO_LINES * 5)
        marker(c, name, i, 10)
        c.showPage()
    c.save()


def gen_labeled(path: Path, name: str, label: str, n: int, size=A4) -> None:
    """Small files for merge-order tests: pages show e.g. A1, A2, A3."""
    c = new_canvas(path, f"merge set {label}", pagesize=size)
    for i in range(1, n + 1):
        c.setPageSize(size)
        big_page_number(c, f"{label}{i}")
        text_page(c, f"합치기 순서 시험 {label}{i}", KO_LINES[:3])
        marker(c, name, i, n)
        c.showPage()
    c.save()


def gen_bookmarks_links(path: Path, name: str) -> None:
    c = new_canvas(path, "책갈피와 링크 6쪽")
    total = 6
    for i in range(1, total + 1):
        key = f"p{i}"
        c.bookmarkPage(key)
        c.addOutlineEntry(f"{i}장. 시험 장 제목", key, level=0)
        if i % 2 == 0:
            c.addOutlineEntry(f"{i}.1 하위 절", key, level=1)
        big_page_number(c, str(i))
        text_page(c, f"{i}장. 책갈피 시험", KO_LINES[:2])
        if i == 1:
            c.setFont(SANS, 11)
            for j in range(2, total + 1):
                y = 200 * mm - j * 9 * mm
                c.setFillColor(Color(0, 0, 0.8))
                c.drawString(25 * mm, y, f"→ {j}장으로 이동(내부 링크)")
                c.linkRect("", f"p{j}", (24 * mm, y - 2 * mm, 90 * mm, y + 5 * mm), relative=0)
            c.drawString(25 * mm, 130 * mm, "외부 링크: https://example.com/")
            c.linkURL("https://example.com/", (24 * mm, 128 * mm, 90 * mm, 135 * mm), relative=0)
            c.setFillColor(black)
        marker(c, name, i, total)
        c.showPage()
    c.showOutline()
    c.save()


# ---------------------------------------------------------------- scan-like

def scan_image(rng: random.Random, page_no: int, color: bool) -> Image.Image:
    W, H = 1240, 1754  # A4 @150dpi
    img = Image.new("RGB", (W, H), (246, 244, 236) if color else (240, 240, 240))
    d = ImageDraw.Draw(img)
    font_title = ImageFont.load_default(size=44)
    font = ImageFont.load_default(size=24)
    d.text((120, 120), f"SCANNED TEST PAGE {page_no}", fill=(20, 20, 20), font=font_title)
    y = 230
    while y < H - 200:
        words = " ".join(rng.choice(["lorem", "ipsum", "dolor", "sit", "amet", "fixture", "andomi", "scan", "page", "test"]) for _ in range(9))
        d.text((120, y), words, fill=(35, 35, 35), font=font)
        y += 40
    # table-like box
    d.rectangle((120, H - 520, W - 120, H - 320), outline=(30, 30, 30), width=3)
    for k in range(1, 4):
        x = 120 + k * (W - 240) // 4
        d.line((x, H - 520, x, H - 320), fill=(30, 30, 30), width=2)
    if color:
        # red seal-like mark (synthetic)
        cx, cy, r = W - 260, H - 260, 90
        d.ellipse((cx - r, cy - r, cx + r, cy + r), outline=(200, 30, 30), width=10)
        d.text((cx - 55, cy - 15), "SEAL", fill=(200, 30, 30), font=font_title)
    # noise + slight skew like a flatbed scan
    px = img.load()
    for _ in range(25000):
        x, yy = rng.randrange(W), rng.randrange(H)
        v = rng.randrange(0, 90)
        px[x, yy] = (v, v, v)
    img = img.rotate(rng.uniform(-1.2, 1.2), resample=Image.BICUBIC, expand=False, fillcolor=(200, 200, 200))
    img = img.filter(ImageFilter.GaussianBlur(0.6))
    return img if color else img.convert("L")


def gen_scan(path: Path, name: str, pages: int) -> None:
    rng = random.Random(SEED)
    c = new_canvas(path, "스캔형 이미지 PDF (텍스트 레이어 없음)")
    w, h = A4
    for i in range(1, pages + 1):
        img = scan_image(rng, i, color=(i % 2 == 1))
        buf = io.BytesIO()
        img.save(buf, "JPEG", quality=70)
        buf.seek(0)
        c.drawImage(ImageReader(buf), 0, 0, width=w, height=h)
        # deliberately no text layer, no marker string (image only)
        c.showPage()
    c.save()


# ---------------------------------------------------------------- AcroForm

def gen_form(path: Path, name: str) -> None:
    c = new_canvas(path, "양식(AcroForm) 시험")
    form = c.acroForm
    c.setFont(SANS, 16)
    c.drawString(20 * mm, 270 * mm, "시험용 신청서 양식 (가상)")
    c.setFont(SERIF, 11)
    labels = [("성명(가상)", "name", "Hong Gildong"), ("부서", "dept", "QA Team"), ("메모", "memo", "")]
    y = 250 * mm
    for label, fname, val in labels:
        c.drawString(20 * mm, y + 2 * mm, label)
        form.textfield(name=fname, tooltip=label, x=55 * mm, y=y, width=110 * mm, height=8 * mm,
                       value=val, borderStyle="inset", forceBorder=True)
        y -= 14 * mm
    c.drawString(20 * mm, y + 2 * mm, "동의")
    form.checkbox(name="agree", tooltip="agree", x=55 * mm, y=y, size=7 * mm, checked=True, buttonStyle="check")
    y -= 14 * mm
    c.drawString(20 * mm, y + 2 * mm, "구분")
    for k, opt in enumerate(["A", "B", "C"]):
        form.radio(name="kind", tooltip="kind", value=opt, selected=(opt == "B"), x=55 * mm + k * 20 * mm, y=y, size=7 * mm)
        c.drawString(63 * mm + k * 20 * mm, y + 2 * mm, opt)
    y -= 14 * mm
    c.drawString(20 * mm, y + 2 * mm, "선택")
    form.choice(name="choice", tooltip="choice", value="two", options=["one", "two", "three"],
                x=55 * mm, y=y, width=50 * mm, height=8 * mm)
    marker(c, name, 1, 2)
    c.showPage()
    c.setFont(SERIF, 11)
    c.drawString(20 * mm, 270 * mm, "2쪽: 서명란")
    form.textfield(name="sign_date", tooltip="date", x=55 * mm, y=250 * mm, width=60 * mm, height=8 * mm, value="2026-01-01")
    marker(c, name, 2, 2)
    c.showPage()
    c.save()


# ---------------------------------------------------------------- page sizes

def gen_mixed_sizes(path: Path, name: str) -> None:
    pages = [
        ("A4 세로", A4),
        ("A4 가로", landscape(A4)),
        ("Letter 세로", letter),
        ("A3 세로", A3),
        ("A5 가로", landscape(A5)),
        ("B5(ISO) 세로", B5),
        ("영수증형 80x297mm", (80 * mm, 297 * mm)),
        ("정사각 150mm", (150 * mm, 150 * mm)),
        ("A4 세로 + /Rotate 90", A4),
        ("A4 세로 + /Rotate 270", A4),
        ("A4 세로 + /Rotate 180", A4),
        ("A4 + CropBox(가운데 절반)", A4),
    ]
    total = len(pages)
    buf = io.BytesIO()
    c = canvas.Canvas(buf, pagesize=A4, invariant=1)
    c.setTitle("쪽마다 크기와 방향이 다른 문서")
    for i, (label, size) in enumerate(pages, 1):
        c.setPageSize(size)
        w, h = size
        c.setStrokeColor(red)
        c.rect(3 * mm, 3 * mm, w - 6 * mm, h - 6 * mm)
        c.setFillColor(black)
        big_page_number(c, str(i))
        c.setFont(SANS, 10 if w < 100 * mm else 14)
        c.drawString(6 * mm, h - 12 * mm, f"{i}. {label}")
        c.setFont("Helvetica", 8)
        c.drawString(6 * mm, h - 18 * mm, f"MediaBox {w/mm:.0f}x{h/mm:.0f} mm, TOP arrow ↑")
        c.setFont(SANS, 24)
        c.drawCentredString(w / 2, h - 32 * mm, "↑ 위")
        marker(c, name, i, total)
        c.showPage()
    c.save()
    reader = PdfReader(io.BytesIO(buf.getvalue()))
    writer = PdfWriter(clone_from=reader)
    writer.pages[8].rotate(90)
    writer.pages[9].rotate(270)
    writer.pages[10].rotate(180)
    p = writer.pages[11]
    w, h = float(p.mediabox.width), float(p.mediabox.height)
    p.cropbox = RectangleObject([w * 0.25, h * 0.25, w * 0.75, h * 0.75])
    writer.add_metadata({"/Title": "쪽마다 크기와 방향이 다른 문서", "/Creator": "gen_pdfs.py"})
    with open(path, "wb") as f:
        writer.write(f)


# ---------------------------------------------------------------- large

def gen_large(path: Path, name: str, pages: int = 500) -> None:
    c = new_canvas(path, f"{pages}쪽 대용량 시험 문서")
    for i in range(1, pages + 1):
        big_page_number(c, str(i))
        text_page(c, f"{pages}쪽 문서의 {i}쪽", KO_LINES[(i % len(KO_LINES)):] + KO_LINES[:(i % len(KO_LINES))])
        if i % 50 == 1:
            c.bookmarkPage(f"p{i}")
            c.addOutlineEntry(f"{i}~{min(i+49, pages)}쪽", f"p{i}", level=0)
        marker(c, name, i, pages)
        c.showPage()
    c.showOutline()
    c.save()


# ---------------------------------------------------------------- encrypted

def gen_encrypted(src: Path, path: Path, user_pw: str, owner_pw: str, algorithm: str, permissions: int | None = None) -> None:
    reader = PdfReader(src)
    writer = PdfWriter(clone_from=reader)
    kwargs = {"user_password": user_pw, "owner_password": owner_pw, "algorithm": algorithm}
    if permissions is not None:
        kwargs["permissions_flag"] = permissions
    writer.encrypt(**kwargs)
    with open(path, "wb") as f:
        writer.write(f)


# ---------------------------------------------------------------- misc structure

def gen_attachment(src: Path, path: Path) -> None:
    writer = PdfWriter(clone_from=PdfReader(src))
    writer.add_attachment("attached_note.txt", "첨부 파일 시험용 텍스트입니다.\n".encode("utf-8"))
    with open(path, "wb") as f:
        writer.write(f)


def gen_incremental(src: Path, path: Path) -> None:
    """Original bytes + an incremental update section (second xref/trailer) that changes metadata
    and appends a page. Readers must honour the latest xref: expected 4 pages."""
    base = src.read_bytes()
    tmp = path.with_suffix(".base.tmp")
    tmp.write_bytes(base)
    writer = PdfWriter(tmp, incremental=True)
    extra = PdfReader(io.BytesIO(_one_page_pdf("INCREMENTAL", "incremental_update", 4, 4)))
    writer.add_page(extra.pages[0])
    writer.add_metadata({"/Title": "incremental update (4쪽)"})
    with open(path, "wb") as f:
        writer.write(f)
    tmp.unlink()


def _one_page_pdf(label: str, name: str, n: int, total: int) -> bytes:
    buf = io.BytesIO()
    c = canvas.Canvas(buf, pagesize=A4, invariant=1)
    big_page_number(c, label)
    marker(c, name, n, total)
    c.showPage()
    c.save()
    return buf.getvalue()


def corrupt_variants(src: Path) -> dict[str, bytes]:
    data = src.read_bytes()
    rng = random.Random(SEED)
    out: dict[str, bytes] = {}
    # 1) truncated at 60% (no trailer, no xref)
    out["corrupt_truncated.pdf"] = data[: int(len(data) * 0.6)]
    # 2) wrong startxref offset (xref still present -> PDFium may repair by scanning)
    idx = data.rfind(b"startxref")
    tail = data[idx:].split(b"\n")
    tail[1] = b"999999"
    out["corrupt_bad_startxref.pdf"] = data[:idx] + b"\n".join(tail)
    # 3) garbage inside a content stream (structure intact, page content broken)
    s = data.find(b"stream", len(data) // 3) + 8
    garbage = bytes(rng.randrange(256) for _ in range(400))
    out["corrupt_stream_garbage.pdf"] = data[:s] + garbage + data[s + 400:]
    # 4) header destroyed (first 1 KB zeroed)
    out["corrupt_header_zeroed.pdf"] = b"\x00" * 1024 + data[1024:]
    # 5) 0 bytes
    out["empty_0byte.pdf"] = b""
    # 6) HTML error page saved as .pdf (failed download)
    out["not_pdf_html.pdf"] = ("<!DOCTYPE html><html><head><meta charset='utf-8'><title>404</title></head>"
                               "<body><h1>404 Not Found</h1><p>시험용 가짜 오류 페이지</p></body></html>\n").encode("utf-8")
    # 7) DRM-like: whole file looks encrypted (high entropy), neutral fake header (not any real vendor format)
    out["drm_like_encrypted.pdf"] = b"ANDOMI-FAKE-DRM-CONTAINER\x00\x01" + bytes(rng.randrange(256) for _ in range(len(data)))
    return out


# ---------------------------------------------------------------- main

def sha256(p: Path) -> str:
    return hashlib.sha256(p.read_bytes()).hexdigest()


def describe(p: Path) -> str:
    try:
        r = PdfReader(p)
        if r.is_encrypted:
            ok = r.decrypt("")
            if not ok:
                return "encrypted (open password required)"
            return f"encrypted (owner pw only), pages={len(r.pages)}"
        n = len(r.pages)
        sizes = {(round(float(pg.mediabox.width)), round(float(pg.mediabox.height)), int(pg.get('/Rotate', 0) or 0)) for pg in r.pages}
        extra = []
        if r.get_fields():
            extra.append(f"fields={len(r.get_fields())}")
        if r.outline:
            extra.append("outline")
        if r.attachments:
            extra.append(f"attachments={len(r.attachments)}")
        return f"pages={n} sizes={len(sizes)} {' '.join(extra)}".strip()
    except Exception as e:  # noqa: BLE001
        return f"pypdf error: {type(e).__name__}"


def main() -> int:
    OUT.mkdir(parents=True, exist_ok=True)
    made: list[Path] = []

    def p(fname: str) -> Path:
        path = OUT / fname
        made.append(path)
        return path

    gen_text_ko_10p(p("text_ko_10p.pdf"), "text_ko_10p")
    gen_labeled(p("merge_a_3p.pdf"), "merge_a_3p", "A", 3)
    gen_labeled(p("merge_b_2p.pdf"), "merge_b_2p", "B", 2)
    gen_labeled(p("merge_c_1p_landscape.pdf"), "merge_c_1p_landscape", "C", 1, size=landscape(A4))
    gen_labeled(p("merge_d_1p_letter.pdf"), "merge_d_1p_letter", "D", 1, size=letter)
    gen_bookmarks_links(p("bookmarks_links_6p.pdf"), "bookmarks_links_6p")
    gen_scan(p("scan_image_only_4p.pdf"), "scan_image_only_4p", 4)
    gen_form(p("form_acroform_2p.pdf"), "form_acroform_2p")
    gen_mixed_sizes(p("mixed_sizes_rotation_12p.pdf"), "mixed_sizes_rotation_12p")
    gen_large(p("large_500p.pdf"), "large_500p", 500)

    src3 = OUT / "merge_a_3p.pdf"
    gen_encrypted(src3, p("encrypted_open_pw_aes256.pdf"), "test1234", "owner5678", "AES-256")
    gen_encrypted(src3, p("encrypted_open_pw_rc4_128.pdf"), "test1234", "owner5678", "RC4-128")
    # owner password only: opens without password, printing/copying restricted
    gen_encrypted(src3, p("encrypted_owner_only_aes128.pdf"), "", "owner5678", "AES-128", permissions=0)
    gen_attachment(src3, p("with_attachment_3p.pdf"))
    gen_incremental(src3, p("incremental_update_4p.pdf"))

    for fname, data in corrupt_variants(OUT / "text_ko_10p.pdf").items():
        p(fname).write_bytes(data)

    # Korean / awkward file names (content = copies of small fixtures)
    names = {
        "한글파일명_시험문서.pdf": "merge_b_2p.pdf",
        "공백 과 괄호 (최종) [v2] 복사본.pdf": "merge_a_3p.pdf",
        unicodedata.normalize("NFD", "자모분리_NFD_파일명.pdf"): "merge_b_2p.pdf",
        ("아주긴한글파일명" * 10) + ".pdf": "merge_c_1p_landscape.pdf",
    }
    for fname, src in names.items():
        p(fname).write_bytes((OUT / src).read_bytes())

    manifest = {}
    print(f"{'file':<58} {'bytes':>9}  description")
    for path in made:
        size = path.stat().st_size
        desc = describe(path)
        manifest[path.name] = {"bytes": size, "sha256": sha256(path), "pypdf": desc}
        print(f"{path.name:<58} {size:>9}  {desc}")
    (HERE / "pdf_generated.json").write_text(json.dumps(manifest, ensure_ascii=False, indent=1, sort_keys=True) + "\n", encoding="utf-8")
    print(f"\n{len(made)} files written to {OUT}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
