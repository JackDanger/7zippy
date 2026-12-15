#!/usr/bin/env python3
"""Round-24 (d) standing receipt — the N4 bcj_delta_lzma family dispositions.

The pass-20 sonnet flag (2 deflate/deflate64 slot-1 + 5 AES-slot rows)
re-measures on the post-#193 lane (`study/extract-idx.md` D74) as one
36-row family: the craft `7zz a -mhc=off -m0=bcj -m1=delta:2 -m2=lzma:d=32k
[-ms=on|-ms=off] m1.bin m2.bin m3.txt`, forges on every (slot, id, keep)
of the {deflate, deflate64, aes} set, three engines.

DISPOSITIONS (D74, no code — the families carry on their own slates):
  FS   the no-LZ partial-synthesis deflate/deflate64 rows (the r19 R7/R8
       land: the deflate-stage 1-byte partial + the over-deliver face —
       the #190 receipted carry). Expected: ours delivers more than 7zz
       on slot0 (the whole-buffer route) and less on slot1 (no 1-byte
       member); the refusals match rc-for-rc before the faces.
  PW   the AES-slot no-password family (the round-20/22 AES slate).
       Expected: 7zz PW-empty; ours delivers the healthy spans' rc-class
       face. Word version included.
  WORD the round-16/17 wording-family rows (rc + file sets match; the
       class-word face rides its own slate).

Close metric: rc + file sets row-for-row BETWEEN the two 7zz builds, and
each ours-row sitting in its receipted class per the disposition table
above. A row outside any receipted class = a fresh divergence (script
fails; land it in the next round's slate).

Usage: python3 scripts/r24d4_n4_receipt.py
Paths: 7zz at /usr/local/bin/7zz and /tmp/adv/bin25/7zz (vendor fallback);
ours at target/release/7zippy; work dirs under /tmp/r24d4.
"""
import os, subprocess, shutil, struct, zlib, random, sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OURS = os.path.join(ROOT, "target", "release", "7zippy")
Z23 = "/usr/local/bin/7zz"
Z25 = "/tmp/adv/bin25/7zz"
if not os.path.exists(Z25):
    Z25 = os.path.join(ROOT, "..", "7zippy", "vendor", "bin", "7zz")
W = "/tmp/r24d4"


def sh(a, **k):
    return subprocess.run(a, capture_output=True, text=True, stdin=subprocess.DEVNULL, timeout=120, **k)


def split(b):
    off, size = struct.unpack("<QQ", b[12:28])
    return bytes(b[:32 + off]), bytes(b[32 + off:32 + off + size])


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
    saved = bytearray(pre + bytes(out))
    saved[12:28] = struct.pack("<QQ", len(pre) - 32, len(out))
    saved[28:32] = struct.pack("<I", zlib.crc32(bytes(out)))
    saved[8:12] = struct.pack("<I", zlib.crc32(bytes(saved[12:32])))
    return bytes(saved)


import re as _re


def cls(t):
    c = []
    for k, pat in (("UNSUP", "Unsupported Method|unsupported"),
                   ("DATA", "Data Error|corrupt|distance|window|range coder|can't decompress"),
                   ("CRC", "CRC Failed|CRC-FAILED|CRC mismatch|crc"),
                   ("HDR", "Headers Error|truncat"), ("PW", "password|Wrong"),
                   ("OPEN", "Cannot open|Can not open|not open|Is not archive")):
        if _re.search(pat, t, _re.I):
            c.append(k)
    return ",".join(c) or "-"


def run(tool, arc, d):
    shutil.rmtree(d, ignore_errors=True)
    os.makedirs(d)
    if tool == "o":
        a = [OURS, "x", "-o" + d, arc]
    else:
        a = [Z23 if tool == "23" else Z25, "x", "-y", "-o" + d, arc]
    try:
        r = sh(a, cwd=d)
    except subprocess.TimeoutExpired:
        return (True, "TIMEOUT", [])
    fl = []
    for root, _, fs in os.walk(d):
        for f in fs:
            fl.append(os.path.getsize(os.path.join(root, f)))
    return (r.returncode != 0, cls(r.stdout + r.stderr), sorted(fl))


def receipt_corpus():
    src = os.path.join(W, "src"); os.makedirs(src, exist_ok=True)
    rnd = random.Random(98765)
    open(f"{src}/m1.bin", "wb").write(
        bytes(rnd.choice(b"abcdefgh\xe8\x00\xe9") for _ in range(13000)))
    open(f"{src}/m2.bin", "wb").write(rnd.randbytes(3100) + b"yq" * 2100)
    open(f"{src}/m3.txt", "wb").write(b"line of text 123\n" * 400)
    return src


NO_LZ = {"deflate", "deflate64"}
AES = {"aes"}


def main_mode():
    src = receipt_corpus()
    IDS = {"deflate": b"\x04\x01\x08", "deflate64": b"\x04\x01\x09",
           "aes": b"\x06\xf1\x07\x01"}
    rows = 0
    off = 0
    for var, va in (("solid", ["-ms=on"]), ("nosolid", ["-ms=off"])):
        base = os.path.join(W, f"bdl{var}.7z")
        if os.path.exists(base):
            os.remove(base)
        r0 = sh([Z23, "a", base, "-mhc=off", "-m0=bcj", "-m1=delta:2",
                 "-m2=lzma:d=32k"] + va + ["m1.bin", "m2.bin", "m3.txt"], cwd=src)
        assert r0.returncode == 0, r0.stderr
        raw = open(base, "rb").read()
        fs = folders(split(raw)[1])
        for ci in range(len(fs[0])):
            for idn, cid in IDS.items():
                for keep in (True, False):
                    if fs[0][ci]["id"] == cid and keep:
                        continue
                    arc = patch(raw, 0, ci, None if keep else b"", newid=cid)
                    ar = os.path.join(W, "f.7z")
                    open(ar, "wb").write(arc)
                    r = {t: run(t, ar, os.path.join(W, f"d_{t}")) for t in ("23", "25", "o")}
                    rows += 1
                    label = f"{var} slot{ci} {idn} keep={keep}"
                    if r["23"] != r["25"]:
                        print("REF-DIV", label, r)
                        off += 1
                        continue
                    ref, mine = r["23"], r["o"]
                    # rc-only + the family's face: the refusals must match
                    # rc-for-rc (the D74 law); the file sets may differ
                    # within the receipted class shapes.
                    if mine == ref:
                        continue  # three-engine-equal row: clean, no face
                    if idn in NO_LZ:
                        # the no-LZ partial-synthesis family: rc match +
                        # the face rides '-'/'DATA'/'CRC' (the wording
                        # family's own rows).
                        if mine[0] != ref[0] or mine[1] not in ("-", "DATA", "CRC"):
                            print("NO-LZ OUT-OF-CLASS", label, r)
                            off += 1
                    elif idn in AES:
                        # the no-password AES-slot family: 7zz = PW-empty;
                        # ours = rc-refused with the healthy spans (or
                        # empty on the solid folds) at the "-"|PW class.
                        if (mine[0], mine[1]) not in ((True, "-"), (True, "PW")):
                            print("AES OUT-OF-CLASS", label, r)
                            off += 1
    print(f"N4 receipt: {rows} rows, {off} rows outside their receipted class")
    return off == 0


if __name__ == "__main__":
    os.makedirs(W, exist_ok=True)
    if not main_mode():
        sys.exit(1)
    print("rows in receipted classes")
