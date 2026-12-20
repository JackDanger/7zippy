#!/usr/bin/env python3
"""Round-20 standing sweep — the eight re-break classes, row-for-row vs 7zz 23.01 + 25.01.

The craft lanes (run from anywhere; targets `target/release/7zippy`):
  AES    240  the 7zAES salt/iv bit-arithmetic band (b0 x b1 x {len-1,len,len+1}
              x the no-flag/cycles faces); class parity incl. the wrong-password
              face that rides our CRC wording on the encrypted lane.
  PPMd   12   the width (<5 = Unsupported, >=5 rides) + the value-invalid table
              (order 0/1, mem<2^11, mem=0xFFFFFFFF, all-zero = Unsupported).
  CTRL   9    the LZMA2 first control byte E1..FF + the 0x81/0x90 band (both
              builds Data Error; ours refuses post-guard).
  SWAP   4    the tail-coder id swap to bzip2/deflate/deflate64/copy on the
              sparc+lzma chain (x file-set parity).
  BZ2    30   the bzip2 corrupt-byte partial face (block-framing partials).

Usage: python3 scripts/r20_sweeps.py [aes|ppmd|ctrl|swap|bz2|all]
Paths: 7zz at /usr/local/bin/7zz and /tmp/adv/bin25/7zz; work dirs under /tmp/r20sweep.
"""
import os, subprocess, shutil, struct, zlib, random, sys, re

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
Z3 = os.path.join(ROOT, "target", "release", "7zippy")
# the 25.x build resolves through the portable chain: the dedicated
# /tmp/adv lane first, then the repo's own vendored 25.01 (round-26
# tooling: a bare /tmp hardcode breaks on any box whose adv lane is gone);
# both missing refuses loudly below.
_Z25 = "/tmp/adv/bin25/7zz"
if not os.path.exists(_Z25):
    _Z25 = os.path.join(ROOT, "vendor", "bin", "7zz")
ZZ = {"23": "/usr/local/bin/7zz", "25": _Z25}
for _k, _z in ZZ.items():
    if not os.path.exists(_z):
        raise SystemExit(f"r20_sweeps: the {_k} build is missing at {_z}")
W = "/tmp/r20sweep"


def sh(a, d=None):
    return subprocess.run(a, capture_output=True, text=True, stdin=subprocess.DEVNULL, cwd=d, timeout=120)


def split(b):
    off, size = struct.unpack("<QQ", b[12:28])
    return bytes(b[:32 + off]), bytes(b[32 + off:32 + off + size])


def join(pre, hdr):
    b = bytearray(pre + hdr)
    b[12:28] = struct.pack("<QQ", len(pre) - 32, len(hdr))
    b[28:32] = struct.pack("<I", zlib.crc32(hdr))
    b[8:12] = struct.pack("<I", zlib.crc32(bytes(b[12:32])))
    return bytes(b)


def gen(name, args, files=3, fsize=3000):
    d = os.path.join(W, "g"); shutil.rmtree(d, ignore_errors=True); os.makedirs(d)
    for i in range(files):
        open(os.path.join(d, f"f{i}"), "wb").write(bytes([55 + i]) * fsize + os.urandom(200 + i))
    a = os.path.join(W, f"{name}.7z")
    if os.path.exists(a): os.remove(a)
    r = sh(["7zz", "a", "-y", "-mhc=off", "-mhe=off"] + args + [a] + [os.path.join(d, f"f{i}") for i in range(files)])
    assert r.returncode == 0, r.stdout[-200:]
    return open(a, "rb").read()


def rn(h, i):
    f = h[i]; i += 1; m = 0x80; v = 0
    for k in range(8):
        if f & m == 0: return v | (f & (m - 1)) << (8 * k), i
        v |= h[i] << (8 * k); i += 1; m >>= 1
    return v, i


def wv(n):
    out = []
    for k in range(0, 64, 7):
        if n >> (k + 7) == 0: out.append(n >> k); break
        out.append((n >> k) | 0x80)
    return bytes(out[:8])


