#!/usr/bin/env python3
"""Round-24 (a) standing sweep — the AA64 (ARM64) chain family, row-for-row vs 7zz 23.01 + 25.01.

The measured law landed this round (the short method ID [0x0A], the
native BranchConv_ARM64 port in src/pipeline/arm64.rs):
  ARM64  the arm64+lzma2 chain forge family (solid + nosolid, both
         slots, 12 forge ids x keep/drop, three members) — rc + wording
         class + file-set vs both 7zz builds. Both engines decode the
         intact chain, refuse the long form [0x03,0x03,0x0A,0x01]
         Unsupported, and keep the healthy members' spans under the
         forged-folder refusals.
  PROPS  the AA64 props band: absent/empty decodes; a 4-byte record with
         an ALIGNED value decodes (7zz accepts pc != 0 — the shifted-
         converter face, CRC wording with the full file set); unaligned
         4-byte, 1-byte, 9-byte records refuse Unsupported. The band
         lives in dispatch_props_are_foreign; the six classic BCJ filters
         keep their only-absent-or-empty band.

Known residual classes (measured, standing on the ledger with their
owners — NOT this script's close metric: "bad rows" with EQUAL file
sets and wording-only gaps stay the timing of the wording-family close):
  word-only rows (ours '-' vs 7zz DATA/PW/CRC wording at equal rc+files):
      the round-16/17 wording-family close.
  AES-in-filter-slot rows (7zz = PW wording with an empty file set on
      no-password runs; ours delivers the healthy members): the AES
      family slate.
  deflate-as-head-lane rows ([deflate,arm64] chains): the no-LZ
      partial-synthesis family (R7).

Usage: python3 scripts/r24_arm64_sweep.py [arm64|props|all]
Paths: 7zz at /usr/local/bin/7zz and /tmp/adv/bin25/7zz (vendor fallback);
ours at target/release/7zippy; work dirs under /tmp/r24sweep.
"""
import os, subprocess, shutil, struct, zlib, re, random, sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OURS = os.path.join(ROOT, "target", "release", "7zippy")
Z23 = "/usr/local/bin/7zz"
Z25 = "/tmp/adv/bin25/7zz"
if not os.path.exists(Z25):
    Z25 = os.path.join(ROOT, "..", "7zippy", "vendor", "bin", "7zz")
W = "/tmp/r24sweep"


def sh(a, **k):
    return subprocess.run(a, capture_output=True, text=True, stdin=subprocess.DEVNULL, timeout=60, **k)


def split(b):
    off, size = struct.unpack("<QQ", b[12:28])
    return bytes(b[:32 + off]), bytes(b[32 + off:32 + off + size])


def join(pre, hdr):
    b = bytearray(pre + hdr)
    b[12:28] = struct.pack("<QQ", len(pre) - 32, len(hdr))
    b[28:32] = struct.pack("<I", zlib.crc32(hdr))
    b[8:12] = struct.pack("<I", zlib.crc32(bytes(b[12:32])))
    return bytes(b)


def rn(h, i):
    f = h[i]; i += 1; m = 0x80; v = 0
    for k in range(8):
        if f & m == 0:
            return v | (f & (m - 1)) << (8 * k), i
        v |= h[i] << (8 * k); i += 1; m >>= 1
    return v, i


def wn(n):
    if n < 0x80:
        return bytes([n])
    for k in range(1, 9):
        if n < (1 << (7 * (k + 1))):
            first = (0xff << (8 - k)) & 0xff | (n >> (8 * k))
            return bytes([first]) + (n & ((1 << (8 * k)) - 1)).to_bytes(k, "little")
    return b"\xff" + n.to_bytes(8, "little")


