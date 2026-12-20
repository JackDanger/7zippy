#!/usr/bin/env python3
"""Round-28 fixtures: the K4 dir-safety name family.

Committed this round (crafted by the pass-30 grammar builder — a plain
Copy-coder single-folder archive per name; each member carries a 2-byte
payload except the `@dir` entry which is an attribute-only folder row):

  r28_k4_sub_slash.7z   member `sub/`   (a file whose name ends in `/`)
  r28_k4_sub_dot.7z     member `sub/.`
  r28_k4_sub_dir.7z     member `sub`    (a true directory entry, `@dir`)
  r28_k4_sub_file.7z    member `sub`    (a plain file, no name geometry hood)
  r28_k4_d_slash.7z     member `d/`

The measured law (round-28 K4, both 7zz builds row-for-row; a fresh OUT
seeded with `precious.txt` and `sub/p2`):
  `sub/`, `sub/.` and `d/`: rc 0 and the payload rides the reference's
    `_` placeholder inside the named directory (`OUT/sub/_`, `OUT/d/_`);
    `sub/p2` and `precious.txt` stay where they are.
  the `sub` directory entry: rc 0, nothing deleted (`sub/p2` intact).
  the `sub` plain file over the NON-EMPTY `OUT/sub`: 7zz refuses with the
    canned `Cannot delete output folder : errno=39 : Directory not empty`
    (rc 2; rc 255 at their interactive prompt without `-y`) and deletes
    nothing. Ours used to `remove_dir_all` the directory (the data-loss
    class) at rc 0; post-fix ours refuses with the same wording at the
    standing rc-1 convention.

The zero-name craft (`printf hi | 7zz a -si s.7z`) rides the B1 law's own
fixture (r27_empty_member_name.7z); the archive-basename alias (the
pass-25 K1 shape) lands as its own slate.
"""
import os
import struct
import subprocess
import sys
import zlib

HERE = os.path.dirname(os.path.abspath(__file__))


def num(v):
    for n in range(8):
        if v < (1 << (7 * (n + 1))):
            first = (0xFF << (8 - n)) & 0xFF
            hi = v >> (8 * n)
            return bytes([first | hi]) + v.to_bytes(8, "little")[:n]
    return b"\xff" + v.to_bytes(8, "little")


def bits(bl):
    out = bytearray((len(bl) + 7) // 8)
    for i, b in enumerate(bl):
        if b:
            out[i // 8] |= 0x80 >> (i % 8)
    return bytes(out)


def craft(out, items):
    streams = [c.encode() for n, c in items if not c.startswith("@")]
    pack = b"".join(streams)
    h = bytearray(b"\x01")
    if streams:
        h += b"\x04"
        h += b"\x06" + num(0) + num(len(streams)) + b"\x09" + b"".join(num(len(s)) for s in streams) + b"\x00"
        h += b"\x07\x0b" + num(len(streams)) + b"\x00"
        for s in streams:
            h += b"\x01\x01\x00"
        h += b"\x0c" + b"".join(num(len(s)) for s in streams)
        h += b"\x0a\x01" + b"".join(struct.pack("<I", zlib.crc32(s)) for s in streams)
        h += b"\x00\x00"
    h += b"\x05" + num(len(items))
    empty = [c.startswith("@") for n, c in items]
    if any(empty):
        e = bits(empty)
        h += b"\x0e" + num(len(e)) + e
        ef = [c == "@empty" for n, c in items if c.startswith("@")]
        e2 = bits(ef)
        h += b"\x0f" + num(len(e2)) + e2
    nm = b"\x00" + b"".join(n.encode("utf-16-le") + b"\x00\x00" for n, c in items)
    h += b"\x11" + num(len(nm)) + nm
    at = b""
    for n, c in items:
        a = 0x10 | 0x8000 | (0o40755 << 16) if c == "@dir" else 0x20 | 0x8000 | (0o100644 << 16)
        at += struct.pack("<I", a)
    h += b"\x15" + num(2 + len(at)) + b"\x01\x00" + at
    h += b"\x00\x00"
    h = bytes(h)
    sh = struct.pack("<QQI", len(pack), len(h), zlib.crc32(h))
    data = b"7z\xbc\xaf\x27\x1c\x00\x04" + struct.pack("<I", zlib.crc32(sh)) + sh + pack + h
    with open(out, "wb") as fh:
        fh.write(data)


FAMILY = [
    ("r28_k4_sub_slash.7z", [("sub/", "hi")]),
    ("r28_k4_sub_dot.7z", [("sub/.", "hi")]),
    ("r28_k4_sub_dir.7z", [("sub", "@dir")]),
    ("r28_k4_sub_file.7z", [("sub", "hi")]),
    ("r28_k4_d_slash.7z", [("d/", "hi")]),
]

SIZES = {
    "r28_k4_sub_slash.7z": 84,
    "r28_k4_sub_dot.7z": 86,
    "r28_k4_sub_dir.7z": 62,
    "r28_k4_sub_file.7z": 82,
    "r28_k4_d_slash.7z": 80,
}


if __name__ == "__main__":
    if "--craft" in sys.argv[1:]:
        for name, items in FAMILY:
            craft(os.path.join(HERE, name), items)
            print(f"crafted {name}")
    for name, _ in FAMILY:
        data = open(os.path.join(HERE, name), "rb").read()
        assert len(data) == SIZES[name], f"{name} moved: {len(data)} != {SIZES[name]}"
    print("the K4 family geometry is pinned")
