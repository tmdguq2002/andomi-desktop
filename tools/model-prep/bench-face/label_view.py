"""라벨링용 보기: 원본 픽셀 좌표 눈금을 입힌 그림. 모델 출력은 그리지 않는다.

사용: python label_view.py <이미지 접두사> [x0 y0 x1 y1] [눈금 간격]
"""
import sys

from PIL import ImageDraw, ImageFont

from common import OUT, find, load


def view(im, box, step, width=1500):
    s = min(width / (box[2] - box[0]), width / (box[3] - box[1]))
    v = im.crop(box).resize((round((box[2] - box[0]) * s), round((box[3] - box[1]) * s)))
    d = ImageDraw.Draw(v, "RGBA")
    font = ImageFont.load_default(15)
    for a in (0, 1):
        for t in range(-(-box[a] // step) * step, box[a + 2], step):
            q = (t - box[a]) * s
            d.line([(q, 0), (q, v.height)] if a == 0 else [(0, q), (v.width, q)], fill=(255, 255, 0, 110))
            xy = (q + 2, 0) if a == 0 else (0, q + 1)
            d.rectangle(d.textbbox(xy, str(t), font=font), fill=(0, 0, 0, 200))
            d.text(xy, str(t), fill="yellow", font=font)
    return v


if __name__ == "__main__":
    im = load(find(sys.argv[1]))
    n = [int(x) for x in sys.argv[2:]]
    box = n[:4] if len(n) >= 4 else [0, 0, *im.size]
    step = n[4] if len(n) == 5 else max(50, round(max(box[2] - box[0], box[3] - box[1]) / 15 / 50) * 50)
    name = OUT / "view" / f"{sys.argv[1]}_{'_'.join(map(str, box))}.jpg"
    view(im, box, step).save(name, quality=88)
    print(name)