def folders(h):
    """Coder-record reader: folder -> [{pos,end,id,fl,props,nin,nout}]."""
    assert h[0] == 1 and h[1] == 4 and h[2] == 6
    i = 3; _, i = rn(h, i); ns, i = rn(h, i)
    while h[i] != 0:
        t = h[i]; i += 1
        if t == 9:
            for _ in range(ns):
                _, i = rn(h, i)
        elif t == 10:
            a = h[i]; i += 1
            if a == 0:
                i += (ns + 7) // 8
            i += 4 * ns
    i += 1
    assert h[i] == 7 and h[i + 1] == 0xB; i += 2
    nf, i = rn(h, i)
    assert h[i] == 0; i += 1
    fs = []
    for _ in range(nf):
        nc, i = rn(h, i); cs = []; tin = tout = 0
        for _ in range(nc):
            pos = i; fl = h[i]; i += 1; cid = bytes(h[i:i + (fl & 15)]); i += fl & 15
            nin = nout = 1
            if fl & 0x10:
                nin, i = rn(h, i); nout, i = rn(h, i)
            pr = b""
            if fl & 0x20:
                n, j = rn(h, i); pr = bytes(h[j:j + n]); i = j + n
            cs.append(dict(pos=pos, end=i, id=cid, fl=fl, props=pr,
                           nin=nin, nout=nout))
            tin += nin; tout += nout
        for _ in range(tout - 1):
            _, i = rn(h, i); _, i = rn(h, i)
        if tin - (tout - 1) > 1:
            for _ in range(tin - (tout - 1)):
                _, i = rn(h, i)
        fs.append(cs)
    return fs


def patch(raw, fi, ci, props=None, newid=None):
    pre, h = split(raw); d = folders(h)[fi][ci]
    cid = d["id"] if newid is None else newid
    fl = (d["fl"] & 0xF0) | len(cid)
    if props is not None:
        fl |= 0x20
    pr = d["props"] if props is None else props
    out = bytearray(h[:d["pos"]]); out.append(fl); out += cid
    if d["fl"] & 0x10:
        out += wn(d["nin"]) + wn(d["nout"])
    if fl & 0x20:
        out += wn(len(pr)) + pr
    out += h[d["end"]:]
    return join(pre, bytes(out))


def cls(t):
    c = []
    for k, p in (("UNSUP", "Unsupported Method|unsupported"),
                 ("DATA", "Data Error|corrupt|distance|window|range coder|can't decompress"),
                 ("CRC", "CRC Failed|CRC-FAILED|CRC mismatch|crc"),
                 ("HDR", "Headers Error|truncat"),
                 ("PW", "password|Wrong"),
                 ("OPEN", "Cannot open|Can not open|not open|Is not archive")):
        if re.search(p, t, re.I):
            c.append(k)
    return ",".join(c) or "-"


def run(tool, arc, d, pw=None):
    shutil.rmtree(d, ignore_errors=True); os.makedirs(d)
    if tool == "o":
        a = [OURS, "x", "-o" + d] + ([f"-p{pw}"] if pw else []) + [arc]
    else:
        a = [Z23 if tool == "23" else Z25, "x", "-y", "-o" + d] + \
            ([f"-p{pw}"] if pw else []) + [arc]
    try:
        r = sh(a, cwd=d)
    except subprocess.TimeoutExpired:
        return (True, "TIMEOUT", [])
    fl = []
    for root, _, fs in os.walk(d):
        for f in fs:
            fl.append(os.path.getsize(os.path.join(root, f)))
    return (r.returncode != 0, cls(r.stdout + r.stderr), sorted(fl))


def corpus():
    src = os.path.join(W, "src"); os.makedirs(src, exist_ok=True)
    rnd = random.Random(98765)
    open(f"{src}/m1.bin", "wb").write(
        bytes(rnd.choice(b"abcdefgh\xe8\x00\xe9") for _ in range(13000)))
    open(f"{src}/m2.bin", "wb").write(rnd.randbytes(3100) + b"yq" * 2100)
    open(f"{src}/m3.txt", "wb").write(b"line of text 123\n" * 400)
    return src


def build_chain(src, ms):
    base = os.path.join(W, f"arm64{ms}.7z")
    if os.path.exists(base):
        os.remove(base)
    r = sh([Z23, "a", base, "-mhc=off", "-m0=arm64", "-m1=lzma2:d=32k",
            f"-ms={ms}", "m1.bin", "m2.bin", "m3.txt"], cwd=src)
    assert r.returncode == 0, r.stderr
    return base


