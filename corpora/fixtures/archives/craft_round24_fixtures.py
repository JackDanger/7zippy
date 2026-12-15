#!/usr/bin/env python3
"""Round-24 (c) fixture set: the BCJ2 sub-stream dead-tail flip crafts.

Committed this round (both 7zz-built, `mmt=1`; mtime-free regen commands —
the payloads are this box's /tmp/r24a/b3w/src set, byte-verified there; the
flip OFFSETS below assume these geometries and need re-deriving only when
the payloads change):

  r24_bcj2_solid_mixed.7z
      7zz a -t7z -mhc=off -m0=BCJ2 -m1=LZMA:d=64k -m2=LZMA:d=64k
            -m3=LZMA:d=64k -mb0:1 -mb0s1:2 -mb0s2:3 -ms=on
            over (a.exe 41000 / b.dll 12345 / c.bin 2500 / d.txt 1600)
      pack sizes [40925, 401, 1104, 4026]; the pack region starts at 32.
      s3 = [42462, 46488): last byte 46,487, second-to-last 46,486.
  r24_bcj2_nosolid_mixed.7z
      the same args with -ms=off: four BCJ2 folders (one per member).
      pack sizes [29757, 301, 1003, 2992, 9415, 94, 129, 931, 1965, 30,
      12, 236, 31, 5, 5, 5]; s8 starts 44,654 (last byte 46,618),
      s12 starts 46,897 (last byte 46,920), s4 starts 34,085
      (last byte 43,499).

The r24 battery flips are XOR 0x02/0xff in-test at:
  solid s3: 46,487 (the silent-accept class rows), 46,486 (the rc-parity
            residual-wording row).
  nosolid s4/s8/s12: each stream's last byte (43,499 / 46,618 / 46,920)
            plus the second-to-last rows.

The measured law (round-24 r24-c, both 7zz builds row-for-row): a
sub-stream byte the BCJ2 mixer never consumes must still satisfy the
reference RC finish's trailing fold — the flipped dead byte refuses
Data Error even when the decoded output stays byte-perfect. Both engines
deliver every member's full span on the refusal. Ours accepted the class
rc=0 pre-fix (the LZMA1 streamed walk skimmed the fold); the sibling r24
land adds the LZMA2 route's trailing-fold law (round-10 C2) to the LZMA1
streamed entry.

Whole-family sweep: scripts/r24bcj2_lastbyte.py.
Regen (this box's geometry): run this script with --craft to rebuild the
two archives into corpora/fixtures/archives from the payload recipe.
"""
import hashlib, os, struct, subprocess, sys, zlib, random

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
Z23 = "/usr/local/bin/7zz"


def sh(a, **k):
    return subprocess.run(a, capture_output=True, text=True, timeout=120, **k)


def craft(d):
    os.makedirs(d, exist_ok=True)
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

    open(f"{d}/a.exe", "wb").write(exe(41000))
    open(f"{d}/b.dll", "wb").write(exe(12345))
    open(f"{d}/c.bin", "wb").write(exe(2500))
    open(f"{d}/d.txt", "wb").write(b"zz line\n" * 200)
    out = {}
    for var, va in (("solid", ["-ms=on"]), ("nosolid", ["-ms=off"])):
        arc = os.path.join(HERE, f"r24_bcj2_{var}_mixed.7z")
        if os.path.exists(arc):
            os.remove(arc)
        sh([Z23, "a", arc, "-mhc=off", "-m0=BCJ2", "-m1=LZMA:d=64k",
            "-m2=LZMA:d=64k", "-m3=LZMA:d=64k", "-mb0:1", "-mb0s1:2",
            "-mb0s2:3"] + va + ["a.exe", "b.dll", "c.bin", "d.txt"], cwd=d)
        out[f"r24_bcj2_{var}_mixed.7z"] = arc
    return out


def sha(p):
    return hashlib.sha256(open(p, "rb").read()).hexdigest()


if __name__ == "__main__":
    if len(sys.argv) > 1 and sys.argv[1] == "--craft":
        import tempfile
        with tempfile.TemporaryDirectory() as d:
            for name, arc in craft(d).items():
                print(f"{name} {sha(arc)}")
    for name in ("r24_bcj2_solid_mixed.7z", "r24_bcj2_nosolid_mixed.7z"):
        p = os.path.join(HERE, name)
        print(f"{name} {sha(p) if os.path.exists(p) else 'MISSING'}")
