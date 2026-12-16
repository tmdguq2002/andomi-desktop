"""DS-A2 tests: required logos, sizes, ICO structure, determinism, source immutability, small-size legibility."""

import io
import re
import struct

import numpy as np
import pytest
import yaml
from PIL import Image

import build_icons as bi
import build_sprites as bs

SOURCE = bs.REPO_ROOT / "assets" / "source" / "andomi_original.ai"
MANIFEST = bs.REPO_ROOT / "packaging" / "msix" / "AppxManifest.local-test.xml.tmpl"
DARK, LIGHT = (32, 32, 32), (243, 243, 243)


@pytest.fixture(scope="module")
def built(tmp_path_factory):
    root = tmp_path_factory.mktemp("icons")
    before = bs.sha256_file(SOURCE)
    names = bi.build(root, log=lambda *_: None)
    return root, names, before, bs.sha256_file(SOURCE)


@pytest.fixture(scope="module")
def art():
    cfg = yaml.safe_load(bs.DEFAULT_POSES.read_text(encoding="utf-8"))
    return bi.HeadArt(bi.head_paths(bs.load_source(SOURCE, cfg["sourceSha256"]), cfg["page"]))


def test_source_unchanged(built):
    cfg = yaml.safe_load(bs.DEFAULT_POSES.read_text(encoding="utf-8"))
    assert built[2] == built[3] == cfg["sourceSha256"]


def test_hash_mismatch_writes_nothing(tmp_path):
    cfg = yaml.safe_load(bs.DEFAULT_POSES.read_text(encoding="utf-8"))
    cfg["sourceSha256"] = "0" * 64
    (tmp_path / "poses.yaml").write_text(yaml.safe_dump(cfg), encoding="utf-8")
    with pytest.raises(bs.SourceHashMismatch):
        bi.build(tmp_path / "out", tmp_path / "poses.yaml", log=lambda *_: None)
    assert not (tmp_path / "out").exists()


def test_second_build_and_files_on_disk_are_identical(built):
    root = built[0]
    assert bi.check(root) == [], "two builds differ"
    assert bi.check(bs.REPO_ROOT) == [], "files in the repository are stale"


def test_every_logo_in_the_manifest_exists_in_all_scales(built):
    refs = set(re.findall(r"Assets\\(\w+)\.png", MANIFEST.read_text(encoding="utf-8")))
    assert refs == set(bi.LOGOS)
    for name in refs:
        w, h = bi.LOGOS[name][0]
        files = {s: built[0] / bi.MSIX_DIR / f"{name}.scale-{s}.png" for s in bi.SCALES}
        assert (built[0] / bi.MSIX_DIR / f"{name}.png").read_bytes() == files[100].read_bytes()
        for s, f in files.items():
            im = Image.open(f)
            assert im.mode == "RGBA" and im.size == (int(w * s / 100 + 0.5), int(h * s / 100 + 0.5))


def test_target_sizes(built):
    for n in bi.TARGET_SIZES:
        for form in ("", "_altform-unplated", "_altform-lightunplated"):
            im = Image.open(built[0] / bi.MSIX_DIR / f"Square44x44Logo.targetsize-{n}{form}.png")
            assert im.mode == "RGBA" and im.size == (n, n)


@pytest.mark.parametrize("name, sizes", [("icon.ico", bi.APP_ICO_SIZES), ("tray.ico", bi.TRAY_ICO_SIZES)])
def test_ico(built, art, name, sizes):
    data = (built[0] / bi.ICON_DIR / name).read_bytes()
    assert {16, 20, 24, 32} <= set(sizes) and sizes[0] == 32
    assert struct.unpack("<HHH", data[:6]) == (0, 1, len(sizes))
    end = 6 + 16 * len(sizes)
    for k, n in enumerate(sizes):
        w, h, _, _, planes, bpp, length, offset = struct.unpack("<BBBBHHII", data[6 + 16 * k : 22 + 16 * k])
        assert (w, h, planes, bpp, offset) == (n % 256, n % 256, 1, 32, end)
        assert (data[offset : offset + 4] == b"\x89PNG") == (n == 256)
        end += length
    assert end == len(data)
    ico = Image.open(io.BytesIO(data)).ico
    for n in sizes:
        assert (np.asarray(ico.getimage((n, n)).convert("RGBA")) == art.render(n, True)).all()


def test_head_matches_the_source_render(art):
    """The replayed vector paths look like the real page above the chin (guards order, fills and shade)."""
    size = 432
    head = art.render(size, False).astype(int)
    k = size / max(art.x1 - art.x0, art.y1 - art.y0)
    x0, y0 = (art.x0 + art.x1) / 2 - size / 2 / k, (art.y0 + art.y1) / 2 - size / 2 / k
    page = bs.Renderer(SOURCE.read_bytes(), 0)
    ref, (ox, oy) = page.render_rgba([bi.LAYER], k * 4, (x0, y0, x0 + size / k, y0 + size / k))
    ref = np.asarray(Image.fromarray(bs.unpremultiply(ref)).resize((size, size), Image.Resampling.BOX)).astype(int)
    rows = int((bi.CHIN_Y - y0) * k)
    a, b = head[:rows], ref[:rows]
    diff = np.abs(a * (a[..., 3:] > 0) - b * (b[..., 3:] > 0)).max(axis=-1)
    inside = (a[..., 3] == 255) & (b[..., 3] == 255)
    assert inside.mean() > 0.6
    # quarter-pixel registration differences only show along edges
    assert np.median(diff[inside]) == 0 and (diff[inside] > 24).mean() < 0.03


def _over(rgba, bg):
    a = rgba[..., 3:] / 255
    return rgba[..., :3] * a + np.array(bg) * (1 - a)


def _luminance(rgb):
    c = np.asarray(rgb, float) / 255
    c = np.where(c <= 0.04045, c / 12.92, ((c + 0.055) / 1.055) ** 2.4)
    return c @ [0.2126, 0.7152, 0.0722]


def _contrast(a, b):
    hi, lo = np.maximum(a, b), np.minimum(a, b)
    return (hi + 0.05) / (lo + 0.05)


@pytest.mark.parametrize("n", [16, 20, 24, 32])
@pytest.mark.parametrize("bg, rim", [(DARK, True), (LIGHT, True), (LIGHT, False)])
def test_small_sizes_keep_the_features(art, n, bg, rim):
    img = _over(art.render(n, rim), bg)

    def count(colour, tol=70):
        return int((np.abs(img - np.array(colour)).max(axis=-1) < tol).sum())

    # horns, band and hood colours all survive
    assert count((224, 143, 36)) >= 4 and count((94, 43, 128), 45) >= 3 and count((255, 204, 0)) >= 2
    assert count((46, 54, 143), 45) >= n
    # two separate eyes: dark pixels on both sides, a light gap on the axis
    top, bottom = bi.HINTS[n]["eye"][2:]
    eyes = _luminance(img[top:bottom])
    half = n // 2
    assert (eyes[:, half - 4 : half] < 0.1).sum() >= 3 and (eyes[:, half : half + 4] < 0.1).sum() >= 3
    # contrast, not absolute brightness: the shade under the horn band reaches the first eye row at 32 px
    assert _contrast(eyes[:, half - 1 : half + 1], 0.1).min() >= 4.5
    # the outermost visible pixel of each row across the hood stands out from the taskbar
    lum, back = _luminance(img), _luminance(bg)
    for row in range(n // 2 - 1, n - n // 4):
        assert _contrast(lum[row, : n // 4], back).max() >= 3
        assert _contrast(lum[row, -(n // 4) :], back).max() >= 3