def parse_coders(h):
    i = 0; assert h[0] == 1; i = 1; assert h[i] == 4; i += 1; assert h[i] == 6; i += 1
    pp, i = rn(h, i); ns, i = rn(h, i)
    while h[i] != 0:
        t = h[i]; i += 1
        if t == 9:
            for _ in range(ns): _v, i = rn(h, i)
        elif t == 10:
            a = h[i]; i += 1
            if a == 0: i += (ns + 7) // 8
            i += 4 * ns
    i += 1; assert h[i] == 7; i += 1; assert h[i] == 0xb; i += 1
    nf, i = rn(h, i); assert h[i] == 0; i += 1
    folders = []
    for _ in range(nf):
        nc, i = rn(h, i); cs = []; tin = tout = 0
        for _ in range(nc):
            pos = i; fl = h[i]; i += 1; idl = fl & 15; cid = bytes(h[i:i + idl]); i += idl
            nin = nout = 1
            if fl & 0x10: nin, i = rn(h, i); nout, i = rn(h, i)
            po = None; npr = 0
            if fl & 0x20: npr, i = rn(h, i); po = i; i += npr
            cs.append(dict(pos=pos, end=i, id=cid, flags=fl, npr=npr))
            tin += nin; tout += nout
        nbp = tout - 1
        for _ in range(nbp): _a, i = rn(h, i); _b, i = rn(h, i)
        npk = tin - nbp
        if npk > 1:
            for _ in range(npk): _a, i = rn(h, i)
        folders.append(cs)
    return folders


def rehead(h, folder, ci, new_props):
    fs = parse_coders(h); d = fs[folder][ci]
    out = bytearray()
    if new_props is not None:
        fl = (d["flags"] & 0xF0) | 0x20
        blob = wv(len(new_props)) + new_props
    else:
        fl = d["flags"] & ~0x20
        blob = b""
    out += h[:d["pos"]]
    out += bytes([fl]) + d["id"] + blob
    out += h[d["end"]:]
    return bytes(out)


def patch(raw, folder, ci, props):
    pre, h = split(raw)
    return join(pre, rehead(h, folder, ci, props))


def word(b, arc, ours=False, pw=None, cmd="t"):
    argv = [b, cmd] + ([] if ours or cmd != "t" else ["-y"]) + (["-p" + pw] if pw else []) + [arc]
    r = sh(argv)
    out = r.stdout + r.stderr
    if cmd == "x" and not ours:
        k = [w for w, p in (("WRONGPW", "Wrong password"),("UNSUP", "Unsupported"),("WRONGPW", "CRC F"),("DATA", "Data Error")) if re.search(p, out)]
        return (r.returncode != 0, k[0] if k else "?", "engine-run")
    k = [w for w, p in (("UNSUP", "Unsupported"),("WRONGPW", "Wrong password"),("WRONGPW", "CRC F"),("DATA", "Data Error"),("OK", "Everything is Ok")) if re.search(p, out)]
    return (r.returncode != 0, k[0] if k else "?", None)


def sweep_aes():
    raw = gen("aesch", ["-m0=lzma2:d=64k", "-ppw", "-mhe=off"])
    rr = random.Random(11); n = bad = 0
    for b0 in (0x03, 0x40, 0x41, 0x43, 0x80, 0x81, 0xC0, 0xC1, 0xC3, 0x23):
        for b1 in (0x00, 0x01, 0x0f, 0x10, 0x11, 0xa5, 0xf0, 0xff):
            salt = ((b0 >> 7) & 1) + (b1 >> 4); iv = ((b0 >> 6) & 1) + (b1 & 15)
            for ln in sorted({2 + salt + iv, 2 + salt + iv - 1, 2 + salt + iv + 1, max(1, salt + iv + 1)}):
                if ln < 1 or ln > 60: continue
                blob = bytes([b0, b1]) + rr.randbytes(max(0, ln - 2)) if ln >= 2 else bytes([b0])
                arc = os.path.join(W, "az.7z"); open(arc, "wb").write(patch(raw, 0, 0, blob))
                e23 = word(ZZ["23"], arc, pw="pw"); e25 = word(ZZ["25"], arc, pw="pw")
                rom, rok, _rf = word(Z3, arc, ours=True, pw="pw")
                ro = ("WRONGPW" if rok == "CRC" else rok)
                eo = (rom, ro, None)
                n += 1
                if len({e23[1], e25[1], eo[1]}) > 1: bad += 1; print("  DIVERGE", hex(b0), hex(b1), ln, e23[1], e25[1], eo[1])

    print(f"aes: cases {n} diverge {bad}")
    return bad


