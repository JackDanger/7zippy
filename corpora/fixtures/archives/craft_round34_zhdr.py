#!/usr/bin/env python3
"""Round-34 M1-A-4 fixture craft: the zero-size-end-header faces.

The measured 7zz law (23.01 + 25.01 row-for-row on this box): the
zero-size end header IS the signature-only archive only at offset 0.
Any other offset plants bytes between the start header and the position
the size-0 header claims, so the file IS NOT an archive — 7zz answers
`Cannot open the file as [7z] archive` (their rc 2) with the bytes
intact, both on the rebuild face and the read face. Ours read all the
nonzero-offset faces as the EMPTY archive pre-fix (rc 0, 0 files), so
the `a` face truncated them (1192 B of text -> 96 B lost).

Faces (all committed, all byte-pinned in the row):

  r34_zhdr_doc.7z    1192 B: synthesized 32 B start header with
                     NextHeaderOffset=1160, NextHeaderSize=0,
                     NextHeaderCRC=0 + 1160 B of user text after it
                     (the craft the re-break measured on a doc — the
                     offset lands at EOF-32 and STILL refuses, because
                     the bytes between the start header and the claimed
                     position stand between).
  r34_zhdr_multi.7z  18472 B: the r33a_cat2 real archive body with its
                     header fields patched to nho=len-32, nhs=0,
                     NextHeaderCRC=0 (StartHeaderCRC recomputed) — the
                     whole multi-member body rides between.
  r34_zhdr_emptyN.7z 48 B: nho=16, nhs=0 + 16 B of filler.
  r34_zhdr_off1.7z   33 B: nho=1, nhs=0 + 1 B of filler.
  r34_zhdr_crc.7z    32 B: nho=0, nhs=0, NextHeaderCRC=0xdeadbeef (the
                     CLASSES SPLIT face: 7zz 23.01 accepts and appends
                     (their rc 0), 7zz 25.01 refuses rc 2; ours takes
                     the refuse side at the CRC-literal check and
                     answers the standing rc 1 — recorded boundary,
                     no action).
  r34_zhdr_short.7z  132 B: nho=1000 (past EOF; the truncation face)
                     + 100 B filler. Refuses both builds and ours.
  r34_zhdr_huge.7z   132 B: nho=2^64-32 (the u64-wrapped claim)
                     + 100 B filler. Refuses both builds and ours.
  r34_empty32.7z     32 B: the offset-0 signature-only archive (nho=0,
                     nhs=0, NextHeaderCRC=0) — the keep control: the
                     real empty archive stays the empty archive (ours
                     rebuild face rc 0, 7zz appends rc 0 across both
                     builds; the law refuses only the OFFSET!=0 shapes).

Regen: python3 craft_round34_zhdr.py (writes each face into this
directory; the geometry is byte-stable — every field is set explicitly
and both header CRCs are recomputed, no fixture bytes ride the script).
"""
import os
import struct
import sys
import zlib

SIG = b"7z\xbc\xaf\x27\x1c"
VERSION = b"\x00\x04"
HERE = os.path.dirname(os.path.abspath(__file__))


def craft_header(nho: int, nhs: int, nhcrc: int, body: bytes) -> bytes:
    """Build a start header over `body` (NextHeaderOffset/Size/CRC fields
    explicit; StartHeaderCRC recomputed over bytes 12..32)."""
    b = bytearray(32)
    b[0:6] = SIG
    b[6:8] = VERSION
    struct.pack_into("<QQ", b, 12, nho, nhs)
    struct.pack_into("<I", b, 28, nhcrc)
    struct.pack_into("<I", b, 8, zlib.crc32(bytes(b[12:32])))
    return bytes(b) + body


def patch_fields(path: str, out: str, nho: int, nhs: int, nhcrc: int) -> None:
    b = bytearray(open(path, "rb").read())
    struct.pack_into("<QQ", b, 12, nho, nhs)
    struct.pack_into("<I", b, 28, nhcrc)
    struct.pack_into("<I", b, 8, zlib.crc32(bytes(b[12:32])))
    open(out, "wb").write(bytes(b))


def main() -> int:
    text = b"".join(b"r34 zhdr doc line %03d: the precious text survives\n" % i for i in range(40))
    out = lambda name: os.path.join(HERE, name)  # noqa: E731
    # 1192 = 32 + 1160 user-text bytes; offset lands at EOF-32 exactly.
    open(out("r34_zhdr_doc.7z"), "wb").write(craft_header(1160, 0, 0, text[:1160]))
    # the real-archive-body face: the r33a_cat2 body rides behind an nhs-0
    # header claiming EOF-32
    patch_fields(os.path.join(HERE, "r33a_cat2.7z"), out("r34_zhdr_multi.7z"),
                 os.path.getsize(os.path.join(HERE, "r33a_cat2.7z")) - 32, 0, 0)
    # the small offset shapes
    open(out("r34_zhdr_emptyN.7z"), "wb").write(craft_header(16, 0, 0, b"N" * 16))
    open(out("r34_zhdr_off1.7z"), "wb").write(craft_header(1, 0, 0, b"o"))
    # the documented SPLIT face: offset 0, size 0, nonzero NextHeaderCRC
    open(out("r34_zhdr_crc.7z"), "wb").write(craft_header(0, 0, 0xDEADBEEF, b""))
    # the keeps: offset past EOF, and the 2^64-32 offset
    open(out("r34_zhdr_short.7z"), "wb").write(craft_header(1000, 0, 0, b"S" * 100))
    open(out("r34_zhdr_huge.7z"), "wb").write(craft_header(0xFFFFFFFFFFFFFFE0, 0, 0, b"H" * 100))
    # the offset-0 keep control: the signature-only archive
    open(out("r34_empty32.7z"), "wb").write(craft_header(0, 0, 0, b""))
    for name in sorted(os.listdir(HERE)):
        if name.startswith("r34_"):
            print(name, os.path.getsize(os.path.join(HERE, name)))
    return 0


if __name__ == "__main__":
    sys.exit(main())
