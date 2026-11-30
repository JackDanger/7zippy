#!/usr/bin/env python3
"""Stage the canonical squishy corpus.

Downloads the core squishy members (the 19 `corpus/*` files of the pinned
MANIFEST.json) into /tmp/7zippy-corpora/squishy/ and verifies every file
against `size_bytes` + `sha256`. Existing, correct files are skipped, so the
stager is idempotent and safe to re-run before any census.

Usage:
    python3 scripts/../corpora/stage_squishy.py            # stage all
    python3 corpora/stage_squishy.py --list                # print inventory
"""

import argparse
import hashlib
import json
import pathlib
import sys
import urllib.request

HERE = pathlib.Path(__file__).resolve().parent
MANIFEST = HERE / "squishy" / "MANIFEST.json"
DEFAULT_OUT = pathlib.Path("/tmp/7zippy-corpora/squishy")

TWOGB = 5  # download chunk size for progress display


def sha256_of(path: pathlib.Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as fh:
        for chunk in iter(lambda: fh.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--out", default=str(DEFAULT_OUT))
    ap.add_argument("--list", action="store_true")
    args = ap.parse_args()

    manifest = json.loads(MANIFEST.read_text())
    files = manifest["files"]

    if args.list:
        for f in files:
            print(f"{f['name']:24s} {f['size_bytes']:>13,d}  {f['sha256'][:16]}…")
        return 0

    out = pathlib.Path(args.out)
    out.mkdir(parents=True, exist_ok=True)

    ok = miss = wrong = 0
    failures = []
    for f in files:
        dest = out / f["name"]
        expected = f["sha256"]
        if dest.exists() and dest.stat().st_size == f["size_bytes"]:
            got = sha256_of(dest)
            if got == expected:
                ok += 1
                print(f"  [skip] {f['name']:24s} verified")
                continue
            wrong += 1
            print(f"  [refetch] {f['name']:22s} sha mismatch (got {got[:12]}…)")
        else:
            miss += 1
            if dest.exists():
                wrong -= 1  # counted as wrong; will redownload
            print(
                f"  [fetch] {f['name']:24s} {f['size_bytes'] / 1_048_576:9.1f} MB  "
                f"{f['url']}"
            )

        tmp = dest.with_suffix(dest.suffix + ".part")
        try:
            with urllib.request.urlopen(f["url"], timeout=300) as resp:
                with tmp.open("wb") as fh:
                    while True:
                        chunk = resp.read(1 << 20)
                        if not chunk:
                            break
                        fh.write(chunk)
        except Exception as exc:  # noqa: BLE001 - report and continue staging
            failures.append(f"{f['name']}: download failed: {exc}")
            tmp.unlink(missing_ok=True)
            continue

        if tmp.stat().st_size != f["size_bytes"]:
            failures.append(
                f"{f['name']}: size {tmp.stat().st_size} != {f['size_bytes']}"
            )
            tmp.unlink(missing_ok=True)
            continue
        if sha256_of(tmp) != expected:
            failures.append(f"{f['name']}: sha256 mismatch after download")
            tmp.unlink(missing_ok=True)
            continue
        tmp.rename(dest)
        print(f"    staged {dest}")

    if failures:
        print("\nFAILED:", file=sys.stderr)
        for line in failures:
            print(f"  {line}", file=sys.stderr)
        return 1

    print(f"\nstaged: {ok} verified, {miss} fetched, {wrong} replaced")
    return 0


if __name__ == "__main__":
    sys.exit(main())
