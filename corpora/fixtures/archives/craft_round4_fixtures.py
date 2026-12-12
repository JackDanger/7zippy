#!/usr/bin/env python3
"""Round-4 fixture crafter (7zippy extract lane, Q8/Q9/Q7 classes).

Hand-writes minimal spec-valid 7z archives over the Copy coder (the same
byte layout the DISPROOF round-4 receipt documents: signature header,
packed data, an immediate plain end header). Every payload is a fixed
arithmetic pattern so committed fixtures are byte-reproducible:

    payload[k] = (k * A + B) % 251   (one (A, B) per member, sizes below)

Shapes (names my own; classes from the re-break #2 Q-rows):
  copy_foldercrc_single.7z   one folder, one Copy stream, folder-level CRC
                             only (no SubStreamsInfo digests)      (v2)
  copy_foldercrc_mixed.7z    folder0 = single Copy + folder CRC (no digest),
                             folder1 = solid 2-Copy + sub digests   (v5two)
  copy_solid_allsub.7z       one solid 3-Copy folder, sub digests only (v7)
"""
import struct, zlib, os

def u64num(v):
    """7z variable-length UINT64 encoding."""
    if v < 0x80:
        return bytes([v])
    return b'\xff' + struct.pack('<Q', v)

def crc32(b):
    return zlib.crc32(b) & 0xffffffff

def build(path, folders, names):
    """folders: {streams: [bytes], folder_crc: bool, sub_crc: [bool|None]}"""
    payload = b''.join(b''.join(f['streams']) for f in folders)

    hdr = bytearray(b'\x01\x04')
    # UnpackInfo
    hdr += b'\x06' + u64num(0) + u64num(len(folders)) + b'\x09'
    for f in folders:
        hdr += u64num(sum(map(len, f['streams'])))
    hdr += b'\x00'                       # end pack sizes
    hdr += b'\x07\x0b' + u64num(len(folders)) + b'\x00'
    for _ in folders:
        hdr += b'\x01\x01\x00'           # 1 coder, simple, id-size 1, id=Copy(0x00)
    # CodersUnpackSize: the folder's output sizes (main output only here)
    hdr += b'\x0c'
    for f in folders:
        hdr += u64num(sum(map(len, f['streams'])))
    # Folder-level CRCs (UnpackInfo kCRC, tag 0x0a)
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
                hdr += struct.pack('<I', crc32(b''.join(f['streams'])))
    hdr += b'\x00'                       # end UnpackInfo
    # SubStreamsInfo
    hdr += b'\x08\x0d'
    for f in folders:
        hdr += u64num(len(f['streams']))
    hdr += b'\x09'
    for f in folders:
        for s in f['streams'][:-1]:
            hdr += u64num(len(s))
    # Digests — the spec's rule: a folder's own CRC covers its single
    # sub-stream; digests are stored only for the remaining streams.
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
    hdr += b'\x00\x00'                   # end SubStreamsInfo, end MainStreamsInfo
    # FilesInfo
    n = sum(len(f['streams']) for f in folders)
    nm = b''.join(x.encode('utf-16le') + b'\0\0' for x in names)
    hdr += b'\x05' + u64num(n) + b'\x11' + u64num(len(nm) + 1) + b'\x00' + nm
    hdr += b'\x00\x00'                   # end FilesInfo, end Header
    data = payload
    sh = struct.pack('<QQI', len(data), len(hdr), crc32(bytes(hdr)))
    body = b"7z\xbc\xaf\x27\x1c\x00\x04" + struct.pack('<I', crc32(sh)) + sh + data + bytes(hdr)
    open(path, 'wb').write(body)
    print(f"wrote {path}: {len(body)} bytes, payload {len(data)}, hdr {len(hdr)}")

def pat(a, b, size):
    return bytes(((i * a + b) % 251) for i in range(size))

A = pat(11, 3, 1204)
B = pat(13, 7, 2017)
C = pat(29, 9, 613)
OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)))

# v2 class: one folder, one Copy stream, folder CRC only, no digests.
build(os.path.join(OUT, 'copy_foldercrc_single.7z'),
      [dict(streams=[A], folder_crc=True)],
      ['copy_foldercrc_single.0.bin'])
# v5two class: folder-CRC'd single + a solid digested pair.
build(os.path.join(OUT, 'copy_foldercrc_mixed.7z'),
      [dict(streams=[A], folder_crc=True),
       dict(streams=[B, C], folder_crc=False, sub_crc=[True, True])],
      ['copy_foldercrc_mixed.0.bin', 'copy_foldercrc_mixed.1.bin', 'copy_foldercrc_mixed.2.bin'])
# v7allsub class: solid copy, all three streams carry digests.
build(os.path.join(OUT, 'copy_solid_allsub.7z'),
      [dict(streams=[A, B, C], folder_crc=False, sub_crc=[True, True, True])],
      ['copy_solid_allsub.0.bin', 'copy_solid_allsub.1.bin', 'copy_solid_allsub.2.bin'])

# Copy+7zAES folder-CRC variant: reassemble `copy_aes_200k.7z` (7zz-built,
# `-m0=copy -ms=off -p"copy-gate-2026"`) so the digest it stored as a
# SubStreamsInfo kCRC moves into UnpackInfo's folder-level CRC and the
# SubStreamsInfo carries no digests — the spec-valid shape where only the
# folder's own CRC verifies the stream (the Q8 wrong-password class:
# the Copy inner accepts a wrong password's garbage, so the folder CRC
# is the only rejection line). The ciphertext, coder records and props
# keep the original archive's bytes; the payload's plaintext CRC is the
# moved value (the plaintext is the committed `(i*31+17) % 251` × 200,000
# pattern, crc 0x7FCF95D7).
def reassemble_aes_foldercrc(src_path, dst_path):
    raw = open(src_path, 'rb').read()
    nh_off, _nh_size = struct.unpack('<QQ', raw[12:28])
    packed = raw[32:32 + nh_off]
    hdr = raw[32 + nh_off:]
    # Patch seams only: the SubStreamsInfo kCRC block `08 0a 01 <crc le32>`
    # sits right after UnpackInfo's End marker; everything else stays
    # verbatim (coder records, bonds, sizes, FilesInfo).
    sub = hdr.index(b'\x08\x0a\x01')
    code_crc = struct.unpack('<I', hdr[sub + 3:sub + 7])[0]
    head = hdr[:sub]
    assert head[-1] == 0  # UnpackInfo End
    hdr2 = head[:-1] + b'\x0a\x01' + struct.pack('<I', code_crc) + head[-1:]
    hdr2 += b'\x08\x00'           # SubStreamsInfo with no digests + End
    hdr2 += hdr[sub + 8:]         # MainStreamsInfo End + FilesInfo onward
    sh = struct.pack('<QQI', len(packed), len(hdr2), crc32(bytes(hdr2)))
    out = b"7z\xbc\xaf\x27\x1c\x00\x04" + struct.pack('<I', crc32(sh)) + sh + packed + bytes(hdr2)
    open(dst_path, 'wb').write(out)
    print(f"wrote {dst_path}: {len(out)} bytes (moved digest {code_crc:08x} into the folder CRC)")

reassemble_aes_foldercrc(
    os.path.join(OUT, 'copy_aes_200k.7z'),
    os.path.join(OUT, 'copy_foldercrc_aes.7z'),
)
