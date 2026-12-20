# craft.py OUT.7z name1=content1 name2=content2 ...   (Copy coder, plain header; name may be empty; content '@empty' => empty stream file; '@dir' => directory)
import sys, struct, zlib
def num(v):
    # 7z UINT64 encoding
    for n in range(8):
        if v < (1 << (7*(n+1))):
            first = (0xFF << (8-n)) & 0xFF
            hi = v >> (8*n)
            out = bytes([first | hi]) + v.to_bytes(8, 'little')[:n]
            return out
    return b'\xff' + v.to_bytes(8, 'little')
def bits(bl):
    out = bytearray((len(bl)+7)//8)
    for i,b in enumerate(bl):
        if b: out[i//8] |= 0x80 >> (i%8)
    return bytes(out)
out = sys.argv[1]
items = []
for a in sys.argv[2:]:
    n, c = a.split('=', 1)
    items.append((n, c))
streams = [c.encode() for n,c in items if not c.startswith('@')]
pack = b''.join(streams)
h = bytearray(b'\x01')
if streams:
    h += b'\x04'
    h += b'\x06' + num(0) + num(len(streams)) + b'\x09' + b''.join(num(len(s)) for s in streams) + b'\x00'
    h += b'\x07\x0b' + num(len(streams)) + b'\x00'
    for s in streams: h += b'\x01\x01\x00'
    h += b'\x0c' + b''.join(num(len(s)) for s in streams)
    h += b'\x0a\x01' + b''.join(struct.pack('<I', zlib.crc32(s)) for s in streams)
    h += b'\x00'
    h += b'\x00'
h += b'\x05' + num(len(items))
empty = [c.startswith('@') for n,c in items]
if any(empty):
    e = bits(empty); h += b'\x0e' + num(len(e)) + e
    ef = [c == '@empty' for n,c in items if c.startswith('@')]
    e2 = bits(ef); h += b'\x0f' + num(len(e2)) + e2
nm = b'\x00' + b''.join(n.encode('utf-16-le') + b'\x00\x00' for n,c in items)
h += b'\x11' + num(len(nm)) + nm
# attributes: dirs 0x10, files 0x20 | unix 0644 / 0755
at = b''
for n,c in items:
    a = 0x10 | 0x8000 | (0o40755 << 16) if c == '@dir' else 0x20 | 0x8000 | (0o100644 << 16)
    at += struct.pack('<I', a)
h += b'\x15' + num(2 + len(at)) + b'\x01\x00' + at
h += b'\x00\x00'
h = bytes(h)
sh = struct.pack('<QQI', len(pack), len(h), zlib.crc32(h))
data = b'7z\xbc\xaf\x27\x1c\x00\x04' + struct.pack('<I', zlib.crc32(sh)) + sh + pack + h
open(out, 'wb').write(data)
