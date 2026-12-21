#!/usr/bin/env python3
"""Round-35 M1-P-5 fixtures: the dir-entry APPLY-ORDER escape faces.

The writer embeds the re-break scratch's minimal 7z writer (`c7.py`
shape): one Copy folder, plain header, entries in the GIVEN order —
order is the whole point of these faces.

Faces:

  r35_lsub.7z     entries L (dir 777), L/sub (dir 777), L/sub/f (file
                  644, "inner") — the OUT/L -> VIC chain shape: VIC/sub
                  pre-existing 700 must come out of ours' refusing run
                  EXACTLY as found (the #229 pre-pass fchmodatted it
                  through the link before refusing; the ae9602c face
                  never carried that side effect).
  r35_de777y.7z   entries d (777), d/e (777), d/e/y (file 644, "YYYY")
                  + OUT/d -> V with V/e pre-existing 700: ours refuses
                  the parent-escape FILE face and leaves V/e at 700.
  r35_de777.7z    entries d (777), d/e (777), no files — the no-stream
                  keep: 7zz follows the link and lands V/e at the
                  formula mode rc 0; ours mirrors (the searchable
                  pre-existing-dir face UNTOUCHED by the escape gate).
  r35_de777x.7z   entries d (777), d/e (777), x (file 644, "XXXX") —
                  the streamed keep matching de777's landing face with
                  the one in-OUT file member landing.

Regen: `python3 craft_round35_m1p5.py` — byte-stable (every byte rides
this script; the entries, modes and CRCs are explicit).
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
    """ents: (kind 'd'|'f', name, mode_octal, content_bytes); the given
    order is the archive's entry order."""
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
        "r35_lsub.7z": [
            ("d", "L", 0o777, b""),
            ("d", "L/sub", 0o777, b""),
            ("f", "L/sub/f", 0o644, b"inner\n"),
        ],
        "r35_de777y.7z": [
            ("d", "d/e", 0o777, b""),
            ("f", "d/e/y", 0o644, b"YYYY\n"),
        ],
        "r35_de777.7z": [
            ("d", "d/e", 0o777, b""),
        ],
        "r35_de777x.7z": [
            ("d", "d/e", 0o777, b""),
            ("f", "x", 0o644, b"XXXX\n"),
        ],
    }
    for name, ents in jobs.items():
        out = os.path.join(HERE, name)
        write_c7(out, ents)
        print(name, os.path.getsize(out))
    return 0


if __name__ == "__main__":
    sys.exit(main())
