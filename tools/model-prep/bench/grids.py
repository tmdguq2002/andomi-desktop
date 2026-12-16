"""결과 그리드: 원본 | 모델별 합성(마젠타 배경). 실존 인물 사진이 들어가므로 저장소 밖에만 쓴다.

사용: python grids.py <출력 접두사> <모델.변형>...
"""
import sys

from PIL import Image, ImageDraw

from common import OUT, load_rgb, test_set

prefix, tags = sys.argv[1], sys.argv[2:]
CELL, PER = 420, 4
(OUT / "grids").mkdir(parents=True, exist_ok=True)
kinds = {}
for kind, p in test_set():
    kinds.setdefault(kind, []).append(p)
for kind, ps in kinds.items():
    for s in range(0, len(ps), PER):
        chunk = ps[s:s + PER]
        g = Image.new("RGB", (CELL * (len(tags) + 1), (CELL + 18) * len(chunk)), "white")
        d = ImageDraw.Draw(g)
        for r, p in enumerate(chunk):
            im = load_rgb(p)
            y = r * (CELL + 18)
            for c, tag in enumerate([None] + tags):
                cell = im
                if tag:
                    f = OUT / "masks" / tag / f"{p.stem}.png"
                    if not f.exists():
                        continue
                    mask = Image.open(f).resize(im.size, Image.BILINEAR)
                    cell = Image.composite(im, Image.new("RGB", im.size, (255, 0, 255)), mask)
                cell = cell.copy()
                cell.thumbnail((CELL - 4, CELL))
                g.paste(cell, (c * CELL, y + 16))
                d.text((c * CELL + 4, y + 2), tag or p.stem, fill="black")
        g.save(OUT / "grids" / f"{prefix}_{kind}_{s // PER + 1}.jpg", quality=88)
