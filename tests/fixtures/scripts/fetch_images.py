"""Download photo fixtures listed in image_sources.json (Wikimedia Commons, CC0/Public domain only).

Usage (from tests/fixtures/scripts):
    uv run python fetch_images.py            # download missing files, verify sha256
    uv run python fetch_images.py --relock   # re-download and rewrite images.lock.json

- "thumb1920": Commons 1920px-wide thumbnail (same license as the original). Smaller originals are used as-is.
- "original": full-size original, verified against the Commons sha1.
- Downloaded files are treated as data only (decoded by nobody here; no scripts executed).
"""
from __future__ import annotations

import hashlib
import json
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path

HERE = Path(__file__).resolve().parent
IMAGES = HERE.parent / "images"
SOURCES = HERE / "image_sources.json"
LOCK = HERE / "images.lock.json"
UA = "andomi-fixtures/0.1 (test fixture collection)"
THUMB_W = 1920


def thumb_url(original_url: str, width: int) -> str:
    # https://upload.wikimedia.org/wikipedia/commons/a/ab/Name.jpg
    # -> https://upload.wikimedia.org/wikipedia/commons/thumb/a/ab/Name.jpg/1920px-Name.jpg
    prefix, rest = original_url.split("/wikipedia/commons/", 1)
    name = rest.rsplit("/", 1)[1]
    return f"{prefix}/wikipedia/commons/thumb/{rest}/{width}px-{name}"


def fetch(url: str) -> bytes:
    for attempt in range(8):
        try:
            req = urllib.request.Request(url, headers={"User-Agent": UA})
            with urllib.request.urlopen(req, timeout=180) as r:
                return r.read()
        except urllib.error.HTTPError as e:
            if e.code in (429, 500, 502, 503, 504):
                time.sleep(10 * (attempt + 1))
                continue
            raise
    raise RuntimeError(f"giving up: {url}")


def main() -> int:
    relock = "--relock" in sys.argv
    sources = json.loads(SOURCES.read_text(encoding="utf-8"))
    lock = {} if relock or not LOCK.exists() else json.loads(LOCK.read_text(encoding="utf-8"))
    ok = fail = 0
    for s in sources:
        dest = IMAGES / s["file"]
        dest.parent.mkdir(parents=True, exist_ok=True)
        if dest.exists() and not relock:
            digest = hashlib.sha256(dest.read_bytes()).hexdigest()
            if lock.get(s["file"], {}).get("sha256") == digest:
                ok += 1
                continue
        use_original = s["download"] == "original" or s["original_size"][0] <= THUMB_W
        url = s["original_url"] if use_original else thumb_url(s["original_url"], THUMB_W)
        data = fetch(url)
        if use_original and hashlib.sha1(data).hexdigest() != s["original_sha1"]:
            print(f"SHA1 MISMATCH {s['file']}", file=sys.stderr)
            fail += 1
            continue
        digest = hashlib.sha256(data).hexdigest()
        if not relock and s["file"] in lock and lock[s["file"]]["sha256"] != digest:
            print(f"SHA256 MISMATCH {s['file']} (Commons may have re-rendered the thumbnail; use --relock)", file=sys.stderr)
            fail += 1
            continue
        dest.write_bytes(data)
        lock[s["file"]] = {"url": url, "sha256": digest, "bytes": len(data)}
        print(f"downloaded {s['file']} ({len(data)//1024} KB)")
        ok += 1
        time.sleep(1.5)
    LOCK.write_text(json.dumps(lock, ensure_ascii=False, indent=1, sort_keys=True) + "\n", encoding="utf-8")
    print(f"images: {ok} ok, {fail} failed")
    return 1 if fail else 0


if __name__ == "__main__":
    sys.exit(main())
