#!/usr/bin/env python3
"""Round-7 fixture set: extends the round-5 craft by NOTE-ing (documenting)
the 7zz-built LZMA2 solid fixtures the round-7 battery rows drive —
the corrupted-side archives are runtime-crafted in the battery tests from
the committed pristine fixtures (the round-4 D11 pattern), so the F-row
damage classes stay reproducible without shipping corrupt inputs.
"""
import os

OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)))
print(
    "Round-7: no new pristine archives are needed — the battery rows drive\n"
    "  `r5_lzma2_solid.7z` (English F1(b): the bounded per-member decode on\n"
    "   decoder-class + CRC-class flips), `r5_aes_solid.7z` (F5: the Data\n"
    "   Error class on an LZMA2 chunk-header flip), `r6_copyaes_empty.7z`\n"
    "   (F9: the failing-`x` file-set truthfulness) and `r5_multi_foldercrc\n"
    "   .7z` (F5: the plain-folder hint scope) — all committed by the\n"
    "   round-5/round-6 slices; see their README rows and\n"
    "   craft_round5_fixtures.py for the generation commands.\n"
)
