#!/usr/bin/env python3
"""Summarize a census JSONL (scripts/census/run.sh output) into a markdown table.

Usage: scripts/census/report.py /tmp/7zippy-census > receipt.md

Gate arithmetic per cell:
  ratio_ratio   = us_archive_bytes / 7zz_archive_bytes
  encode_ratio  = us_encode_ms / 7zz_encode_ms   (<1.0 means we are faster)
  decode_ratio  = us_decode_ms / fastest 7zz decode ms (all thread counts)
Failures: any FAIL status row, or cross-check !== ok, puts the cell in the
failing list; the receipt says which.
"""

from __future__ import annotations

import json
import math
import pathlib
import sys
from collections import defaultdict

MB = 1024 * 1024


def human(b: int) -> str:
    if b >= MB:
        return f"{b / MB:,.1f} MB"
    if b >= 1024:
        return f"{b / 1024:,.1f} kB"
    return f"{b:,} B"


def main() -> int:
    path = pathlib.Path(sys.argv[1] if len(sys.argv) > 1 else "/tmp/7zippy-census/census.jsonl")
    rows = [json.loads(x) for x in path.read_text().splitlines() if x.strip()]

    env = {}
    envpath = path.parent / "env.json"
    if envpath.exists():
        env = json.loads(envpath.read_text())

    cells: dict[str, dict] = defaultdict(dict)
    enc_scal: dict[int, dict[str, dict]] = defaultdict(dict)
    dec_scal: dict[int, dict[str, dict]] = defaultdict(dict)
    failures: list[str] = []
    for r in rows:
        mem = r["corpus"]
        kind = r.get("kind")
        if kind and "_threadscal_" in kind:
            if r.get("status") != "ok":
                failures.append(f"{mem} {kind} returned status={r.get('status')}")
                continue
            engine = "us" if kind.endswith("_us") else "7zz"
            target = enc_scal if kind.startswith("encode_") else dec_scal
            target[r.get("thread", 0)][engine] = r
            continue
        c = cells[mem]
        if r.get("status") != "ok":
            failures.append(f"{mem} {kind} returned status={r.get('status')}")
            continue
        m = {
            "encode_7zz": "c7",
            "encode_us": "cu",
            "decode_7zz": "d7",
            "decode_us": "du",
            "bytes_in": "bytes_in",
        }
        if kind in ("encode_7zz", "encode_us", "decode_us"):
            c[m[kind]] = r
            c["bytes_in"] = r.get("bytes_in", 0) or c.get("bytes_in", 0)
            lead = r.get("bytes_in")
            if lead:
                c["bytes_in"] = lead
        if kind == "decode_7zz":
            d7 = c.setdefault("d7", {})
            d7[r.get("thread", 1)] = r
        if kind.startswith("cross_"):
            if r["status"] != "ok":
                failures.append(f"{mem} cross-check {kind} FAILED")
    # Thread-only members (the fan-out cell) have no per-member cells; keep
    # them out of the main table (their story lives in the scaling section).
    bundle_mems = {
        mem for mem, c in cells.items()
        if mem.startswith("fanout/")
    }
    for mem in bundle_mems:
        cells.pop(mem, None)
    for mem, c in cells.items():
        c["ok"] = all(
            k in c for k in ("c7", "cu", "du", "d7")
        )

    lines = []
    lines.append("| member | bytes | ratio us/7zz | encode us/7zz | decode us/best-7zz |")
    lines.append("|---|---:|---:|---:|---:|")
    ratios_r, ratios_e, ratios_d = [], [], []
    for mem in sorted(cells):
        c = cells[mem]
        if not c["ok"]:
            lines.append(f"| {mem} | - | MISSING | MISSING | MISSING |")
            continue
        b_in = c.get("bytes_in", 0)
        s7 = c["c7"].get("bytes_out") or 0
        su = c["cu"].get("bytes_out") or 0
        rr = (su / s7) if s7 else float("nan")
        er = c["cu"]["ns"] / c["c7"]["ns"] if c["c7"].get("ns") else float("nan")
        d7best = min(v.get("ns", v.get("ms", 0)) for v in c["d7"].values())
        dr = c["du"]["ns"] / d7best if d7best else float("nan")
        ratios_r.append(rr)
        ratios_e.append(er)
        ratios_d.append(dr)
        lines.append(
            f"| {mem} | {human(b_in)} | {rr:.3f} | {er:.2f} | {dr:.2f} |"
        )

    def geo(vals):
        if not vals:
            return float("nan")
        return math.exp(sum(math.log(v) for v in vals) / len(vals))

    n = len([c for c in cells.values() if c["ok"]])
    lines.append("")
    lines.append(f"**Geomeans over {n} OK cells:**")
    lines.append("")
    lines.append(f"- archive size (ours/7zz): {geo(ratios_r):.3f}")
    lines.append(f"- encode wall (ours/7zz): {geo(ratios_e):.2f}")
    lines.append(f"- decode wall (ours/best 7zz): {geo(ratios_d):.2f}")
    lines.append("")

    if env:
        lines.append(f"_env: commit {env.get('commit', '?')[:12]}, {env.get('cpu', '?')}, "
                     f"{env.get('cores', '?')} cores, {env.get('arch', '?')}, "
                     f"7zz {env.get('7zz', '?').strip()}, dict {env.get('dict')}, "
                     f"levels {env.get('levels')}, {env.get('date')}_")
        lines.append("")

    if failures:
        lines.append(f"**Failures ({len(failures)}):**")
        lines.append("")
        for f in failures[:25]:
            lines.append(f"- {f}")
        if len(failures) > 25:
            lines.append(f"- … and {len(failures) - 25} more")
        lines.append("")

    thread_sets = [t for t in sorted(enc_scal) if enc_scal[t].get("7zz") and enc_scal[t].get("us")]
    if len(thread_sets) >= 2:
        lines.append("**Thread-scaling (multi-file fan-out cell):**")
        lines.append("")
        lines.append("| CPU count | encode 7zz (ms) | encode us (ms) | us/7zz |")
        lines.append("|---:|---:|---:|---:|")
        for t in thread_sets:
            m7 = enc_scal[t]["7zz"]["ns"] / 1e6
            mu = enc_scal[t]["us"]["ns"] / 1e6
            lines.append(f"| {t} | {m7:,.0f} | {mu:,.0f} | {mu / m7:.2f} |")
        full = thread_sets[-1]
        if full in dec_scal and dec_scal[full].get("7zz") and dec_scal[full].get("us"):
            m7 = dec_scal[full]["7zz"]["ns"] / 1e6
            mu = dec_scal[full]["us"]["ns"] / 1e6
            in_b = enc_scal[full]["7zz"].get("bytes_in") or 0
            arc_b = enc_scal[full]["7zz"].get("bytes_out") or 0
            lines.append("")
            lines.append(
                f"- decode (max {full} CPUs): 7zz {m7:,.0f} ms vs us {mu:,.0f} ms "
                f"({mu / m7:.2f}x); bundle: {in_b / MB:,.1f} MB in, {arc_b / MB:,.1f} MB 7zz archive"
            )
        lines.append("")

    print("\n".join(lines))
    return 0


if __name__ == "__main__":
    sys.exit(main())
