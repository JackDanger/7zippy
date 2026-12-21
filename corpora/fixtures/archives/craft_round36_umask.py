#!/usr/bin/env python3
"""Round-36 M1-P-7 fixture: the 777-headed dir craft.

r36_m777.7z — the round-34 base (7zz `-mx=0 -mhc=off` over dirs `a
a/b a/b/c d e` + files `a/b/c/g`="CCCC\\n" and `e/f`="FFFF\\n") with the
five dir attr words stamped 0o777: the face drive for the umask
boundary rows (the m755/m000 stages ride round-34's craft; this one
stamps the open mode so a 077 umask user reads the (777|700)&~077=700
formulation and a 000 user the 777 one — the M1-P-7 probeless-umask
law's observable).

Regen: `python3 craft_round36_umask.py` (needs `7zz` on PATH for the
base; stamping and the CRCs are explicit here).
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
    # scan the END-HEADER span (the -mhc=off plain header): the dir
    # tokens carry low16 = 0x8010 (unix-extension + DIRECTORY)
    nho, _nhs = struct.unpack_from("<QQ", b, 12)
    start = 32 + nho
    word = 0x10 | 0x8000 | ((0o40000 | mode) << 16)
    i = start
    k = 0
    nhs = struct.unpack_from("<Q", b, 20)[0]
    end = start + nhs
    while i + 4 <= min(end, len(b)):
        w = struct.unpack_from("<I", b, i)[0]
        if (w & 0xFFFF) == (0x10 | 0x8000) and (w >> 16) & 0o170000 == 0o40000:
            struct.pack_into("<I", b, i, word)
            k += 1
            i += 4
            continue
        i += 1
    assert k == 5, f"expected the 5 dir attrs, patched {k}"
    off, size = struct.unpack_from("<QQ", b, 12)
    h = bytes(b[32 + off : 32 + off + size])
    b[28:32] = struct.pack("<I", zlib.crc32(h))
    b[8:12] = struct.pack("<I", zlib.crc32(bytes(b[12:32])))
    open(out, "wb").write(bytes(b))


def main() -> int:
    tmp = tempfile.mkdtemp(prefix="r36craft-")
    base = build_base(tmp)
    stamp(base, os.path.join(HERE, "r36_m777.7z"), 0o777)
    print("r36_m777.7z", os.path.getsize(os.path.join(HERE, "r36_m777.7z")))
    return 0


if __name__ == "__main__":
    sys.exit(main())
