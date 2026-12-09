
---

## The standing-rule table, round-6-corrected (fresh siblings: all merged campaigns aboard)

Siblings this census actually links are now recorded per-file in env.json (`sibling_src_trees` shadows the head-only lineage: the previous run rode pre-#21/#22 sibling state and its lzma row named campaigns it did not carry — round-6 F55/F56). Same member set, median-of-2.

Decode geomeans ours/best-7zz:

| lane | v21 | v23 (stale siblings) | v24 (corrected) | campaign chain |
|---|---:|---:|---:|---|
| deflate | 0.632 | 0.625 | 0.633 | gzippy 1.0.2 |
| deflate64 | 0.729 | 0.727 | 0.719 | gzippy#490 + 1.0.2 |
| ppmd | 0.979 | 0.979 | 0.966 | - |
| lzma | 1.369 | 1.203* | 1.097 | lazippy#19 walks + #21 direct-output |
| lzma2 | 1.370 | 1.085* | 1.080 | + xzippy#17 adoption, #18 output window |
| bcj_x86 | 1.360 | 1.082* | 1.091 | jumpzippy#1 + windows |
| aes_lzma2 | 1.338 | 1.129 | 1.113 | aeszippy#3 + windows |
| bzip2 | 1.208 | 1.196 | 1.164 | bzippy2#2 |
| chain_bcj | 1.379 | 1.101 | 1.107 | all of the above |
| chain_arm | 1.399 | 1.132 | 1.129 | same |
| delta | 1.411 | 1.138 | 1.148 | deltazippy NEON patches |
| chain_delta | 1.420 | 1.198 | 1.165 | same |

*v23's census binary linked pre-#21/#22 sibling state; this table is the corrected one.

The whole-band decode residual: the range-coder band sits 1.08-1.17 with its named next levers — the parser rewrite (lazippy study/encode-priced-wall.md), the container-chunked in-folder bundle decode (the threadscal rows 1.23-1.67 of 7zz thread-matched, ours folder-parallel), and receipt #10's redesign beyond that. Encode walls: raw lzma 0.583 (greedy lazy + dict-scaled hash); thread-scaled bundle encode runs the wrapper at 1.21-1.24x thread-matched (the native tiers: greedy 0.50x wall but 1.08x size; priced 0.983x size at 1.45x wall — the both-axes rule keeps the wrapper production until the parser rewrite lands; XZIPPY_ENC_BACKEND ships the selector). Sizes: lzma2 0.994 (F62 erratum 2026-12-09: the merged row printed 0.987; the file's own encode-pair geomean reads 0.9941), chains 0.991-0.996, ppmd/bzip2 1.003, aes 0.994 at parity; lzma 1.084 and gzippy's deflate 1.026 / deflate64 1.079 are their own encoders' output classes (lzma: the priced:0 knob carries 0.983 today at 1.45x wall) — the standing rule's levers, receipted where they stand.

Round-6 fixes riding this state: the F54 erratum (thread-matched qualification), sibling src-tree provenance, the psi/packed-stream length guard, and the BCJ2 shape-rejection message.
