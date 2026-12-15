#!/usr/bin/env python3
"""Round-24 (c) standing sweep — the BCJ2 sub-stream dead-tail class, row-for-row vs 7zz 23.01 + 25.01.

The family: 7zz-authored `-mf=BCJ2` archives (solid + each-member folders;
the {LZMA, LZMA2} main branch pair) with flips at each sub-stream's last
two bytes and the offsets near the pack head. The measured law (both 7zz
builds row-for-row): a sub-stream byte the mixer never consumes must
satisfy the reference RC finish's trailing fold — the flipped dead byte
refuses Data Error even though the decoded output stays byte-perfect, and
both engines deliver every member's full span on the refusal. Ours
accepted the class rc=0 pre-fix; the sibling r24 land (the LZMA1 streamed
walk's trailing fold — the LZMA2 route's round-10 C2 law) closes it.

Residual wording faces (NOT this script's close metric — rc + delivered
file sets match rs-for-row): 7zz's per-member `Data Error : #N` naming and
`DATA,CRC` composite labels versus ours' single-line LZMA wording — the
round-16/17 wording-family close.

Usage: python3 scripts/r24bcj2_lastbyte.py [solid|nosolid|all]
Paths: 7zz at /usr/local/bin/7zz and /tmp/adv/bin25/7zz (vendor fallback);
the lane binary at target/release/7zippy (run from the repo root or the
hof builds first); work dirs under /tmp/r24bcj2.
"""
import os, subprocess, shutil, struct, zlib, random, sys, re

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OURS = os.path.join(ROOT, "target", "release", "7zippy")
Z23 = "/usr/local/bin/7zz"
Z25 = "/tmp/adv/bin25/7zz"
if not os.path.exists(Z25):
    Z25 = os.path.join(ROOT, "..", "7zippy", "vendor", "bin", "7zz")
W = "/tmp/r24bcj2"


def sh(a, **k):
    return subprocess.run(a, capture_output=True, text=True, stdin=subprocess.DEVNULL, timeout=120, **k)


def split(b):
    off, size = struct.unpack("<QQ", b[12:28])
    return bytes(b[:32 + off]), bytes(b[32 + off:32 + off + size])


def packsizes(h):
    i = 3
    _, i = rn(h, i)
    ns, i = rn(h, i)
    sz = []
    while h[i] != 0:
        t = h[i]; i += 1
        if t == 9:
            for _ in range(ns):
                v, i = rn(h, i)
                sz.append(v)
        else:
            break
    return sz


def rn(h, i):
    f = h[i]; i += 1; m = 0x80; v = 0
    for k in range(8):
        if f & m == 0:
            return v | (f & (m - 1)) << (8 * k), i
        v |= h[i] << (8 * k); i += 1; m >>= 1
    return v, i


def cls(t):
    c = []
    for k, p in (("UNSUP", "Unsupported Method|unsupported"),
                 ("DATA", "Data Error|corrupt|distance|window|range coder|can't decompress"),
                 ("CRC", "CRC Failed|CRC-FAILED|CRC mismatch|crc"),
                 ("HDR", "Headers Error|truncat"), ("PW", "password|Wrong"),
                 ("OPEN", "Cannot open|Can not open|not open|Is not archive")):
        if re.search(p, t, re.I):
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


def corpus():
    src = os.path.join(W, "src"); os.makedirs(src, exist_ok=True)
    rnd = random.Random(4242)

    def exe(n):
        b = bytearray()
        while len(b) < n:
            r = rnd.random()
            if r < 0.2:
                b += b"\xe8" + struct.pack("<i", rnd.randint(-70000, 90000))
            elif r < 0.3:
                b += b"\xe9" + struct.pack("<i", rnd.randint(-300, 300))
            elif r < 0.38:
                b += b"\x0f\x84" + struct.pack("<i", rnd.randint(-900, 900))
            else:
                b += rnd.randbytes(rnd.randint(1, 6))
        return bytes(b[:n])

    open(f"{src}/a.exe", "wb").write(exe(41000))
    open(f"{src}/b.dll", "wb").write(exe(12345))
    open(f"{src}/c.bin", "wb").write(exe(2500))
    open(f"{src}/d.txt", "wb").write(b"zz line\n" * 200)
    return src


def sweep(variants=("solid", "nosolid")):
    src = corpus()
    toolkit = ("23", "25", "o")
    tot = bad = word = 0
    for main in ("LZMA", "LZMA2"):
        for var in variants:
            base = os.path.join(W, f"{main}{var}.7z")
            args = ["-mhc=off", "-m0=BCJ2", "-m1=LZMA:d=64k", "-m2=LZMA:d=64k",
                    "-m3=LZMA:d=64k", "-mb0:1", "-mb0s1:2", "-mb0s2:3"]
            if var == "solid":
                args.append("-ms=on")
            else:
                args.append("-ms=off")
            if main == "LZMA2":
                args = [a if a != "-m1=LZMA:d=64k" else "-m1=LZMA2:d=64k" for a in args]
            r0 = sh([Z23, "a", base] + args + ["a.exe", "b.dll", "c.bin", "d.txt"], cwd=src)
            assert r0.returncode == 0, r0.stderr
            raw = open(base, "rb").read()
            _, h = split(raw)
            ps = packsizes(h)
            starts = [32 + sum(ps[:i]) for i in range(len(ps))]
            for si in range(len(ps)):
                for o in (ps[si] - 1, ps[si] - 2):
                    for x in (0x02, 0xFF):
                        b = bytearray(raw)
                        b[starts[si] + o] ^= x
                        arc = os.path.join(W, "f.7z")
                        open(arc, "wb").write(bytes(b))
                        r = {t: run(t, arc, os.path.join(W, f"d_{t}")) for t in toolkit}
                        tot += 1
                        ref = r["23"]
                        agree25 = r["25"][0] == ref[0] and r["25"][1] == ref[1] and r["25"][2] == ref[2]
                        if r["o"][0] != ref[0] or r["o"][2] != ref[2]:
                            bad += 1
                            print("RC/FS-DIV", main, var, si, o, hex(x), r)
                        elif not agree25:
                            bad += 1
                            print("REF-A25-DIV", main, var, si, o, hex(x), r)
                        elif r["o"][1] != ref[1]:
                            word += 1
    print(f"dead-tail sweep: {tot} rows, {bad} rc/file-set divergences, "
          f"{word} wording-only residuals (the wording-family close)")
    return bad == 0


if __name__ == "__main__":
    mode = sys.argv[1] if len(sys.argv) > 1 else "all"
    os.makedirs(W, exist_ok=True)
    if mode in ("solid", "all"):
        if not sweep(("solid",)):
            sys.exit(1)
    if mode in ("nosolid", "all"):
        if not sweep(("nosolid",)):
            sys.exit(1)
    print("0-div on the close metric")
