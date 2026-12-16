"""DS-A1 tests: source hash verification, source immutability, determinism, basic sprite sanity."""

import hashlib
import json
from pathlib import Path

import numpy as np
import pytest
import yaml
from PIL import Image

import build_sprites as bs

SOURCE = bs.REPO_ROOT / "assets" / "source" / "andomi_original.ai"


def _sha(p: Path) -> str:
    return hashlib.sha256(p.read_bytes()).hexdigest()


def _tree(d: Path) -> dict[str, bytes]:
    return {p.name: p.read_bytes() for p in sorted(d.iterdir())}


@pytest.fixture(scope="module")
def two_builds(tmp_path_factory):
    before = _sha(SOURCE)
    a = tmp_path_factory.mktemp("a")
    b = tmp_path_factory.mktemp("b")
    m = bs.build(bs.DEFAULT_POSES, a / "sprites", a / "contact-sheet.png", log=lambda *_: None)
    bs.build(bs.DEFAULT_POSES, b / "sprites", b / "contact-sheet.png", log=lambda *_: None)
    after = _sha(SOURCE)
    return a, b, m, before, after


def test_hash_matches_poses_yaml():
    cfg = yaml.safe_load(bs.DEFAULT_POSES.read_text(encoding="utf-8"))
    assert _sha(SOURCE) == cfg["sourceSha256"]


def test_hash_mismatch_aborts(tmp_path):
    cfg = yaml.safe_load(bs.DEFAULT_POSES.read_text(encoding="utf-8"))
    cfg["sourceSha256"] = "0" * 64
    bad = tmp_path / "poses.yaml"
    bad.write_text(yaml.safe_dump(cfg), encoding="utf-8")
    with pytest.raises(bs.SourceHashMismatch):
        bs.build(bad, tmp_path / "out", None, log=lambda *_: None)
    assert not (tmp_path / "out").exists(), "nothing may be written when the source hash is wrong"


def test_source_unchanged(two_builds):
    _, _, _, before, after = two_builds
    assert before == after == "b85a6ef4293d6d65a04bd6996b3ac940bc9cd85cc8763d49825e238473b6e9e4"


def test_deterministic_bytes(two_builds):
    a, b, _, _, _ = two_builds
    ta, tb = _tree(a / "sprites"), _tree(b / "sprites")
    assert ta.keys() == tb.keys()
    assert [n for n in ta if ta[n] != tb[n]] == []
    assert (a / "contact-sheet.png").read_bytes() == (b / "contact-sheet.png").read_bytes()


def test_committed_output_is_reproducible(two_builds):
    """CI-style check (§6.2-11): committed sprites equal a fresh build."""
    a, _, _, _, _ = two_builds
    assert bs.compare_dirs(a / "sprites", bs.DEFAULT_OUT) == []
    assert (a / "contact-sheet.png").read_bytes() == bs.DEFAULT_SHEET.read_bytes()


