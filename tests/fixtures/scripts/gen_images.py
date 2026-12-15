"""Generate derived and synthetic image fixtures (QA-01).

Usage (from tests/fixtures/scripts, after fetch_images.py):
    uv run python gen_images.py

Outputs (all under tests/fixtures/images/):
  logo/    synthetic fictional logos and a red seal (stamp) -- drawn here, CC0 (no trademarks)
  png/     transparent / palette / LA PNGs (synthetic or derived from CC0 photos)
  exif/    JPGs whose pixels are stored rotated with an EXIF Orientation tag (derived from CC0 photos)
  format/  bmp / webp / multi-page tif / CMYK / progressive / grayscale / wrong-extension / broken files
  large/   synthetic over-limit images (>50MP JPEG, 400MP PNG "decompression bomb")
  한글 파일명 copy in portrait/

Deterministic: fixed seeds, Pillow only (HPND licence).
"""
from __future__ import annotations

import math
import random
import struct
import sys
import zlib
from pathlib import Path

from PIL import Image, ImageDraw, ImageFilter, ImageFont

HERE = Path(__file__).resolve().parent
IMG = HERE.parent / "images"
SEED = 20261215
Image.MAX_IMAGE_PIXELS = None  # we create big images on purpose


def font(size: int) -> ImageFont.ImageFont:
    return ImageFont.load_default(size=size)


# ------------------------------------------------------------------ logos & stamp

