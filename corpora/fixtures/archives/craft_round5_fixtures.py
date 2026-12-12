#!/usr/bin/env python3
"""Round-5 fixture crafter (7zippy extract lane, S5-S8 classes).

Hand-writes minimal spec-valid 7z archives over the Copy coder (the same
wire layout the round-4 craft script uses, `craft_round4_fixtures.py` —
signature header, packed data, immediate plain end header). Payloads are
fixed arithmetic patterns (byte-exact regens):

    payload[k] = (k * A + B) % 251  per member

Shapes this round (classes from the sonnet re-break #3 S-rows):
  r5_multi_foldercrc.7z   solid 3-Copy folder, folder kCRC defined AND the
                          digests defined for every second stream only —
                          the S7 partial-digest layout (7zz: Everything is
                          Ok; the pre-fix `t` false-failed m2)
  r5_multi_badkcrc.7z     the same layout with the FOLDER kCRC bit-flipped
                          (contradictory guh: digests say ok, folder CRC
                          lies) — the r2c-class row
  r5_multi_kcrc_only.7z   solid 2-Copy folder, folder kCRC (of the good
                          data), NO digests, NO SubStreamsInfo block —
                          the nsbad-class row (S8: 7zz does not consult
                          the folder kCRC here)
  r5_zero_len.7z          [A 1204 B | EMPTY | C 613] folder-CRC'd singles,
                          the zero-length-member endpoint

arisements named after the class; every row's expected verdicts live in
`corpora/fixtures/archives/README.md`.
"""
import os, struct, zlib

def u64num(v):
    if v < 0x80:
        return bytes([v])
    return b'\xff' + struct.pack('<Q', v)

def crc32(b):
    return zlib.crc32(b) & 0xffffffff

def build(path, folders, names, kcrc_flip=0, sub_streams_info=True, corrupt=None):
    """folders: {streams: [bytes], folder_crc: bool|'flip', sub_crc: [bool]}"""
    payload = b''.join(b''.join(f['streams']) for f in folders)
    if corrupt is not None:
        data = bytearray(payload)
        data[corrupt] ^= 0x55
        payload = bytes(data)

    hdr = bytearray(b'\x01\x04')
    hdr += b'\x06' + u64num(0) + u64num(len(folders)) + b'\x09'
    for f in folders:
        hdr += u64num(sum(map(len, f['streams'])))
    hdr += b'\x00'
    hdr += b'\x07\x0b' + u64num(len(folders)) + b'\x00'
    for _ in folders:
        hdr += b'\x01\x01\x00'
    hdr += b'\x0c'
    for f in folders:
        hdr += u64num(sum(map(len, f['streams'])))
    fc = [bool(f['folder_crc']) for f in folders]
    if any(fc):
        hdr += b'\x0a'
        if all(fc):
            hdr += b'\x01'
        else:
            bits = 0
            for i, x in enumerate(fc):
                bits |= (1 << (7 - i)) if x else 0
            hdr += b'\x00' + bytes([bits])
        for f, d in zip(folders, fc):
            if d:
                good = crc32(b''.join(f['streams']))
                val = good if f['folder_crc'] != 'flip' else good ^ 0x55
                hdr += struct.pack('<I', val)
    hdr += b'\x00'
    if sub_streams_info:
        hdr += b'\x08\x0d'
        for f in folders:
            hdr += u64num(len(f['streams']))
        hdr += b'\x09'
        for f in folders:
            for s in f['streams'][:-1]:
                hdr += u64num(len(s))
        dl = []
        for f in folders:
            if len(f['streams']) == 1 and f['folder_crc']:
                continue
            sc = f.get('sub_crc') or [False] * len(f['streams'])
            for s, d in zip(f['streams'], sc):
                dl.append((s, bool(d)))
        if any(d for _, d in dl):
            hdr += b'\x0a'
            defined = [d for _, d in dl]
            if all(defined):
                hdr += b'\x01'
            else:
                bv = bytearray((len(defined) + 7) // 8)
                for i, d in enumerate(defined):
                    if d:
                        bv[i // 8] |= 1 << (7 - i % 8)
                hdr += b'\x00' + bytes(bv)
            for s, d in dl:
                if d:
                    hdr += struct.pack('<I', crc32(s))
        hdr += b'\x00'
    hdr += b'\x00'
    n = sum(len(f['streams']) for f in folders)
    nm = b''.join(x.encode('utf-16le') + b'\0\0' for x in names)
    hdr += b'\x05' + u64num(n) + b'\x11' + u64num(len(nm) + 1) + b'\x00' + nm
    hdr += b'\x00\x00'
    sh = struct.pack('<QQI', len(payload), len(hdr), crc32(bytes(hdr)))
    body = b"7z\xbc\xaf\x27\x1c\x00\x04" + struct.pack('<I', crc32(sh)) + sh + payload + bytes(hdr)
    open(path, 'wb').write(body)
    print(f"wrote {path}: {len(body)} bytes, hdr {len(hdr)}")

def pat(a, b, size):
    return bytes(((i * a + b) % 251) for i in range(size))

A = pat(11, 3, 1204)
B = pat(13, 7, 2017)
C = pat(29, 9, 613)
OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)))

# S7 class: multi-stream folder, folder kCRC defined, digests for streams 0
# and 2 only (m1 carries none). 7zz: Everything is Ok.
build(os.path.join(OUT, 'r5_multi_foldercrc.7z'),
      [dict(streams=[A, B, C], folder_crc=True, sub_crc=[True, False, True])],
      ['r5_m0.bin', 'r5_m1.bin', 'r5_m2.bin'])
# r2c class: the same shape with the folder kCRC bit-flipped.
build(os.path.join(OUT, 'r5_multi_badkcrc.7z'),
      [dict(streams=[A, B, C], folder_crc='flip', sub_crc=[True, False, True])],
      ['r5_m0.bin', 'r5_m1.bin', 'r5_m2.bin'])
# nsbad class: single stream, folder kCRC, NO SubStreamsInfo at all.
build(os.path.join(OUT, 'r5_nsbad.7z'),
      [dict(streams=[A], folder_crc=True)], ['r5_nsbad.bin'],
      sub_streams_info=False)
# r3d class: multi-stream (2), folder kCRC of the good payload, digests
# declared-but-undefined (SubStreamsInfo present for the sizes).
build(os.path.join(OUT, 'r5_multi_kcrc_only.7z'),
      [dict(streams=[A, B], folder_crc=True, sub_crc=[False, False])],
      ['r5_m0.bin', 'r5_m1.bin'])
# Zero-length endpoint: folder-CRC'd singles around an EMPTY member.
build(os.path.join(OUT, 'r5_zero_len.7z'),
      [dict(streams=[A], folder_crc=True),
       dict(streams=[B], folder_crc=True),
       dict(streams=[b''], folder_crc=True),
       dict(streams=[C], folder_crc=True)],
      ['r5_m0.bin', 'r5_m1.bin', 'r5_empty.bin', 'r5_m2.bin'])
print('round-5 craft done')
