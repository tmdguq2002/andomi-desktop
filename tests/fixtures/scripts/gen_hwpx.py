"""Generate HWPX fixtures (and one experimental HWP) with python-hwpx (Apache-2.0).

    uv run python gen_hwpx.py      (run gen_images.py first: uses images/logo/logo_01)

All text is synthetic. Nothing here has been opened in Hancom Hangul: these files only
pass python-hwpx's own structural checks. See README section 3.
"""
from __future__ import annotations

import io
import random
import sys
import zipfile
from datetime import datetime, timezone
from pathlib import Path

from hwpx import HwpxDocument

FIX = Path(__file__).resolve().parent.parent
OUT = FIX / "hwp"
SEED = 20261215
NOW = datetime(2026, 1, 1, tzinfo=timezone.utc)
BODY = "자동 시험용으로 만든 가짜 문장입니다. 실제 공문서가 아닙니다. ABC 123 ① ※ ㎡"


def new() -> HwpxDocument:
    return HwpxDocument.new(seed=SEED, now=NOW)


def page(doc: HwpxDocument, name: str, n: int, total: int) -> None:
    p = doc.add_paragraph(f"FIXTURE:{name}:P{n}/{total}")
    if n > 1:
        p.element.set("pageBreak", "1")
    for _ in range(5):
        doc.add_paragraph(BODY)


def text3() -> HwpxDocument:
    d = new()
    for i in range(1, 4):
        page(d, "text_3p", i, 3)
    return d


def table() -> HwpxDocument:
    d = new()
    page(d, "table", 1, 1)
    t = d.add_table(4, 3)
    for r in range(4):
        for c in range(3):
            t.cell(r, c).text = ["항목", "수량", "비고"][c] if r == 0 else f"시험 {r}-{c + 1}"
    return d


def picture() -> HwpxDocument:
    d = new()
    page(d, "picture", 1, 1)
    d.add_picture((FIX / "images/logo/logo_01_fictional_on_white.png").read_bytes(), "png", width_mm=80)
    return d


def main() -> int:
    OUT.mkdir(parents=True, exist_ok=True)
    good = {
        "hwpx_text_3p.hwpx": text3(),
        "hwpx_table_1p.hwpx": table(),
        "hwpx_picture_1p.hwpx": picture(),
        "한글 파일명 (시험) 문서.hwpx": text3(),
    }
    for name, doc in good.items():
        doc.save(OUT / name)
    src = (OUT / "hwpx_text_3p.hwpx").read_bytes()
    (OUT / "corrupt_truncated.hwpx").write_bytes(src[: len(src) // 2])
    buf = io.BytesIO()
    with zipfile.ZipFile(buf, "w") as z:
        z.writestr(zipfile.ZipInfo("readme.txt", (2026, 1, 1, 0, 0, 0)), "not an hwpx package\n")
    (OUT / "corrupt_plain_zip.hwpx").write_bytes(buf.getvalue())
    rng = random.Random(SEED)
    (OUT / "drm_like_random.hwp").write_bytes(b"ANDOMI-FAKE-DRM-CONTAINER\x00\x01" + rng.randbytes(8192))
    try:
        text3().save(OUT / "experimental_text_3p.hwp", format="hwp")
    except Exception as e:  # noqa: BLE001
        print(f"experimental HWP not written: {type(e).__name__}: {e}")

    bad = 0
    for p in sorted(OUT.iterdir()):
        try:
            text = HwpxDocument.open(p).text.plain()
            info = f"reopened, page markers={text.count('FIXTURE:')}"
        except Exception as e:  # noqa: BLE001
            info = f"rejected: {type(e).__name__}"
            bad += p.name in good
        print(f"{p.name:<36} {p.stat().st_size:>7}  {info}")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
