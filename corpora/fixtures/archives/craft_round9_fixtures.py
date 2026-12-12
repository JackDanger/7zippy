#!/usr/bin/env python3
"""Round-9 fixture set: the sonnet re-break's decode-strictness pristines.

Committed this round (all 7zz-built; mtime-free regen commands):
  r9_s1.7z   7zz a -t7z -m0=lzma2:d16k -mx5 -ms=on -mmt=1 r9_s1.7z src
             over 6 members (m0 30,000 / m1 0 / m2 25,000 / m3 0 /
             m4 40,000 / m5 20,000; the payload bytes are the sonnet
             sweep's own /tmp/hunt/src set — byte-verified there — regenerated
             locally by any random filler, only the flip OFFSETS below need
             the archive's own geometry re-derived if payloads change).
             ONE LZMA2 chunks: control 0xe1, unpack 115,000, pack 29,760,
             stream [32, 29,799), terminator at 29,798, props 0x04.
  r9_s2.7z   7zz a -t7z -m0=lzma2:d64k -mx1 -ms=on -mmt=1 r9_s2.7z src2
             over 7 members (b0 150,000 / b1 0 / b2 90,000 / b3 0 /
             b4 200,000 / b5 1 / b6 70,000). MULTI-CHUNK (first chunk
             unpack 98,612) — the chunk-boundary-spanning members class.
  r9_s2a.7z  the s2 member set `7zz a ... -pPW -mhe=on` (the bcrypt+
             serialized-password chain class the round-8 report's
             not-probed list named; header crypto + data AES over LZMA2).
  r9_s3n3.7z the s3 build (s1's four non-empty members) with the LAST
             member's digest REMOVED via the kCRC bit-mask patch
             (all-defined 0x0a01 -> defined-bits 0xe0 + 3 digests; the
             patcher is 6 lines of struct-unpack/zlib-crc32 — see
             study/claude-disproof/round9-rebreak.md's craft section).

The r9 battery flips are XOR 0x55 in-test at these offsets:
  s1: 29,761 (parity row) / 29,775 (B2) / 29,785 / 29,793 / 29,795 (B3) /
      29,798 (the terminator byte) — the dense tail band [29,690..29,799)
      measured stride-1 on this box (49 divergent rows pre-fix, all
      byte-identical to 7zz post-fix; the vendor 25.x agrees per row).
  s2: 196,506 (the B2 mid class: b4 ours 160,241 == 7zz) and the tail
      band 248,500-class (b6 66,450 == 7zz).
  s2a: the B1-adjacent class over the encrypted-header member set.
  r7_l2aes.7z flip 35,480: B1 (ours f2 19,603 md5 d97723e8 ==
      7zz's own byte-identical; round-8's own row was ours 20,060).
"""
print(
    "Round-9: four committed pristines (s1/s2/s2a/s3n3 classes) + the\n"
    "    flip geometry in the main module's docstring; the battery rows\n"
    "    flip in-test (XOR 0x55) at the offsets noted.\n"
)
