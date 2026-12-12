#!/usr/bin/env python3
"""Round-7→8 fixture set: documents the committed pristine archives the
round-8 battery rows drive — the LZMA decoder-class flips are
runtime-crafted in the tests from the committed pristines (the round-4 D11
pattern), so the W-class damage stays reproducible without shipping corrupt
inputs.

Committed this round:
  r7_l2plain.7z — solid one-folder LZMA2:
      dd/ e0 f0.bin f1.bin f2.bin (19,561/19,558/20,073 B)
      payload recipe: random.Random(0x7E5) over
        b'abcdefghijklmnopqrstuvwxyz ' (letters+space — compresses ~1.6x,
        so LZMA2 chunks stay LZMA-shaped and the decoder-class flips land)
      regen: python3 - <<EOF (same recipe), then
        7zz a -t7z -m0=lzma2 -mmt=1 r7_l2plain.7z dd e0 f0.bin f1.bin f2.bin
  r7_l2aes.7z  — same member set, password run (7zAES over LZMA2, the bare
      pair): 7zz a -t7z -m0=lzma2 -mmt=1 -ms=on -p"r7pw" r7_l2aes.7z dd e0 ...

The r8 rows' flip offsets (file offsets into the committed pristines; the
XOR byte is 0x55 in every row):

  r7_l2plain.7z  (physical 36,896; packed region [32, 36,691))
    18,744  the ~51% class (U_mid/U_mid-analog): f0 full, f1 PARTIAL
            (ours lands 10,641 delivered), f2 never reached — the W2 class
            `r7_l2plain` runs on it; 7zz identical file set (ours == their
            delivered bytes, checked on the console run)
    36,661  the late class (U_late): f0/f1 full, f2 PARTIAL (20,052)
            — the row `r7_u_late` runs t on it; 7zz flags only f2
    36,561  the padding class: the flip lands in the range coder's slack —
            the FULL walk delivers (f2 full 20,073) and the fold's digest
            refuses f2 by CRC class — the W10-analog row

  r7_l2aes.7z    (physical 36,937; packed region [32, 36,704))
    18,744  the ~51% class (L_mid-analog): f0 full, f1 PARTIAL (10,672),
            f2 never reached, the 7zz Data Error class — row `r7_l2aes`
    36,690  the tail class (L_late-analog): f0/f1 full, f2 partial
            — row `r7_l_late` runs t on it
    36,682  the VERY-late class (L_tail-analog): the flip sits in the
            chunk's last packed bytes — the walk errors after the full
            output, the digest refuses f2 by CRC class FIRST and the walk
            error trails — 7zz's own wording order on the same bytes is
            `CRC Failed in encrypted file. Wrong password?` THEN
            `Data Error : #0`, the disk set identical (f2 full) — the W4
            row `aes_lzma2_crc_class_precedes_data_error`
    36,574  the finish-path class: the walk completes Ok (the delivered
            tail carries the damage) and the fold's digest refuses f2 —
            the CRC class leads, no trailing decoder error (OURS has none);
            7zz delivers 20,037 here vs ours 20,073 — a divergence note
    (the round-7 classes' U.7z/L.7z scratch crafts at offsets 19,004 and
    18,532 ^0xff — the delivery mechanics' own commands — stay under
    /tmp per the study receipts; the committed pristines are the gate.)
"""
print(
    "Round-8: two committed primitives + documentated flip offsets —\n"
    "  r7_l2plain.7z / r7_l2aes.7z (7zz-built, regen commands above);\n"
    "  the battery rows flip in-test (XOR 0x55) at the offsets noted.\n"
)
