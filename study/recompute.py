#!/usr/bin/env python3
# Adversarial recompute engine for the standing ledger.
# Method A (prose, CONFIDENCE_ROUND_OVERSEER.md L10-11 "strict thread-1
# pairing: ours/7zz medians per (corpus, level), geomeaned"): rows filtered
# to status=ok with ns; per-member lanes keep thread in (1, None); lanes
# whose kind carries "threadscal" keep every thread value (they ARE the
# thread cells). Sides (_us/_7zz) keyed by (corpus, level, thread); median
# per side per key; ratio per (corpus, level[, thread]); geomean per lane.
# Method B (the overseer's committed footnote script, literally): per lane
# both sides collapse to the LAST row seen in file order, one ratio/lane.
# Extra: --members prints per-member ratios + the member B lands on.
import json
import math
import statistics
import sys
from collections import defaultdict


def geomean(vals):
    return math.exp(sum(math.log(v) for v in vals) / len(vals))


class Census:
    def __init__(self, path):
        self.path = path
        self.status = defaultdict(int)
        self.rows = []          # (lane, corpus, level, thread, side, ns)
        for line in open(path):
            line = line.strip()
            if not line:
                continue
            r = json.loads(line)
            self.status[r.get("status", "?")] += 1
            kind = r.get("kind", "")
            side, lane = None, None
            if kind.endswith("_us"):
                side, lane = "us", kind[: -len("_us")] or "lzma2"
            elif kind.endswith("_7zz"):
                side, lane = "7zz", kind[: -len("_7zz")] or "lzma2"
            if side is None or r.get("status") != "ok" or "ns" not in r:
                continue
            t = r.get("thread")
            if t not in (1, None) and "threadscal" not in lane:
                continue  # strict thread-1 pairing for per-member lanes
            self.rows.append((lane, r.get("corpus"), r.get("level"), t, side, r["ns"]))

    def lane_ratios(self):
        """lane -> list of ((corpus, level, thread), ratio) median-vs-median."""
        buckets = defaultdict(lambda: defaultdict(lambda: defaultdict(list)))
        for lane, corpus, level, t, side, ns in self.rows:
            buckets[lane][(corpus, level, t)][side].append(ns)
        out = {}
        for lane, keys in buckets.items():
            ratios = []
            for key in sorted(keys, key=str):
                sides = keys[key]
                if "us" in sides and "7zz" in sides:
                    u = statistics.median(sides["us"])
                    z = statistics.median(sides["7zz"])
                    ratios.append((key, u / z, u, z))
            if ratios:
                out[lane] = ratios
        return out

    def print_battery(self):
        print(f"=== {self.path}  statuses:{dict(self.status)}")
        for lane in sorted(self.lane_ratios()):
            rs = self.lane_ratios()[lane]
            print(f"  {lane:44s} n={len(rs):3d} geo={geomean([r[1] for r in rs]):.4f}"
                  f" min={min(r[1] for r in rs):.4f} max={max(r[1] for r in rs):.4f}"
                  + (f" [threads={sorted({r[0][2] for r in rs})}]" if all(r[0][2] == rs[0][2] for r in rs) and rs[0][2] is not None else ""))
        # Method B: literal footnote semantics
        last = defaultdict(dict)
        members = {}
        for lane, corpus, level, t, side, ns in self.rows:
            last[lane][side] = ns
            members[(lane, side)] = (corpus, level, t)
        print("  ---- method B (footnote literal, one ratio per lane, last row wins):")
        for lane in sorted(last):
            v = last[lane]
            if "us" in v and "7zz" in v:
                mu, mz = members[(lane, "us")], members[(lane, "7zz")]
                tag = "" if mu[:2] == mz[:2] else f"  !cross-member us={mu} 7zz={mz}"
                print(f"    {lane:44s} ratio={v['us']/v['7zz']:.4f}  member={mu[0]}/{mu[1]} t={mu[2]}{tag}")

    def dump_members(self, want):
        for lane in self.lane_ratios():
            if want and lane != want:
                continue
            rs = self.lane_ratios()[lane]
            print(f"---- members of {lane} in {self.path}")
            for (corpus, level, t), ratio, u, z in rs:
                print(f"    {str(corpus):28s} level={level} t={t}  ns_us={u:.3e} ns_7zz={z:.3e} ratio={ratio:.4f}")


def main(argv):
    paths, members = [], []
    extra_threads = mean_variant = False
    it = iter(argv[1:])
    for a in it:
        if a == "--members":
            members.append(next(it))
        elif a == "--threads":
            extra_threads = True
        elif a == "--mean":
            mean_variant = True
        else:
            paths.append(a)
    for path in paths:
        c = Census(path)
        if members:
            for m in members:
                c.dump_members(m)
        else:
            c.print_battery()


if __name__ == "__main__":
    main(sys.argv)