def test_manifest_and_sprites(two_builds):
    a, _, m, _, _ = two_builds
    ids = [p["id"] for p in m["poses"]]
    assert 10 <= len(ids) <= 13
    for need in ["main-run", "main-run-noshadow", "info-bust", "turn-front", "turn-left", "turn-left-flipR",
                 "turn-back34", "turn-back", "app-celebrate", "app-helmet", "app-goggles", "app-soccer"]:
        assert need in ids
    on_disk = json.loads((a / "sprites" / "sprites.json").read_text(encoding="utf-8"))
    assert on_disk["source"]["sha256"] == _sha(SOURCE)
    for p in m["poses"]:
        frame = p["frames"][0]
        assert [i["scale"] for i in frame["images"]] == [1.0, 1.5, 2.0, 3.0]
        for im in frame["images"]:
            arr = np.asarray(Image.open(a / "sprites" / im["file"]))
            assert arr.shape == (im["height"], im["width"], 4)
            pad = round(4 * im["scale"])
            # uniform transparent padding, content touches the inner edge on every side
            assert arr[:pad, :, 3].max() == 0 and arr[-pad:, :, 3].max() == 0
            assert arr[:, :pad, 3].max() == 0 and arr[:, -pad:, 3].max() == 0
            assert arr[pad, :, 3].max() > 0 and arr[-pad - 1, :, 3].max() > 0
            assert arr[:, pad, 3].max() > 0 and arr[:, -pad - 1, 3].max() > 0
            assert (arr[..., :3][arr[..., 3] == 0] == 0).all()
            assert 0 <= im["anchor"]["x"] <= im["width"] and im["anchor"]["y"] == im["height"] - pad
        hm = bs.decode_hit_mask(frame["hitMask"])
        one = np.asarray(Image.open(a / "sprites" / frame["images"][0]["file"]))
        assert hm.shape == (-(-one.shape[0] // 2), -(-one.shape[1] // 2))
        assert hm.sum() == frame["hitMask"]["opaqueCells"] > 0


def test_flip_is_mirror(two_builds):
    a, _, _, _, _ = two_builds
    for s in ["1x", "1.5x", "2x", "3x"]:
        x = np.asarray(Image.open(a / "sprites" / f"turn-left@{s}.png"))
        y = np.asarray(Image.open(a / "sprites" / f"turn-left-flipR@{s}.png"))
        assert (x[:, ::-1] == y).all()


def _pose(m, pid):
    return next(p for p in m["poses"] if p["id"] == pid)


def test_goggles_anchor_is_under_the_head(two_builds):
    """QA-R1 M2: the auto rule picked the splash tip (x=38.5 at 1x); the hood centre is at about 46."""
    _, _, m, _, _ = two_builds
    cfg = yaml.safe_load(bs.DEFAULT_POSES.read_text(encoding="utf-8"))
    assert next(p for p in cfg["poses"] if p["id"] == "app-goggles")["anchor"] == [353.70, 680.20]
    for im in _pose(m, "app-goggles")["frames"][0]["images"]:
        assert abs(im["anchor"]["x"] / im["scale"] - 46.0) < 0.5


def _build_with(tmp_path, pid, **changes):
    cfg = yaml.safe_load(bs.DEFAULT_POSES.read_text(encoding="utf-8"))
    cfg["poses"] = [{**p, **changes} for p in cfg["poses"] if p["id"] == pid]
    poses = tmp_path / "poses.yaml"
    poses.write_text(yaml.safe_dump(cfg), encoding="utf-8")
    return bs.build(poses, tmp_path / "out", None, log=lambda *_: None)


def test_manual_anchor_changes_only_the_anchor_and_mirrors(tmp_path, two_builds):
    a, _, auto, _, _ = two_builds
    an = bs.analyse(bs.Renderer(SOURCE.read_bytes(), 0), ["INFO"], 4, 2)
    cfg = yaml.safe_load(bs.DEFAULT_POSES.read_text(encoding="utf-8"))
    pose = next(p for p in cfg["poses"] if p["id"] == "turn-left")
    (c,) = bs.select_components(pose, an, 5000)
    x0, y0, _, _ = an.boxes_pt[c]
    scale = _pose(auto, "turn-left")["pxPerPt"]
    m = _build_with(
        tmp_path, "turn-left", matchScale=None, anchor=[float(x0) + 10, float(y0) + 20], targetHeight=120
    )
    for pid in ("turn-left", "turn-left-flipR"):
        for im, ref in zip(_pose(m, pid)["frames"][0]["images"], _pose(auto, pid)["frames"][0]["images"]):
            assert im["sha256"] == ref["sha256"]
            s = im["scale"]
            x = im["anchor"]["x"] if pid == "turn-left" else im["width"] - im["anchor"]["x"]
            # 4 px padding, plus up to 1 pt/4 analysis rounding and 1 px trim rounding
            assert abs(x - (4 + 10 * scale) * s) <= 1 + scale * s / 4
            assert abs(im["anchor"]["y"] - (4 + 20 * scale) * s) <= 2 + scale * s / 4


@pytest.mark.parametrize("bad", ["feet", [1], [1, "2"], [0, 0], None])
def test_invalid_anchor_aborts(tmp_path, bad):
    with pytest.raises(bs.PipelineError, match="anchor"):
        _build_with(tmp_path, "info-bust", anchor=bad)
