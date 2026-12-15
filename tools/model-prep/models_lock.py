"""Fetch and verify model files listed in models/models.lock.json (stdlib only).

Usage (repo root = two levels up from this file):
    uv run python -I tools/model-prep/models_lock.py verify          # check sha256/size of every entry
    uv run python -I tools/model-prep/models_lock.py fetch [ID ...]  # download missing "download" entries, then verify

Entries with source.type == "converted" are rebuilt with convert_blazeface.py from
their source entry; this script only verifies them.
Exit code is non-zero if any file is missing or does not match.
"""

import hashlib
import json
import sys
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
LOCK = ROOT / "models" / "models.lock.json"


def sha256(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def entries(lock: dict):
    for m in lock["models"]:
        yield m["id"], m
    for i, lf in enumerate(lock.get("licenseFiles", [])):
        yield f"license[{i}]", lf


def check(label: str, e: dict) -> bool:
    p = ROOT / e["path"]
    if not p.is_file():
        print(f"MISSING  {label:32s} {e['path']}")
        return False
    size, digest = p.stat().st_size, sha256(p)
    ok = digest == e["sha256"] and size == e["size"]
    print(f"{'OK      ' if ok else 'MISMATCH'} {label:32s} {digest} {size:>11d} {e['path']}")
    if not ok:
        print(f"         expected                         {e['sha256']} {e['size']:>11d}")
    return ok


def fetch(e: dict) -> None:
    src = e.get("source", {})
    if src.get("type") != "download":
        return
    p = ROOT / e["path"]
    if p.is_file() and sha256(p) == e["sha256"]:
        return
    p.parent.mkdir(parents=True, exist_ok=True)
    tmp = p.with_suffix(p.suffix + ".part")
    print(f"download {src['url']}")
    with urllib.request.urlopen(src["url"]) as r, tmp.open("wb") as f:
        while chunk := r.read(1 << 20):
            f.write(chunk)
    if sha256(tmp) != e["sha256"]:
        tmp.unlink()
        raise SystemExit(f"sha256 mismatch after download: {e['path']}")
    tmp.replace(p)


def main() -> None:
    cmd = sys.argv[1] if len(sys.argv) > 1 else "verify"
    lock = json.loads(LOCK.read_text(encoding="utf-8"))
    if cmd == "fetch":
        want = set(sys.argv[2:])
        for m in lock["models"]:
            if not want or m["id"] in want:
                fetch(m)
    elif cmd != "verify":
        raise SystemExit(__doc__)
    results = [check(label, e) for label, e in entries(lock)]
    print(f"{sum(results)}/{len(results)} files match models.lock.json")
    sys.exit(0 if all(results) else 1)


if __name__ == "__main__":
    main()