def fictional_logo(size: int = 1200, bg=(255, 255, 255, 255)) -> Image.Image:
    """Fictional 'ANDOMI TEST CORP' logo: ring + leaf + wordmark. Not any real organisation's mark."""
    im = Image.new("RGBA", (int(size * 1.35), size // 2), bg)
    d = ImageDraw.Draw(im)
    s = size // 2
    cx, cy, r = s // 2, s // 2, int(s * 0.38)
    d.ellipse((cx - r, cy - r, cx + r, cy + r), outline=(0, 94, 160, 255), width=int(s * 0.06))
    # leaf / wave shapes
    d.pieslice((cx - r // 2, cy - r // 2 - 30, cx + r // 2 + 40, cy + r // 2), 200, 340, fill=(0, 158, 96, 255))
    d.polygon([(cx - r // 2, cy + 40), (cx, cy - r // 3), (cx + r // 2, cy + 40)], fill=(0, 94, 160, 255))
    d.text((s + 10, s // 2 - 120), "ANDOMI", fill=(0, 94, 160, 255), font=font(int(s * 0.28)))
    d.text((s + 14, s // 2 + 40), "TEST CORP (fictional)", fill=(90, 90, 90, 255), font=font(int(s * 0.1)))
    return im


def red_seal(size: int = 800, alpha_bg: bool = True) -> Image.Image:
    """Synthetic square+round red seal like a Korean 직인/도장 impression, with ink texture."""
    rng = random.Random(SEED)
    im = Image.new("RGBA", (size, size), (0, 0, 0, 0) if alpha_bg else (255, 255, 255, 255))
    ink = Image.new("L", (size, size), 0)
    d = ImageDraw.Draw(ink)
    m = size // 10
    d.rounded_rectangle((m, m, size - m, size - m), radius=size // 12, outline=255, width=size // 22)
    d.rectangle((m * 2, m * 2, size - m * 2, size - m * 2), outline=255, width=size // 45)
    # stylised "characters": blocky strokes in a 2x2 grid (not real text)
    g = (size - 4 * m) // 2
    for gx in range(2):
        for gy in range(2):
            x0, y0 = 2 * m + gx * g + g // 6, 2 * m + gy * g + g // 6
            w = g * 2 // 3
            d.rectangle((x0, y0, x0 + w, y0 + size // 40), fill=255)
            d.rectangle((x0 + w // 2 - size // 80, y0, x0 + w // 2 + size // 80, y0 + w), fill=255)
            d.rectangle((x0, y0 + w // 2, x0 + w, y0 + w // 2 + size // 40), fill=255)
            if (gx + gy) % 2:
                d.ellipse((x0 + w // 5, y0 + w // 5, x0 + w * 4 // 5, y0 + w * 4 // 5), outline=255, width=size // 50)
    d.text((size // 2 - size // 9, size - m * 2 - size // 40), "SAMPLE", fill=255, font=font(size // 16))
    # ink texture: random dropouts + slight blur
    px = ink.load()
    for _ in range(size * size // 12):
        x, y = rng.randrange(size), rng.randrange(size)
        px[x, y] = int(px[x, y] * rng.uniform(0.2, 0.8))
    ink = ink.filter(ImageFilter.GaussianBlur(1.2)).rotate(-4, resample=Image.BICUBIC)
    red = Image.new("RGBA", (size, size), (205, 25, 35, 255))
    if alpha_bg:
        im = Image.composite(red, im, ink)
        im.putalpha(ink)
    else:
        im = Image.composite(red, im, ink)
    return im


def paper(w: int, h: int) -> Image.Image:
    rng = random.Random(SEED + 1)
    im = Image.new("RGB", (w, h), (247, 245, 238))
    d = ImageDraw.Draw(im)
    for y in range(120, h - 200, 46):
        d.text((90, y), "This is a synthetic document line for stamp testing. 0123456789", fill=(40, 40, 40), font=font(26))
    px = im.load()
    for _ in range(w * h // 40):
        x, y = rng.randrange(w), rng.randrange(h)
        v = rng.randrange(200, 240)
        px[x, y] = (v, v, v - 8)
    return im


def gen_logos(out: Path) -> list[Path]:
    out.mkdir(parents=True, exist_ok=True)
    made = []
    logo = fictional_logo()
    p = out / "logo_01_fictional_on_white.png"; logo.convert("RGB").save(p, optimize=True); made.append(p)
    p = out / "logo_02_fictional_on_white_lowq.jpg"; logo.convert("RGB").save(p, quality=55); made.append(p)
    dark = fictional_logo(bg=(28, 32, 40, 255))
    p = out / "logo_03_fictional_on_dark.png"; dark.convert("RGB").save(p, optimize=True); made.append(p)
    seal = red_seal(alpha_bg=False)
    p = out / "logo_04_red_seal_on_white.png"; seal.convert("RGB").save(p, optimize=True); made.append(p)
    doc = paper(1240, 1754)
    s = red_seal(420, alpha_bg=True)
    doc.paste(s, (760, 1180), s)  # stamp overlapping text, like a scanned 직인
    p = out / "logo_05_red_seal_over_text_scan.jpg"; doc.save(p, quality=82); made.append(p)
    return made


# ------------------------------------------------------------------ PNG variants

def gen_pngs(out: Path) -> list[Path]:
    out.mkdir(parents=True, exist_ok=True)
    made = []
    # 1) RGBA logo with transparent background (input already transparent)
    logo = fictional_logo(bg=(0, 0, 0, 0))
    p = out / "png_01_logo_rgba_transparent.png"; logo.save(p, optimize=True); made.append(p)
    # 2) RGBA red seal (semi-transparent ink edges)
    p = out / "png_02_red_seal_rgba.png"; red_seal(alpha_bg=True).save(p, optimize=True); made.append(p)
    # 3) photo with feathered elliptical alpha (derived from CC0 object photo)
    src = Image.open(IMG / "object" / "object_02_vintage_camera.jpg").convert("RGB")
    src.thumbnail((1600, 1600))
    mask = Image.new("L", src.size, 0)
    w, h = src.size
    ImageDraw.Draw(mask).ellipse((w * 0.12, h * 0.1, w * 0.88, h * 0.9), fill=255)
    mask = mask.filter(ImageFilter.GaussianBlur(40))
    rgba = src.copy(); rgba.putalpha(mask)
    p = out / "png_03_photo_feathered_alpha.png"; rgba.save(p, optimize=True); made.append(p)
    # 4) palette PNG with tRNS transparency (mode P)
    pal = logo.convert("RGBA").resize((600, 300)).quantize(colors=16)
    pal.info["transparency"] = 0
    p = out / "png_04_palette_trns.png"; pal.save(p, transparency=0, optimize=True); made.append(p)
    # 5) grayscale + alpha (LA)
    la = Image.open(IMG / "portrait" / "portrait_05_studio_plain.jpg").convert("L")
    la.thumbnail((1200, 1200))
    a = Image.new("L", la.size, 255)
    ImageDraw.Draw(a).rectangle((0, 0, la.size[0] // 4, la.size[1]), fill=0)  # left quarter fully transparent
    la = Image.merge("LA", (la, a))
    p = out / "png_05_grayscale_alpha_LA.png"; la.save(p, optimize=True); made.append(p)
    # 6) 16-bit grayscale PNG (deep colour)
    deep = Image.open(IMG / "object" / "object_01_chair.jpg").convert("L")
    deep.thumbnail((1000, 1000))
    deep16 = deep.point(lambda v: v * 257, mode="I").convert("I;16")
    p = out / "png_06_grayscale_16bit.png"; deep16.save(p); made.append(p)
    return made


# ------------------------------------------------------------------ EXIF orientation

# Orientation value -> transform applied to the upright image before storing,
# so that a viewer honouring the tag shows it upright again.
STORE_TRANSFORM = {
    2: Image.Transpose.FLIP_LEFT_RIGHT,
    3: Image.Transpose.ROTATE_180,
    4: Image.Transpose.FLIP_TOP_BOTTOM,
    5: Image.Transpose.TRANSPOSE,
    6: Image.Transpose.ROTATE_90,    # stored rotated 90 CCW; tag says rotate 90 CW to view
    7: Image.Transpose.TRANSVERSE,
    8: Image.Transpose.ROTATE_270,
}


def exif_bytes(orientation: int, gps: bool = False) -> bytes:
    ex = Image.Exif()
    ex[0x0112] = orientation
    ex[0x010F] = "AndomiFixture"      # Make
    ex[0x0110] = "SyntheticCam"       # Model
    ex[0x0132] = "2026:01:01 09:00:00"
    if gps:
        # Public landmark (Seoul City Hall plaza), not a personal location.
        gps_ifd = {
            1: "N", 2: (37.0, 33.0, 59.4),
            3: "E", 4: (126.0, 58.0, 40.7),
        }
        ex[0x8825] = gps_ifd
    return ex.tobytes()


def gen_exif(out: Path) -> list[Path]:
    out.mkdir(parents=True, exist_ok=True)
    made = []
    jobs = [
        ("portrait/portrait_04_bw_curly.jpg", 6, False, "exif_01_orient6_portrait.jpg"),
        ("portrait/portrait_09_man_vintage_car.jpg", 8, False, "exif_02_orient8_portrait.jpg"),
        ("group/group_03_iss_exp1_crew.jpg", 3, False, "exif_03_orient3_group.jpg"),
        ("object/object_01_chair.jpg", 2, False, "exif_04_orient2_mirror_object.jpg"),
        ("group/group_01_sts107_crew.jpg", 5, False, "exif_05_orient5_transpose_group.jpg"),
        ("portrait/portrait_02_woman_glasses.jpg", 1, True, "exif_06_orient1_with_gps.jpg"),
        ("group/group_10_school_friends_bw.jpg", 6, True, "exif_07_orient6_gps_group.jpg"),
    ]
    for src, orient, gps, name in jobs:
        im = Image.open(IMG / src)
        im.thumbnail((1600, 1600))
        stored = im.transpose(STORE_TRANSFORM[orient]) if orient in STORE_TRANSFORM else im
        p = out / name
        stored.save(p, quality=90, exif=exif_bytes(orient, gps))
        made.append(p)
    return made


# ------------------------------------------------------------------ formats

def gen_formats(out: Path) -> list[Path]:
    out.mkdir(parents=True, exist_ok=True)
    made = []
    base = Image.open(IMG / "portrait" / "portrait_05_studio_plain.jpg").convert("RGB")
    base.thumbnail((1200, 1200))
    obj = Image.open(IMG / "object" / "object_02_vintage_camera.jpg").convert("RGB")
    obj.thumbnail((1200, 1200))
    p = out / "format_01_portrait.bmp"; base.resize((800, 800)).save(p); made.append(p)
    p = out / "format_02_portrait.webp"; base.save(p, quality=85); made.append(p)
    p = out / "format_03_lossless_alpha.webp"; Image.open(HERE.parent / "images" / "png" / "png_01_logo_rgba_transparent.png").save(p, lossless=True); made.append(p)
    p = out / "format_04_multipage.tif"
    base.save(p, save_all=True, append_images=[obj], compression="tiff_lzw"); made.append(p)
    p = out / "format_05_cmyk.jpg"; obj.convert("CMYK").save(p, quality=90); made.append(p)
    p = out / "format_06_progressive.jpg"; obj.save(p, quality=88, progressive=True); made.append(p)
    p = out / "format_07_grayscale.jpg"; base.convert("L").save(p, quality=88); made.append(p)
    p = out / "format_08_UPPERCASE_EXT.JPG"; base.save(p, quality=88); made.append(p)
    p = out / "format_09_png_named_as.jpg"; obj.save(p, format="PNG"); made.append(p)
    data = (IMG / "object" / "object_05_coffee_cup.jpg").read_bytes()
    p = out / "format_10_truncated.jpg"; p.write_bytes(data[: len(data) // 2]); made.append(p)
    p = out / "format_11_text_named_as.png"; p.write_text("이것은 이미지가 아닙니다. not an image\n", encoding="utf-8"); made.append(p)
    p = out / "format_12_tiny_1x1.png"; Image.new("RGB", (1, 1), (255, 0, 0)).save(p); made.append(p)
    p = out / "format_13_extreme_aspect_8000x200.png"
    Image.linear_gradient("L").resize((8000, 200)).convert("RGB").save(p, optimize=True); made.append(p)
    return made


# ------------------------------------------------------------------ over-limit

def write_png_bomb(path: Path, w: int, h: int) -> None:
    """Stream a w x h 8-bit grayscale PNG of zeros without allocating it (tiny file, huge pixel count)."""
    def chunk(tag: bytes, data: bytes) -> bytes:
        return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)
    comp = zlib.compressobj(9)
    row = b"\x00" * (w + 1)
    parts = []
    for _ in range(h):
        parts.append(comp.compress(row))
    parts.append(comp.flush())
    idat = b"".join(parts)
    with open(path, "wb") as f:
        f.write(b"\x89PNG\r\n\x1a\n")
        f.write(chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 0, 0, 0, 0)))
        f.write(chunk(b"IDAT", idat))
        f.write(chunk(b"IEND", b""))


def gen_overlimit(out: Path) -> list[Path]:
    out.mkdir(parents=True, exist_ok=True)
    made = []
    # 52.2 MP JPEG (8800 x 5930): just over the 50 MP limit; smooth content keeps the file small
    w, h = 8800, 5930
    g = Image.linear_gradient("L").resize((w, h))
    im = Image.merge("RGB", (g, g.transpose(Image.Transpose.ROTATE_180), Image.new("L", (w, h), 128)))
    d = ImageDraw.Draw(im)
    d.text((200, 200), "SYNTHETIC 52.2MP (over 50MP limit)", fill=(255, 255, 255), font=font(220))
    p = out / "large_90_synthetic_52mp_over_limit.jpg"; im.save(p, quality=60); made.append(p)
    # 400 MP PNG, ~0.4 MB on disk: decoder must refuse before allocating
    p = out / "large_91_png_bomb_20000x20000.png"; write_png_bomb(p, 20000, 20000); made.append(p)
    return made


def main() -> int:
    made = []
    made += gen_logos(IMG / "logo")
    made += gen_pngs(IMG / "png")
    made += gen_exif(IMG / "exif")
    made += gen_formats(IMG / "format")
    made += gen_overlimit(IMG / "large")
    p = IMG / "portrait" / "한글 사진 이름 (증명).jpg"
    p.write_bytes((IMG / "portrait" / "portrait_12_astronaut_official.jpg").read_bytes()); made.append(p)
    for m in made:
        try:
            with Image.open(m) as im:
                info = f"{im.format} {im.mode} {im.size[0]}x{im.size[1]} orient={im.getexif().get(0x0112)}"
        except Exception as e:  # noqa: BLE001
            info = f"(unreadable: {type(e).__name__})"
        print(f"{m.relative_to(IMG)!s:<55} {m.stat().st_size:>10}  {info}")
    print(f"\n{len(made)} derived/synthetic images written")
    return 0


if __name__ == "__main__":
    sys.exit(main())
