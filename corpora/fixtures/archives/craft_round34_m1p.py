#!/usr/bin/env python3
"""Round-34 M1-P-4 fixtures: the dir-entry APPLY-ORDER crafts (the C2
class, mode-000 pre-existing dirs).

The base archives are 7zz-authored (`7zz a -mx=0` over a temp tree with
dirs `a a/b a/b/c d e` + files `a/b/c/g`="CCCC\\n" and `e/f`="FFFF\\n",
5 bytes each), then this script stamps the five dir attr words
(0x10|0x8000|(0o40000|mode)<<16) to the named octal mode, recomputes the
NextHeader block CRC and the start-header CRC — the craft.py patch shape
from the re-break scratch, byte-stable.

Committed faces:

  r34_m755.7z   the five dirs carry 0o755 — the row's PROMISE driver
  r34_m000.7z   the five dirs carry 0o000 — the formula lands
                (mode|0700)&0777&~umask = 0o700 under any umask (the
                mode-0 face lands 700 rows in the round-33 law)

The measured law (both 7zz builds, the PRE matrix): 7zz fchmods EVERY
dir entry in entry order BEFORE any member write descends into them, so
a PRE-EXISTING mode-000 dir gets re-applied and the files inside land
rc 0. Ours' streamed route pre-created the member files first, so the
EACCES'd the opens rc 1 with nothing landed (the round-33 C2 class).
The row pins the three faces (f1 OUT/e-000, f2 OUT/a-000-as-ancestor,
f3 OUT/d-000-empty-entry) against both builds.

Regen: `python3 craft_round34_m1p.py` (needs `7zz` on PATH for the base;
the modes and CRCs are applied by this script — no fixture bytes ride
inside it).
"""
import os
import struct
import subprocess
import sys
import tempfile
import zlib

HERE = os.path.dirname(os.path.abspath(__file__))


def build_base(tmp: str) -> str:
    base = os.path.join(tmp, "base.7z")
    tree = os.path.join(tmp, "t")
    os.makedirs(os.path.join(tree, "a/b/c"))
    os.makedirs(os.path.join(tree, "d"))
    os.makedirs(os.path.join(tree, "e"))
    open(os.path.join(tree, "a/b/c/g"), "wb").write(b"CCCC\n")
    open(os.path.join(tree, "e/f"), "wb").write(b"FFFF\n")
    subprocess.run(
        ["7zz", "a", "-bd", "-mx=0", "-mhc=off", base, "."],
        cwd=tree,
        check=True,
        stdout=subprocess.DEVNULL,
    )
    return base


def stamp(src: str, out: str, mode: int) -> None:
    b = bytearray(open(src, "rb").read())
    # scan the END-HEADER span only: the plain (-mhc=off) header holds the
    # attrs block; the dir tokens carry low16 = 0x8010 (unix-extension +
    # DIRECTORY), high = (0o40000|m)<<16 — authored dirs may carry any
    # mode, the token SHAPE pins them
    nho, _nhs = struct.unpack_from("<QQ", b, 12)
    start = 32 + nho
    word = 0x10 | 0x8000 | ((0o40000 | mode) << 16)
    i = start
    k = 0
    while i + 4 <= len(b):
        w = struct.unpack_from("<I", b, i)[0]
        if (w & 0xFFFF) == (0x10 | 0x8000) and (w >> 16) & 0o170000 == 0o40000:
            struct.pack_into("<I", b, i, word)
            k += 1
            i += 4
            continue
        i += 1
    assert k == 5, f"expected the 5 dir attrs, patched {k}"
    off, size = struct.unpack("<QQ", b[12:28])
    h = bytes(b[32 + off : 32 + off + size])
    b[28:32] = struct.pack("<I", zlib.crc32(h))
    b[8:12] = struct.pack("<I", zlib.crc32(bytes(b[12:32])))
    open(out, "wb").write(bytes(b))


def main() -> int:
    tmp = tempfile.mkdtemp(prefix="r34craft-")
    base = build_base(tmp)
    stamp(base, os.path.join(HERE, "r34_m755.7z"), 0o755)
    stamp(base, os.path.join(HERE, "r34_m000.7z"), 0o000)
    for name in ("r34_m755.7z", "r34_m000.7z"):
        print(name, os.path.getsize(os.path.join(HERE, name)))
    return 0


if __name__ == "__main__":
    sys.exit(main())
