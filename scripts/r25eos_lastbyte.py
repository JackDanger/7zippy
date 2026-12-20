#!/usr/bin/env python3
"""Round-25 standing sweep — the LZMA1-with-EOS solid final-pack-byte class, row-for-row vs 7zz 23.01 + 25.01.

The family: 7zz-authored `-m0=lzma:d=…:eos=on` archives (solid 2-file,
solid 3-file, one-member, d=1m; a d=64k eos=off control rides as the
face the round-24 fold already closes). Each family's flush-tail two
pack bytes and one mid-pack byte sweep with XOR {0x02, 0xff}. The
measured law (both 7zz builds row-for-row): a flip in the flush's final
chunk decodes byte-perfect output yet refuses Data Error, with every
member's full span delivered on the refusal — the clean-marker arm's
trailing drain-fold (the sibling ride xzippy#59) closes ours' rc=0
acceptance.

Residual wording faces (NOT this script's close metric — rc + delivered
file sets match row-for-row): 7zz's per-member `Data Error : #N` naming
versus ours' single-line stream-end wording — the round-16/17
wording-family close.

Usage: python3 scripts/r25eos_lastbyte.py [quick|all]
Paths: 7zz at /usr/local/bin/7zz and 7zippy/vendor/bin/7zz; the lane
binary at target/release/7zippy (run from the repo root or the host
builds first); work dirs under /tmp/r25eos.
"""
import os
import random
import shutil
import struct
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OURS = os.path.join(ROOT, "target", "release", "7zippy")
Z23 = "/usr/local/bin/7zz"
Z25 = os.path.join(ROOT, "vendor", "bin", "7zz")
W = "/tmp/r25eos"

XORS = [0x02, 0xFF]
# (label, solid flag, member names, dict, eos)
FAMILIES = [
    ("solid2", "-ms=on", ["a.bin", "b.bin"], "64k", "on"),
    ("solid3", "-ms=on", ["a.bin", "b.bin", "c.bin"], "64k", "on"),
    ("one", "-ms=off", ["a.bin"], "64k", "on"),
    ("solid2_1m", "-ms=on", ["a.bin", "b.bin"], "1m", "on"),
    ("control_off", "-ms=on", ["a.bin", "b.bin"], "64k", "off"),
]


def sh(a, **k):
    return subprocess.run(a, capture_output=True, text=True, stdin=subprocess.DEVNULL, timeout=120, **k)


def _rn(h, i):
    f = h[i]; i += 1; m = 0x80; v = 0
    for k in range(8):
        if f & m == 0:
            return v | (f & (m - 1)) << (8 * k), i
        v |= h[i] << (8 * k); i += 1; m >>= 1
    return v, i


def pack_offset(raw):
    """The pack region's size, over the archive's own PackInfo (single-block crafts)."""
    off, _ = struct.unpack("<QQ", raw[12:28])
    h = raw[32 + off:]
    assert h[0] == 1 and h[1] == 4, "the plain end-header shape"
    i = 2
    assert h[i] == 6, "the craft's PackInfo block is first"
    i += 1
    _, i = _rn(h, i)   # packPos
    n, i = _rn(h, i)   # numPackStreams
    assert n == 1, f"single-pack-stream crafts only: {n}"
    size, i = _rn(h, i)
    return size


def delivered(d):
    """(name -> size) over the run's output dir, relative paths."""
    fs = {}
    for root, _, names in os.walk(d):
        for n in names:
            p = os.path.join(root, n)
            fs[os.path.relpath(p, d)] = os.path.getsize(p)
    return fs


def run_row(arc, tag):
    out = {}
    for e, path in (("23", Z23), ("25", Z25), ("o", OURS)):
        d = os.path.join(W, f"d{e}{tag}")
        shutil.rmtree(d, ignore_errors=True)
        os.makedirs(d)
        if e == "o":
            r = sh([path, "x", "-o" + d, arc])
        else:
            r = sh([path, "x", "-y", "-o" + d, arc])
        out[e] = (r.returncode != 0, delivered(d))
    return out


def main():
    only = sys.argv[1] if len(sys.argv) > 1 else "all"
    shutil.rmtree(W, ignore_errors=True)
    os.makedirs(os.path.join(W, "in"), exist_ok=True)
    families = FAMILIES if only == "all" else FAMILIES[:2]
    bad = 0
    cases = 0
    for label, sflag, names, dict_, eos in families:
        seed = abs(hash(label)) % 7919
        for i, n in enumerate(names):
            size = [3000, 120, 700, 55][i]
            with open(os.path.join(W, "in", n), "wb") as fh:
                fh.write(os.urandom(size))
        arc_pr = os.path.join(W, f"{label}.7z")
        if os.path.exists(arc_pr):
            os.remove(arc_pr)
        g = sh([Z23, "a", "-y", "-mhc=off", f"-m0=lzma:d={dict_}:eos={eos}", sflag, arc_pr]
               + [os.path.join(W, "in", n) for n in names])
        assert not g.returncode, f"GENFAIL {label}: {g.stderr[-200:]}"
        raw = open(arc_pr, "rb").read()
        packsize = pack_offset(raw)
        offsets = [32 + packsize - 1, 32 + packsize - 2, 32 + packsize // 2]
        for off in offsets:
            for x in XORS:
                data = bytearray(raw)
                data[off] ^= x
                arc = os.path.join(W, f"{label}_{off}_{x:02x}.7z")
                open(arc, "wb").write(bytes(data))
                res = run_row(arc, f"{label}{off}{x}")
                cases += 1
                rc = {e: res[e][0] for e in ("23", "25", "o")}
                faces = []
                if rc["23"] is not rc["25"]:
                    faces.append("ZZ")
                if rc["o"] is not rc["23"]:
                    faces.append("RC")
                if not faces:
                    if rc["23"]:
                        if res["23"][1] != res["25"][1]:
                            faces.append("ZZFILES")
                        if res["o"][1] != res["23"][1]:
                            faces.append("FILES")
                    else:
                        if not (res["23"][1] == res["25"][1] == res["o"][1]):
                            faces.append("FILES")
                if faces:
                    bad += 1
                    print("ROW", label, off, hex(x), faces, rc, res["o"][1], "zz23", res["23"][1], flush=True)
                else:
                    print("row", label, off, hex(x), "rc", {e: int(rc[e]) for e in rc}, flush=True)
    print("DONE cases", cases, "bad", bad)


if __name__ == "__main__":
    main()
