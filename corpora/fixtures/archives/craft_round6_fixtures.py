#!/usr/bin/env python3
"""Round-6 fixture crafter (7zippy extract lane, T8/T9 classes).

Same wire layout as `craft_round5_fixtures.py`. Shapes:
  r6_p1.7z             solid 3-Copy folder, digests for streams 0..1 only,
                       stream 2 carries none (the T8 class: extract(idx)
                       must refuse ONLY the corrupt member); 7zz extracts
                       the intact siblings per call.
  r6_copyaes_empty.7z  NOT crafted here — committed from the vendored 7zz:
                       `7zz a -t7z -m0=copy -ms=off -mmt=1 -p"r6pw"
                       r6_copyaes_empty.7z f0.bin mid.bin f1.bin`
                       (f0 6000 B, mid EMPTY — the T9 class: a failing `x`
                       must still create mid.bin and the bad member's file;
                       payloads random.Random(0xBEEF).randbytes).
"""
import os, struct, zlib

def u64num(v):
    if v < 0x80:
        return bytes([v])
    return b'\xff' + struct.pack('<Q', v)

def crc32(b):
    return zlib.crc32(b) & 0xffffffff

def pat(a, b, size):
    return bytes(((i * a + b) % 251) for i in range(size))

def build(path, folders, names):
    payload = b''.join(b''.join(f['streams']) for f in folders)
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
    hdr += b'\x00'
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
    print(f"wrote {path}: {len(body)} bytes")

OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)))
A = pat(11, 3, 1204)
B = pat(13, 7, 2017)
C = pat(29, 9, 613)

# T8 class: digests for streams 0 and 1, stream 2 digest-less, no folder kCRC.
build(os.path.join(OUT, 'r6_p1.7z'),
      [dict(streams=[A, B, C], folder_crc=False, sub_crc=[True, True, False])],
      ['r6_m0.bin', 'r6_m1.bin', 'r6_m2.bin'])
print('round-6 craft done')