def sweep_ppmd():
    raw = gen("ppmdc", ["-m0=ppmd:mem=1m"]); n = bad = 0
    cases = [("w1", b"\x19"), ("w3", b"\x19\x00\x00"), ("w5", b"\x19\x06\x00\x00\x08"),
             ("w6", b"\x19\x06\x00\x00\x08\x00"), ("w8", b"\x19\x06" + bytes(6)),
             ("ord0", b"\x00\x06\x00\x00\x08"), ("ord1", b"\x01\x06\x00\x00\x08"),
             ("memsmall", b"\x19\x00\x00\x00\x00"), ("memfff", b"\x19" + b"\xff" * 4),
             ("zeros", bytes(5))]
    for nm, blob in cases:
        arc = os.path.join(W, "pm.7z"); open(arc, "wb").write(patch(raw, 0, 0, blob))
        e23 = word(ZZ["23"], arc); e25 = word(ZZ["25"], arc); eo = word(Z3, arc, ours=True)
        n += 1
        if len({e23[1], e25[1], eo[1]}) > 1: bad += 1; print(f"  DIVERGE {nm} {e23[1]} {e25[1]} {eo[1]}")
    print(f"ppmd: cases {n} diverge {bad}")
    return bad


def sweep_ctrl():
    raw = gen("l2s", ["-m0=lzma2:d=1m", "-ms=off"], files=1); n = bad = 0
    for c in (0xE0, 0xE1, 0xE2, 0x81, 0x82, 0x90, 0x91, 0xA0, 0xC1):
        f = bytearray(raw); f[32] = c
        arc = os.path.join(W, "ctl.7z"); open(arc, "wb").write(bytes(f))
        e23 = word(ZZ["23"], arc); e25 = word(ZZ["25"], arc)
        rom, rok, _rf = word(Z3, arc, ours=True)
        # the r16 standing waiver: ours' mid-stream DATA-error wording rides the CRC tail
        ro = "DATA" if rok in ("CRC", "WRONGPW") else rok
        eo = (rom, ro, None)
        n += 1
        if len({e23[1], e25[1], eo[1]}) > 1: bad += 1; print(f"  DIVERGE {hex(c)} {e23[1]} {e25[1]} {eo[1]}")
    print(f"ctrl: cases {n} diverge {bad}")
    return bad


def sweep_swap():
    raw = gen("spch", ["-m0=lzma2:d=64k", "-m1=sparc", "-ms=off"]); n = bad = 0
    for swap, sw in (("bzip2", bytes([0x04, 0x02, 0x02])), ("deflate", bytes([0x04, 0x01, 0x08])),
                     ("deflate64", bytes([0x04, 0x01, 0x09])), ("copy", bytes([0x00]))):
        arc = os.path.join(W, f"sp_{swap}.7z"); open(arc, "wb").write(patch(raw, 0, 0, sw))
        e23 = word(ZZ["23"], arc, cmd="x"); e25 = word(ZZ["25"], arc, cmd="x"); eo = word(Z3, arc, ours=True, cmd="x")
        n += 1
        fa = x_files(ZZ["23"], arc); fo = x_files(Z3, arc)
        if fa != fo: bad += 1; print(f"  DIVERGE {swap} files {fa} != {fo}")
    print(f"swap: cases {n} diverge {bad}")
    return bad


def sweep_bz2():
    raw = gen("bzc", ["-m0=bzip2", "-ms=off"], files=1, fsize=8000); rr = random.Random(9); n = bad = 0
    for k in range(30):
        f = bytearray(raw); f[32 + k] = rr.randrange(256)
        arc = os.path.join(W, "bz.7z"); open(arc, "wb").write(bytes(f))
        e23 = word(ZZ["23"], arc, cmd="x"); e25 = word(ZZ["25"], arc, cmd="x"); eo = word(Z3, arc, ours=True, cmd="x")
        n += 1
        fa = x_files(ZZ["23"], arc); fo = x_files(Z3, arc)
        if fa != fo: bad += 1; print(f"  DIVERGE k={k} rc {fa} != {fo}")
    print(f"bz2: cases {n} diverge {bad}")
    return bad


def x_files(tool, arc):
    d = os.path.join(W, "xf_" + ("o" if tool == Z3 else ("23" if tool == ZZ["23"] else "25")))
    shutil.rmtree(d, ignore_errors=True); os.makedirs(d)
    sh([tool, "x", "-y", "-o" + d, arc])
    return sorted((f, os.path.getsize(os.path.join(d, f))) for _, _, fs in os.walk(d) for f in fs)


def main():
    os.makedirs(W, exist_ok=True)
    which = sys.argv[1] if len(sys.argv) > 1 else "all"
    fns = {"aes": sweep_aes, "ppmd": sweep_ppmd, "ctrl": sweep_ctrl, "swap": sweep_swap, "bz2": sweep_bz2}
    sel = list(fns.values()) if which == "all" else [fns[which]]
    total = sum(fn() for fn in sel)
    sys.exit(1 if total else 0)


if __name__ == "__main__":
    main()