def arm64_sweep():
    src = corpus()
    IDS = {"copy": b"\x00", "delta": b"\x03", "bcj": b"\x04", "arm": b"\x07",
           "lzma": b"\x03\x01\x01", "lzma2": b"\x21", "ppmd": b"\x03\x04\x01",
           "deflate": b"\x04\x01\x08", "deflate64": b"\x04\x01\x09",
           "bzip2": b"\x04\x02\x02", "swap4": b"\x02\x03\x04",
           "aes": b"\x06\xf1\x07\x01", "arm64": b"\x0A"}
    toolkit = ("23", "25", "o")
    tot = bad = 0
    resid_word = resid = 0
    for ms in ("on", "off"):
        base = build_chain(src, ms)
        raw = open(base, "rb").read()
        fs = folders(split(raw)[1])
        for ci in range(len(fs[0])):
            for idn, cid in IDS.items():
                for keep in (True, False):
                    if fs[0][ci]["id"] == cid and keep:
                        continue
                    try:
                        arc = patch(raw, 0, ci, None if keep else b"", newid=cid)
                    except AssertionError:
                        continue
                    ar = os.path.join(W, "x.7z")
                    open(ar, "wb").write(arc)
                    r = {t: run(t, ar, os.path.join(W, f"d_{t}")) for t in toolkit}
                    tot += 1
                    ref, mine = r["23"], r["o"]
                    ok25 = (r["25"][0] == ref[0] and r["25"][1] == ref[1]
                            and r["25"][2] == ref[2])
                    if mine[0] != ref[0] or mine[2] != ref[2]:
                        bad += 1
                        resid += 1
                        print("FS-DIV", ms, ci, idn, keep, r)
                    elif mine[1] != ref[1] or not ok25:
                        resid_word += 1
    print(f"arm64 family: {tot} rows, {bad} rc/file-set divergences, "
          f"{resid_word} wording-only residuals (the wording-family close)")
    return bad == 0


def props_band():
    src = corpus()
    base = build_chain(src, "off")
    raw = open(base, "rb").read()
    rows = []
    for label, props in (("empty", b""), ("p4a8", b"\x08\x00\x00\x00"),
                         ("p4u1", b"\x01\x00\x00\x00"), ("p1", b"\x7f"),
                         ("p9", bytes(9)), ("absent", None)):
        arc = patch(raw, 1, 1, props, newid=b"\x0A")
        ar = os.path.join(W, "p.7z")
        open(ar, "wb").write(arc)
        r = {t: run(t, ar, os.path.join(W, f"pd_{t}")) for t in ("23", "25", "o")}
        rows.append((label, r))
    bad = 0
    for label, r in rows:
        ref = r["23"]
        if r["o"][0] != ref[0] or r["o"][1] != ref[1] or r["o"][2] != ref[2]:
            bad += 1
        print(label, r)
    longs = []
    for label, props in (("long", None), ("longkeep", b"\x00\x00\x00\x00")):
        arc = patch(raw, 1, 1, props, newid=b"\x03\x03\x0A\x01")
        ar = os.path.join(W, "l.7z")
        open(ar, "wb").write(arc)
        r = {t: run(t, ar, os.path.join(W, f"pl_{t}")) for t in ("23", "25", "o")}
        longs.append((label, r))
        if r["o"] != r["23"]:
            bad += 1
        print(label, r)
    print(f"props band: {len(rows)} + {len(longs)} rows, {bad} divergences")
    return bad == 0


if __name__ == "__main__":
    what = sys.argv[1] if len(sys.argv) > 1 else "all"
    os.makedirs(W, exist_ok=True)
    if what in ("arm64", "all") and not arm64_sweep():
        sys.exit(1)
    if what in ("props", "all") and not props_band():
        sys.exit(1)
    print("0-div on the close metric")
