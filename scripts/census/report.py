#!/usr/bin/env python3
"""Summarize a census JSONL (scripts/census/run.sh output) into a markdown table.

Usage: scripts/census/report.py /tmp/7zippy-census > receipt.md

Gate arithmetic per cell:
  ratio_ratio   = us_archive_bytes / 7zz_archive_bytes
  encode_ratio  = us_encode_ms / 7zz_encode_ms   (<1.0 means we are faster)
  decode_ratio  = us_decode_ms / fastest 7zz decode ms (all thread counts)
Failures: any FAIL status row, or cross-check !== ok, puts the cell in the
failing list; the receipt says which.

Codec-breadth extension (v19): rows whose kind is
  encode_<codec>_us / encode_<codec>_7zz, decode_<codec>_*,
  x_<codec>_*            (extract-to-disk walls, ADVERSARIAL_REVIEW F2)
  cross_<codec>_*        (per-method verified round-trips, F3)
route into their own per-lane sections instead of the legacy table; the
legacy table and its geomeans are untouched. Rows for large-member tier
members (corpus prefixed large/, F8/F25) leave the main table and render
in their own section, off the same recipes. x_us / x_7zz (the LZMA2 lane's
extract walls) render a small section of their own.

Chain extension (v20): chain_arm / chain_bcj / chain_delta writer lanes
(#71) ride the same codec-lane sections; the chain thread-scaling cell
(CENSUS_CHAIN_MULTI) emits kinds with a chain_ lane infix and a
_threadscal_ marker (encode_chain_arm_threadscal_7zz …), keyed per lane
and rendered after the LZMA2 fan-out curve; its cross rows reuse the
legacy cross kinds on corpus chain/<lane>, which the main table drops.
"""

from __future__ import annotations

import json
import math
import pathlib
import re
import sys
from collections import defaultdict

MB = 1024 * 1024

# The codec lane ids (mirrors scripts/census/run.sh's lane table).
CODEC_KIND = re.compile(r"^(encode|decode|x)_([a-z0-9_]+?)_(us|7zz)$")
CROSS_KIND = re.compile(r"^cross_([a-z0-9_]+?)_(us_reads_7zz|7zz_reads_us)$")
# Chain thread-scaling rows (CENSUS_CHAIN_MULTI): the lane infix rides the
# kind so the LZMA2 fan-out curves stay keyed on thread alone.
CHAIN_SCAL_KIND = re.compile(r"^(encode|decode)_(chain_[a-z0-9_]+?)_threadscal_(us|7zz)$")
CODEC_ORDER = [
    "lzma", "ppmd", "bzip2", "deflate", "deflate64",
    "delta", "bcj_x86", "aes_lzma2",
    "chain_arm", "chain_bcj", "chain_delta",
]

def human(b: int) -> str:
    if b >= MB:
        return f"{b / MB:,.1f} MB"
    if b >= 1024:
        return f"{b / 1024:,.1f} kB"
    return f"{b:,} B"


def ratio_or_dash(a: dict, b: dict) -> float | str:
    """us/7zz wall ratio from two ns rows, or '-' when either side is absent."""
    if not a or not b or not b.get("ns"):
        return "-"
    return a["ns"] / b["ns"]


def fmt(v) -> str:
    return f"{v:.3f}" if isinstance(v, float) else str(v)


class CodecCell:
    """One codec lane's per-member row set."""

    def __init__(self) -> None:
        self.enc_us: dict = {}
        self.enc_7zz: dict = {}
        self.dec_us: dict = {}
        self.dec_7zz: dict = {}
        self.x_us: dict = {}
        self.x_7zz: dict = {}
        self.cross_7zz_reads_us: dict = {}
        self.cross_us_reads_7zz: dict = {}


