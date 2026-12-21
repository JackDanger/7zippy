#!/usr/bin/env python3
"""Round-35 M1-P-6 fixtures: the keep-going (C2) faces.

The writer embeds the re-break scratch's minimal order-keeping 7z
writer (the c7.py shape — one Copy folder, plain header, entries in the
GIVEN order; `rev` deliberately orders the dirs child-before-parent,
the shape that made 7zz's own dir re-apply walk fail top-down).

  r35_rev.7z    dirs a/b/c, a/b, a, d, e (0o755) + files a/b/c/g
                ("CCCC") and e/f ("FFFF"). With OUT/a and OUT/a/b
                pre-existing 000: 7zz 23/25 keeps going — the per-member
                ERROR lines print, e/f LANDS, a re-applies to 755, their
                a/b entry re-apply EACCES'd before their a chmod (their
                a/b stays 0, an op-order boundary ours does not carry:
                our pre-pass chmods a first, so our a/b re-apply reads
                755, the formula's own rule) — theirs rc 2 with
                warnings, ours rc 1 with the same landed bytes.
  r35_fonly.7z  the stock no-dir-entry shape: files a/b/c/g ("CCCC")
                and e/f ("FFFF") only. With OUT/a at 000: 7zz lands e/f
                (rc 2), ours rc 1 with e/f landed.

Regen: `python3 craft_round35_m2.py` — byte-stable (all bytes ride this
script; the entries, modes and CRCs are explicit).
"""
import os
import struct
import sys
import zlib

HERE = os.path.dirname(os.path.abspath(__file__))


def num(v):
    for n in range(9):
        if n == 8:
            return b"\xff" + struct.pack("<Q", v)
        if v < (1 << (7 * (n + 1))):
            mask = (0xFF << (8 - n)) & 0xFF
            return bytes([mask | (v >> (8 * n))]) + v.to_bytes(8, "little")[:n]


def bits(bs):
    out = bytearray((len(bs) + 7) // 8)
    for i, b in enumerate(bs):
        if b:
            out[i // 8] |= 0x80 >> (i % 8)
    return bytes(out)


def write_c7(out, ents):
    streams = [e for e in ents if e[0] == "f" and e[3]]
    pack = b"".join(e[3] for e in streams)
    h = bytearray(b"\x01")
    if streams:
        h += b"\x04"
        h += b"\x06" + num(0) + num(1) + b"\x09" + num(len(pack)) + b"\x00"
        h += (
            b"\x07\x0b"
            + num(1)
            + b"\x00"
            + num(1)
            + b"\x01\x00"
            + b"\x0c"
            + num(len(pack))
            + b"\x00"
        )
        h += b"\x08\x0d" + num(len(streams))
        if len(streams) > 1:
            h += b"\x09" + b"".join(num(len(e[3])) for e in streams[:-1])
        h += b"\x0a\x01" + b"".join(
            struct.pack("<I", zlib.crc32(e[3])) for e in streams
        )
        h += b"\x00\x00"
    h += b"\x05" + num(len(ents))
    empty = [not (e[0] == "f" and e[3]) for e in ents]
    if any(empty):
        v = bits(empty)
        h += b"\x0e" + num(len(v)) + v
        ef = [ents[i][0] != "d" for i in range(len(ents)) if empty[i]]
        if any(ef):
            v2 = bits(ef)
            h += b"\x0f" + num(len(v2)) + v2
    names = b"\x00" + b"".join(e[1].encode("utf-16-le") + b"\x00\x00" for e in ents)
    h += b"\x11" + num(len(names)) + names
    attrs = b"\x01\x00"
    for kind, _name, mode, _data in ents:
        ft = 0o040000 if kind == "d" else 0o100000
        attrs += struct.pack(
            "<I", (0x10 if kind == "d" else 0x20) | 0x8000 | ((ft | mode) << 16)
        )
    h += b"\x15" + num(len(attrs)) + attrs + b"\x00\x00"
    h = bytes(h)
    tail = struct.pack("<QQI", len(pack), len(h), zlib.crc32(h))
    open(out, "wb").write(
        b"7z\xbc\xaf\x27\x1c\x00\x04" + struct.pack("<I", zlib.crc32(tail)) + tail + pack + h
    )


def main():
    jobs = {
        "r35_rev.7z": [
            ("d", "a/b/c", 0o755, b""),
            ("d", "a/b", 0o755, b""),
            ("d", "a", 0o755, b""),
            ("d", "d", 0o755, b""),
            ("d", "e", 0o755, b""),
            ("f", "a/b/c/g", 0o644, b"CCCC"),
            ("f", "e/f", 0o644, b"FFFF"),
        ],
        "r35_fonly.7z": [
            ("f", "a/b/c/g", 0o644, b"CCCC"),
            ("f", "e/f", 0o644, b"FFFF"),
        ],
    }
    for name, ents in jobs.items():
        out = os.path.join(HERE, name)
        write_c7(out, ents)
        print(name, os.path.getsize(out))
    return 0


if __name__ == "__main__":
    sys.exit(main())
