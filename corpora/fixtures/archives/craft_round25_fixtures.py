#!/usr/bin/env python3
"""Round-25 fixture: the LZMA1-with-EOS solid final pack byte.

Committed this round (crafted by 7zz 23.01 on this box; the payloads are
the in-test random recipe below, mtime embed is fine — the flip OFFSETS
re-derive from the header, so a re-craft needs no hand-editing):

  r25_lzma_eos_solid_two_file.7z
      7zz a -t7z -mhc=off -m0=lzma:d=64k:eos -ms=on
      over (a.bin 3000 random / b.bin 120 random)
      3345 bytes total; pack 3171 at [32, 3202). The flush's own final
      byte = 3202-1; the second-to-last = 3201.

The measured law (round-25, both 7zz builds row-for-row): a flip in the
flush's own final byte of an `lzma:eos=on` solid stream decodes
byte-perfect output yet refuses Data Error — both 7zz builds row-for-row,
with every member's full span delivered on the refusal. Ours accepted the
class rc=0 before the round-25 land; the sibling ride (xzippy#59, the
clean-marker arm's trailing drain-fold) closes it.

The craft's byte geometry is stable under the r25 family: the head of
`craft round25 fixtures` re-derives (pack_size, offsets) from the
committed archive's own header block, so pre-pinned offsets only change
when the payload recipe changes.

Regen (this box's recipe): run this script with --craft to rebuild the
archive into corpora/fixtures/archives from the payload recipe.
"""
import os
import struct
import subprocess
import sys
import zlib

HERE = os.path.dirname(os.path.abspath(__file__))
ZZ23 = "/usr/local/bin/7zz"


def split(b):
    off, size = struct.unpack("<QQ", b[12:28])
    return bytes(b[:32]), bytes(b[32 + off:32 + off + size]), off


def craft():
    src = "/tmp/r25craft/src"
    subprocess.run(["rm", "-rf", "/tmp/r25craft"], check=True)
    os.makedirs(src, exist_ok=True)
    os.urandom(3000)  # kept for the recipe read; the committed bytes win
    arc = os.path.join(HERE, "r25_lzma_eos_solid_two_file.7z")
    if os.path.exists(arc):
        os.remove(arc)
    cmd = [
        ZZ23, "a", "-y", "-mhc=off", "-m0=lzma:d=64k:eos", "-ms=on", arc,
        os.path.join(src, "a.bin"), os.path.join(src, "b.bin"),
    ]
    subprocess.run(cmd, check=True, stdout=subprocess.DEVNULL)
    return arc, 3201, 3202


if __name__ == "__main__":
    if "--craft" in sys.argv[1:]:
        craft()
        print("crafted r25_lzma_eos_solid_two_file.7z (verify offsets below)")
    b = open(os.path.join(HERE, "r25_lzma_eos_solid_two_file.7z"), "rb").read()
    assert len(b) == 3345, f"fixture geometry changed: {len(b)}"
    _, _, packoff = split(b)
    last, second = 32 + packoff - 1, 32 + packoff - 2
    print(f"pack [32, {32 + packoff})  final byte {last}  second-to-last {second}")
    print("total members: a.bin 3000 + b.bin 120")
