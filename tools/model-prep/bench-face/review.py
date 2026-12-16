"""라벨 검토용 그림(저장소 밖). 사용: python review.py fp <태그> <임계값> | labels"""
import json
import sys

from PIL import Image, ImageDraw

from common import OUT, find, load
from evaluate import LAB, match


def crops(items, name, cell=170, cols=8):
    """items: (stem, box, 글자, 색). 상자의 2배 범위를 잘라 붙인다."""
    S = Image.new("RGB", (cols * cell, -(-len(items) // cols) * (cell + 16)), "white")
    d, cur, im = ImageDraw.Draw(S), None, None
    for i, (stem, b, text, color) in enumerate(items):
        if stem != cur:
            cur, im = stem, load(find(stem))
        r = max(b[2] - b[0], b[3] - b[1])
        cx, cy = (b[0] + b[2]) / 2, (b[1] + b[3]) / 2
        v = im.crop([round(v) for v in (cx - r, cy - r, cx + r, cy + r)]).resize((cell - 4, cell - 4))
        s = (cell - 4) / (2 * r)
        ImageDraw.Draw(v).rectangle([(b[0] - cx + r) * s, (b[1] - cy + r) * s, (b[2] - cx + r) * s, (b[3] - cy + r) * s], outline=color, width=2)
        x, y = i % cols * cell, i // cols * (cell + 16)
        S.paste(v, (x, y + 14))
        d.text((x + 2, y + 1), text, fill="black")
    S.save(OUT / "vis" / f"{name}.jpg", quality=88)
    print(OUT / "vis" / f"{name}.jpg", len(items))


if sys.argv[1] == "labels":
    items = [(k, f["box"], f"{k[:10]} #{i} {f['tags']}", "lime") for k, v in LAB.items() for i, f in enumerate(v["faces"])]
    for s in range(0, len(items), 64):
        crops(items[s:s + 64], f"labels_{s // 64 + 1}")
else:
    tag, thr = sys.argv[2], float(sys.argv[3])
    dets = json.loads((OUT / "results" / f"{tag}.json").read_text())["dets"]
    fps, miss = [], []
    for k, lab in LAB.items():
        hit, fp = match(dets[k], lab, thr)
        fps += [(k, x, f"{k[:12]} {x[4]:.2f}", "red") for x in fp]
        miss += [(k, f["box"], f"{k[:10]} #{i} {f['tags']}", "lime") for i, (f, h) in enumerate(zip(lab["faces"], hit)) if not h]
    for s in range(0, len(fps), 64):
        crops(fps[s:s + 64], f"fp_{tag}_{thr}_{s // 64 + 1}")
    if miss:
        crops(miss, f"miss_{tag}_{thr}")
