#!/usr/bin/env python3
"""
Round-10 fixtures — the CRC-gate round 10 (the sonnet post-round-9 re-break's
C-rows) on our own crafts, not the sonnet hunt set.

Everything here is generated deterministically on this box from the script:
the payload files are built from a fixed-seed Python random stream, the
archives come from `7zz a` runs against the vendor binary, and the flip
rows use XOR 0x55 in-test at committed offsets.

Fixtures

  r10_l2a.7z   7zz a -t7z -m0=lzma2:d=16k -mx5 -ms=on -mmt=1 r10_l2a.7z r10src
               over 4 members (m0 30,000 / m1 25,000 / m2 40,000 / m3 20,000)
               in ONE LZMA2 chunk + the 0x00 terminator. Physical 56,400,
               Headers 231 -> pack [32, 56,169). The s1-class geometry
               (round-10 C1/C2 flip world): m3's stream occupies the last
               20,000 unpacked bytes.
  r10_lza.7z   7zz a -t7z -m0=lzma:d=1m -ms=on -mmt=1 r10_lza.7z r10src2
               over 2 members (p0 70,000 / p1 300,000): the a6-class
               geometry (plain LZMA1 solid). Physical 151,886, Headers
               201 -> pack [32, 151,685). The C2-LZMA1 tail world: the
               streamed LZMA1 decode (lazippier decode_lzma1_streaming)
               refuses every in-tail flip — rc parity with 7zz (the sweep
               over the last 160 pack bytes: 160 rows, zero RC divergences).

The r10 battery flips IN-TEST (XOR 0x55):
  r10_l2a.7z: the second-to-last pack byte = 56,168 (the last chunk byte;
  the accept-row class pre-round-10 = ours rc=0 there, all XOR values,
  content-independent). The fold-rule rows = 56,165 / 56,166 / 56,168:
  all refuse (7zz rc=2). The C1 stop-point rows measured on this craft at
  the pack tail (ours-vs-7zz delivered-size deltas, the standing open
  class) — see study/extract-idx.md round 10.
  r10_lza.7z: the last 160 pack bytes' flips = rc parity (LZMA1); the
  C1 LZMA1 rows measured at the pack tail (deltas 15/10/8/2/3/10 from the
  za1 forge; the same open family on the committed craft).
"""
print(
    "Round-10: two committed pristines (r10_l2a.7z LZMA2 solid, r10_lza.7z\n"
    "    LZMA1 solid) + the flip geometry in the main module's docstring; the\n"
    "    battery rows flip in-test (XOR 0x55) at the offsets noted.\n"
)