def main() -> int:
    args = sys.argv[1:]
    env_override: str | None = None
    while "--env" in args:
        i = args.index("--env")
        env_override = args[i + 1]
        del args[i : i + 2]
    path = pathlib.Path(args[0] if args else "/tmp/7zippy-census/census.jsonl")
    rows = [json.loads(x) for x in path.read_text().splitlines() if x.strip()]

    env = {}
    # Committed receipts carry their env as data/env-v*.json (not the live
    # run-dir's env.json), so reruns render the right writer labels: point
    # --env at the sibling file (report.py was otherwise env-blind on the
    # committed inputs — adversarial review F45).
    if env_override:
        envpath = pathlib.Path(env_override)
    else:
        envpath = path.parent / "env.json"
    if envpath.exists():
        env = json.loads(envpath.read_text())
    writers = env.get("codec_writers") or {}

    cells: dict[str, dict] = defaultdict(dict)
    codec_cells: dict[tuple[str, str], CodecCell] = defaultdict(CodecCell)
    enc_scal: dict[int, dict[str, dict]] = defaultdict(dict)
    dec_scal: dict[int, dict[str, dict]] = defaultdict(dict)
    # Chain thread-scaling curves, keyed (lane, thread): per-lane infix in
    # the kind keeps the LZMA2 fan-out rows collision-free.
    chain_enc_scal: dict[tuple[str, int], dict[str, dict]] = defaultdict(dict)
    chain_dec_scal: dict[tuple[str, int], dict[str, dict]] = defaultdict(dict)
    failures: list[str] = []
    for r in rows:
        mem = r["corpus"]
        kind = r.get("kind")
        if kind and "_threadscal_" in kind:
            if r.get("status") != "ok":
                failures.append(f"{mem} {kind} returned status={r.get('status')}")
                continue
            engine = "us" if kind.endswith("_us") else "7zz"
            chm = CHAIN_SCAL_KIND.match(kind) if kind else None
            if chm:
                target = chain_enc_scal if chm.group(1) == "encode" else chain_dec_scal
                tkey = (chm.group(2), r.get("thread", 0))
            else:
                target = enc_scal if kind.startswith("encode_") else dec_scal
                tkey = r.get("thread", 0)
            target[tkey][engine] = r
            continue
        m = CROSS_KIND.match(kind) if kind else None
        if m:
            codec = m.group(1)
            if codec not in CODEC_ORDER:
                failures.append(f"{mem} {kind} names an unknown codec lane {codec}")
                continue
            cc = codec_cells[(codec, mem)]
            slot = cc.cross_7zz_reads_us if m.group(2) == "7zz_reads_us" else cc.cross_us_reads_7zz
            slot.clear()
            slot.update(r)
            if r.get("status") != "ok":
                failures.append(f"{mem} cross-check {kind} FAILED")
            continue
        m = CODEC_KIND.match(kind) if kind else None
        if m:
            codec = m.group(2)
            if codec not in CODEC_ORDER:
                failures.append(f"{mem} {kind} names an unknown codec lane {codec}")
                continue
            attr = {
                "encode_us": "enc_us", "encode_7zz": "enc_7zz",
                "decode_us": "dec_us", "decode_7zz": "dec_7zz",
                "x_us": "x_us", "x_7zz": "x_7zz",
            }[f"{m.group(1)}_{m.group(3)}"]
            cc = codec_cells[(codec, mem)]
            slot: dict = getattr(cc, attr)
            key = r.get("thread", 1)
            if key not in slot or slot[key].get("status") != "ok":
                slot[key] = r
            if r.get("status") != "ok":
                failures.append(f"{mem} {kind} returned status={r.get('status')}")
                continue
            if m.group(1) == "x" and r.get("exact") not in (None, "ok"):
                failures.append(f"{mem} {kind} byte-exact verdict: {r.get('exact')}")
            continue
        c = cells[mem]
        if r.get("status") != "ok":
            failures.append(f"{mem} {kind} returned status={r.get('status')}")
            continue
        mm = {
            "encode_7zz": "c7",
            "encode_us": "cu",
            "decode_7zz": "d7",
            "decode_us": "du",
            "bytes_in": "bytes_in",
        }
        if kind in ("encode_7zz", "encode_us", "decode_us"):
            c[mm[kind]] = r
            c["bytes_in"] = r.get("bytes_in", 0) or c.get("bytes_in", 0)
            lead = r.get("bytes_in")
            if lead:
                c["bytes_in"] = lead
        if kind == "decode_7zz":
            d7 = c.setdefault("d7", {})
            d7[r.get("thread", 1)] = r
        if kind == "x_us":
            c["xu"] = r
        if kind == "x_7zz":
            c["x7"] = r
        if kind.startswith("cross_"):
            if r["status"] != "ok":
                failures.append(f"{mem} cross-check {kind} FAILED")
    # Thread-only members (the fan-out cells) have no per-member cells; keep
    # them out of the main table (their story lives in the scaling
    # sections). chain/<lane> mems carry the chain thread-scaling cell's
    # bundle rows.
    bundle_mems = {
        mem for mem, c in cells.items()
        if mem.startswith("fanout/") or mem.startswith("chain/")
    }
    for mem in bundle_mems:
        cells.pop(mem, None)
    for mem, c in cells.items():
        c["ok"] = all(
            k in c for k in ("c7", "cu", "du", "d7")
        )

    def geo(vals):
        vals = [v for v in vals if isinstance(v, float) and not math.isnan(v)]
        if not vals:
            return float("nan")
        return math.exp(sum(math.log(v) for v in vals) / len(vals))

    # Split populations: small census vs the large-member tier.
    small = {m: c for m, c in cells.items() if not m.startswith("large/")}
    large = {m: c for m, c in cells.items() if m.startswith("large/")}

    lines = []
    lines.append("| member | bytes | ratio us/7zz | encode us/7zz | decode us/best-7zz |")
    lines.append("|---|---:|---:|---:|---:|")
    ratios_r, ratios_e, ratios_d = [], [], []
    for mem in sorted(small):
        c = small[mem]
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

    n = len([c for c in small.values() if c["ok"]])
    lines.append("")
    lines.append(f"**Geomeans over {n} OK cells:**")
    lines.append("")
    lines.append(f"- archive size (ours/7zz): {geo(ratios_r):.3f}")
    lines.append(f"- encode wall (ours/7zz): {geo(ratios_e):.2f}")
    lines.append(f"- decode wall (ours/best 7zz): {geo(ratios_d):.2f}")
    lines.append("")

    # LZMA2 lane x walls (extended census; ADVERSARIAL_REVIEW F2).
    x_cells = {m: c for m, c in small.items() if c.get("xu") and c.get("x7")}
    if x_cells:
        lines.append("**x walls (extract-to-disk, both engines; `t` sits beside them in the "
                     "main table; ADVERSARIAL_REVIEW F2).** Receipt note: `7zippy x` does not "
                     "CRC-verify (src/cli.rs::cmd_extract — the only CLI CRC gate is cmd_test), "
                     "`7zz x` does; `exact` is the untimed diff -r against a truth copy.")
        lines.append("")
        lines.append("| member | x wall us/7zz | us exact / 7zz exact |")
        lines.append("|---|---:|---|")
        r_x = []
        for mem in sorted(x_cells):
            c = x_cells[mem]
            xu, x7 = c["xu"], c["x7"]
            if xu.get("status") == "ok" and x7.get("status") == "ok":
                xr = ratio_or_dash(xu, x7)
                r_x.append(xr)
                verdict = ("ok" if xu.get("exact") == "ok" else xu.get("exact"))
                verdict += f" / {x7.get('exact')}"
                lines.append(f"| {mem} | {fmt(xr)} | {verdict} |")
            else:
                lines.append(f"| {mem} | MISSING ({xu.get('status')}/{x7.get('status')}) | - |")
        gm = geo(r_x)
        lines.append("")
        lines.append(f"- x wall geomean (ours/7zz): {fmt(gm)}")
        lines.append("")

    if env:
        tail = f"levels {env.get('levels')}"
        if "codecs" in env:
            tail += f", codecs {' '.join(env['codecs'])}"
        if "repeat" in env:
            tail += f", repeat {env['repeat']}"
        if "max_mb" in env:
            tail += f", max_mb {env['max_mb']}"
        if "large_mb" in env:
            tail += f", large_mb {env['large_mb']}"
        lines.append(f"_env: commit {env.get('commit', '?')[:12]}, {env.get('cpu', '?')}, "
                     f"{env.get('cores', '?')} cores, {env.get('arch', '?')}, "
                     f"7zz {env.get('7zz', '?').strip()}, dict {env.get('dict')}, "
                     f"{tail}, {env.get('date')}_")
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

    if chain_enc_scal:
        lines.append("**Chain thread-scaling (`-m0=<filter> -m1=lzma2` two-coder "
                     "fan-out, CENSUS_CHAIN_MULTI; ours rides #71's fragment queue "
                     "via XZIPPY_PAR_THREADS, 7zz rides -mmt):**")
        lines.append("")
        lanes = sorted({lane for (lane, t) in chain_enc_scal})
        for lane in lanes:
            threads = [
                t for (l_, t) in sorted(chain_enc_scal)
                if l_ == lane
                and chain_enc_scal[(lane, t)].get("7zz")
                and chain_enc_scal[(lane, t)].get("us")
            ]
            if len(threads) < 2:
                continue
            lines.append(f"**{lane}:**")
            lines.append("")
            lines.append("| CPU count | encode 7zz (ms) | encode us (ms) | us/7zz |")
            lines.append("|---:|---:|---:|---:|")
            for t in threads:
                m7 = chain_enc_scal[(lane, t)]["7zz"]["ns"] / 1e6
                mu = chain_enc_scal[(lane, t)]["us"]["ns"] / 1e6
                lines.append(f"| {t} | {m7:,.0f} | {mu:,.0f} | {mu / m7:.2f} |")
            full = threads[-1]
            dec = chain_dec_scal.get((lane, full))
            if dec and dec.get("7zz") and dec.get("us"):
                m7 = dec["7zz"]["ns"] / 1e6
                mu = dec["us"]["ns"] / 1e6
                in_b = chain_enc_scal[(lane, full)]["7zz"].get("bytes_in") or 0
                arc_b = chain_enc_scal[(lane, full)]["7zz"].get("bytes_out") or 0
                lines.append("")
                lines.append(
                    f"- decode (max {full} CPUs): 7zz {m7:,.0f} ms vs us {mu:,.0f} ms "
                    f"({mu / m7:.2f}x); bundle: {in_b / MB:,.1f} MB in, "
                    f"{arc_b / MB:,.1f} MB 7zz archive"
                )
            lines.append("")
        lines.append("")

    def render_codec_sections(bucket: str, title: str, sub: str = "") -> None:
        """One table per codec lane over one member population (small / large)."""
        items: dict[str, list] = defaultdict(list)
        for (codec, mem), cc in codec_cells.items():
            big = mem.startswith("large/")
            if (bucket == "large") == big and codec in CODEC_ORDER:
                items[codec].append((mem, cc))
        if not items:
            return
        lines.append(title)
        if sub:
            lines.append(sub)
        lines.append("")
        for codec in CODEC_ORDER:
            lane = items.get(codec)
            if not lane:
                continue
            lane_writer = writers.get(codec, "both")
            # writer: 7zz-only lanes carry no encode_us rows by design
            # (folder-per-file CLI `a` has no chain/AES encode route).
            decode_only_lane = not any(cc.enc_us for _, cc in lane)
            lines.append(f"**{codec}** (writer: {lane_writer}"
                         + ("; decode-side only, ours rides 7zz's archive" if decode_only_lane else "")
                         + ")")
            lines.append("")
            lines.append("| member | ratio us/7zz | encode us/7zz | decode us/best-7zz | x us/7zz | x byte-exact |")
            lines.append("|---|---:|---:|---:|---:|---|")
            r_r, r_e, r_d, r_x = [], [], [], []
            shown = 0
            for mem, cc in sorted(lane):
                required = ["enc_7zz", "dec_us", "dec_7zz", "x_us", "x_7zz"]
                if not decode_only_lane:
                    required.append("enc_us")
                if not all(getattr(cc, k) for k in required):
                    lines.append(f"| {mem} | MISSING | MISSING | MISSING | MISSING | - |")
                    continue
                shown += 1
                # enc/x slots hold {thread: row} maps; decode_us rows are
                # thread:1, encode/x rows always single-threaded.
                enc7_row = cc.enc_7zz.get(min(cc.enc_7zz)) if cc.enc_7zz else {}
                encu_row = cc.enc_us.get(min(cc.enc_us)) if cc.enc_us else {}
                xu_row = cc.x_us.get(min(cc.x_us)) if cc.x_us else {}
                x7_row = cc.x_7zz.get(min(cc.x_7zz)) if cc.x_7zz else {}
                s7 = enc7_row.get("bytes_out") or 0
                su = (encu_row.get("bytes_out") or 0) if not decode_only_lane else 0
                rr = (su / s7) if (s7 and not decode_only_lane) else float("nan")
                er = ratio_or_dash(encu_row, enc7_row) if not decode_only_lane else "-"
                d7b = min(v.get("ns", 0) for v in cc.dec_7zz.values())
                du_row = cc.dec_us.get(min(cc.dec_us)) or {}
                dr = du_row.get("ns", 0) / d7b if d7b else float("nan")
                xr = float("nan")
                if xu_row.get("status") == "ok" and x7_row.get("status") == "ok":
                    xv = ratio_or_dash(xu_row, x7_row)
                    if isinstance(xv, float):
                        xr = xv
                exact = xu_row.get("exact") == "ok" and x7_row.get("exact") == "ok"
                r_d.append(dr)
                if not math.isnan(xr):
                    r_x.append(xr)
                if decode_only_lane:
                    lines.append(
                        f"| {mem} | - | - | {dr:.2f} | {fmt(xr)} |"
                        f" {'ok' if exact else 'FAIL'} |"
                    )
                else:
                    r_r.append(rr)
                    r_e.append(er)
                    lines.append(
                        f"| {mem} | {rr:.3f} | {fmt(er)} | {dr:.2f} | {fmt(xr)} |"
                        f" {'ok' if exact else 'FAIL'} |"
                    )
            if shown:
                lines.append("")
                means = [
                    f"- decode wall (ours/best 7zz): {geo(r_d):.2f}",
                    f"- x wall (ours/7zz): {geo(r_x):.2f}",
                ]
                if r_e:
                    means = [f"- archive ratio: {geo(r_r):.3f}",
                             f"- encode wall (ours/7zz): {fmt(geo(r_e))}"] + means
                lines.append("\n".join(means))
                lines.append("")

    if codec_cells:
        render_codec_sections("small", "### Codec lanes (CENSUS_CODECS)")

    # Large-member tier: same tables over rows/data prefixed large/.
    if large:
        ok_big = len([c for c in large.values() if c["ok"]])
        lines.append(f"### Large-member tier ({len(large)} members, {ok_big} OK; CENSUS_LARGE_MB)")
        lines.append("")
        lines.append("| member | bytes | ratio us/7zz | encode us/7zz | decode us/best-7zz |")
        lines.append("|---|---:|---:|---:|---:|")
        lr, le, ld = [], [], []
        for mem in sorted(large):
            c = large[mem]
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
            lr.append(rr)
            le.append(er)
            ld.append(dr)
            lines.append(f"| {mem} | {human(b_in)} | {rr:.3f} | {er:.2f} | {dr:.2f} |")
        lines.append("")
        lines.append(f"- archive size (ours/7zz): {geo(lr):.3f}")
        lines.append(f"- encode wall (ours/7zz): {geo(le):.2f}")
        lines.append(f"- decode wall (ours/best 7zz): {geo(ld):.2f}")
        lines.append("")

    if codec_cells and large:
        render_codec_sections("large", "### Codec lanes — large-member tier")

    print("\n".join(lines))
    return 0


if __name__ == "__main__":
    sys.exit(main())
