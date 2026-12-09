#!/usr/bin/env python3
# Targeted variant checks for the adversarial ledger:
#  --threads   : per-thread pair geomeans, pairing (corpus, level) at EQUAL
#                thread values (base lanes carry t=1..4 on the 7zz side in the
#                v11–v18 runner/thread censuses); prints one row per lane×t.
#  --mean      : same strict-t1 pairing but MEAN instead of median per
#                (corpus, level) (variant check for quoted 3-dp values).
import json
import math
import statistics
import sys
from collections import defaultdict

KEEP_THREADS = None  # set by --allthreads on load


def lane_of(kind):
    for suffix in ("_us", "_7zz"):
        if kind.endswith(suffix):
            return kind[: -len(suffix)] or "lzma2"
    return None


def geomean(vals):
    return math.exp(sum(math.log(v) for v in vals) / len(vals))


def load(path):
    out = []
    for line in open(path):
        line = line.strip()
        if not line:
            continue
        r = json.loads(line)
        if r.get("status") != "ok" or "ns" not in r:
            continue
        kind = r.get("kind", "")
        side = None
        if kind.endswith("_us"):
            side, lane = "us", kind[: -len("_us")] or "lzma2"
        elif kind.endswith("_7zz"):
            side, lane = "7zz", kind[: -len("_7zz")] or "lzma2"
        if side is None:
            continue
        out.append((lane, r.get("corpus"), r.get("level"), r.get("thread"), side, r["ns"]))
    return out


def paired(path, threads=None, mean=False, lanes=None):
    rows = load(path)
    agg = defaultdict(list)
    b = (lambda xs: sum(xs) / len(xs)) if mean else (lambda xs: statistics.median(xs))
    for lane, corpus, level, t, side, ns in rows:
        if lanes and lane not in lanes:
            continue
        if threads is not None and t not in threads:
            continue
        agg[(lane, corpus, level, t, side)].append(ns)
    pairs = defaultdict(dict)
    for (lane, corpus, level, t, side), _ in agg.items():
        ns = [r[5] for r in rows if (r[0], r[1], r[2], r[3], r[4]) == (lane, corpus, level, t, side)]
        pairs[(lane, corpus, level, t)][side] = b(ns)
    per = defaultdict(list)
    for (lane, corpus, level, t), sides in pairs.items():
        if "us" in sides and "7zz" in sides:
            per[(lane, t)].append(sides["us"] / sides["7zz"])
    for (lane, t) in sorted(per):
        rs = per[(lane, t)]
        print(f"{lane:44s} t={t} n={len(rs):3d} geo={geomean(rs):.4f}"
              f" min={min(rs):.4f} max={max(rs):.4f}")


if __name__ == "__main__":
    args = sys.argv[1:]
    for a in list(args):
        if a == "--threads":
            args.remove(a)
            import os
            # mode: per-thread pairing over t in 1..4
            load.T = None
            for p in args:
                if p.endswith(".jsonl"):
                    load_p = p
            # re-load without thread filter
            rows = []
            for line in open(load_p):
                line = line.strip()
                if not line:
                    continue
                r = json.loads(line)
                if r.get("status") != "ok" or "ns" not in r:
                    continue
                kind = r.get("kind", "")
                if kind.endswith("_us"):
                    side, lane = "us", kind[:-3] or "lzma2"
                elif kind.endswith("_7zz"):
                    side, lane = "7zz", kind[:-4] or "lzma2"
                else:
                    continue
                rows.append((lane, r.get("corpus"), r.get("level"), r.get("thread"), side, r["ns"]))
            agg = defaultdict(dict)
            for lane, corpus, level, t, side, ns in rows:
                agg[(lane, corpus, level, t, side)] = ns
            pairs = defaultdict(dict)
            for (lane, corpus, level, t, side), ns in agg.items():
                pairs[(lane, corpus, level, t)][side] = ns
            per = defaultdict(list)
            for (lane, corpus, level, t), sides in sorted(pairs.items(), key=str):
                if "us" in sides and "7zz" in sides:
                    per[(lane, t)].append(sides["us"] / sides["7zz"])
            for (lane, t) in sorted(per):
                rs = per[(lane, t)]
                print(f"{lane:44s} t={t} n={len(rs):3d} geo={math.exp(sum(map(math.log, rs))/len(rs)):.4f}"
                      f" min={min(rs):.4f} max={max(rs):.4f}")
            sys.exit(0)
    # --mean variant: strict-t1 like recompute.Census but mean
    mean = "--mean" in args
    for a in list(args):
        if a == "--mean":
            args.remove(a)
    import statistics as st
    b = (lambda xs: sum(xs) / len(xs)) if mean else st.median
    for p in [x for x in args if x.endswith(".jsonl")]:
        rows = []
        for line in open(p):
            line = line.strip()
            if not line:
                continue
            r = json.loads(line)
            if r.get("status") != "ok" or "ns" not in r:
                continue
            kind = r.get("kind", "")
            if kind.endswith("_us"):
                side, lane = "us", kind[:-3] or "lzma2"
            elif kind.endswith("_7zz"):
                side, lane = "7zz", kind[:-4] or "lzma2"
            else:
                continue
            if r.get("thread") not in (1, None) or "threadscal" in lane:
                continue
            rows.append((lane, r.get("corpus"), r.get("level"), side, r["ns"]))
        agg = defaultdict(lambda: defaultdict(list))
        for lane, corpus, level, side, ns in rows:
            agg[(lane, corpus, level)][side].append(ns)
        per = defaultdict(list)
        for key, sides in agg.items():
            if "us" in sides and "7zz" in sides:
                per[key[0]].append(b(sides["us"]) / b(sides["7zz"]))
        print(f"== {p} ({'mean' if mean else 'median'} per (corpus,level), strict t1)")
        for lane in sorted(per):
            rs = per[lane]
            print(f"  {lane:44s} n={len(rs):3d} geo={math.exp(sum(map(math.log, rs))/len(rs)):.4f}")
