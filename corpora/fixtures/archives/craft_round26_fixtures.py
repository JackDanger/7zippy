#!/usr/bin/env python3
"""Round-26 fixture: the AES+BCJ+LZMA nosolid pack-flip walk-continuation craft.

Committed this round (crafted by 7zz 23.01 on this box, password `pw`
the payloads are the in-test recipe below):

  r26_aes_bcj_lzma_pack_flip.7z
      7zz a -y -mhc=off -ms=off -mf=BCJ -m0=lzma:d=64k -ppw
      over (f0 114 textual / f2 4000 random / f1 0 / f3 0)
      4518 bytes total; pack region [32, 4208) over two folders:
      block0 = f0's pack [32, 144), block1 = f2's pack [144, 4208).
      f1/f3 ride as 0-byte members (the nosolid shape keeps them
      folderless). Error face (round-26, both 7zz builds row-for-row):
      a member's encrypted pack refuses their canned
      `Data Error in encrypted file. Wrong password? : fN` line with the
      WALK CONTINUING — the healthy folders and both 0-byte members
      land regardless of the failed folder's position; rc 2
      (25.01 rc 255 same class). Ours matches row-for-row at rc +
      member-count parity (rc 1 = the standing convention); the
      D60/D65 faces (a failing LZMA1 member's delivered span and the
      inner-vs-canned wording) ride their receipted families — the
      round-26 receipt's divergent row
      `/tmp/e17/bad_11_137_flip826_x.7z` sits in exactly this class
      (ours f2 at the full declared span, theirs at the dicPos write
      line, both refusals, both walking).

The craft geometry is byte-stable under the recipe; the sweep re-derives
(member pack offsets) from `7zz l -slt`, so a re-craft needs no hand
edit. Regen: run this script with --craft.
"""
import os
import subprocess
import struct
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ZZ23 = "/usr/local/bin/7zz"


def craft():
    src = "/tmp/r26craft/src"
    subprocess.run(["rm", "-rf", "/tmp/r26craft"], check=True)
    os.makedirs(src, exist_ok=True)
    with open(f"{src}/f0", "wb") as fh:
        fh.write(b"the lazy dog repeats here\n ABCDEFGHIJKLMNOPQRSTUVWXYZ"
                 b" abcdefghijklmnopqrstuvwxyz 0123456789 \n the quick brown fox\n")
    with open(f"{src}/f2", "wb") as fh:
        fh.write(os.urandom(4000))
    open(f"{src}/f1", "wb").write(b"")
    open(f"{src}/f3", "wb").write(b"")
    arc = os.path.join(HERE, "r26_aes_bcj_lzma_pack_flip.7z")
    if os.path.exists(arc):
        os.remove(arc)
    subprocess.run([ZZ23, "a", "-y", "-mhc=off", "-ms=off", "-mf=BCJ",
                    "-m0=lzma:d=64k", "-ppw", arc,
                    f"{src}/f0", f"{src}/f2", f"{src}/f1", f"{src}/f3"],
                   check=True, stdout=subprocess.DEVNULL)
    return arc


if __name__ == "__main__":
    if "--craft" in sys.argv[1:]:
        craft()
        print("crafted r26_aes_bcj_lzma_pack_flip.7z (re-derive offsets via 7zz l -slt)")
    b = open(os.path.join(HERE, "r26_aes_bcj_lzma_pack_flip.7z"), "rb").read()
    assert len(b) == 4518, f"fixture geometry moved: {len(b)}"
    off, size = struct.unpack("<QQ", b[12:28])
    print(f"pack region [32, {32 + off})  end header {size} B at {32 + off}")
    print("block0 = f0 [32, 144); block1 = f2 [144, 4208); f1/f3 = 0-byte folderless members")
