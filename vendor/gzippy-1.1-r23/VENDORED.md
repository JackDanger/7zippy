# Vendored gzippy 1.1.0 (r23 deflate-liveness fix)

Pinned copy of the published `gzippy 1.1.0` source (registry tree sha
`f7ece07cfc11a4e0b8bb3b0f1eeb976f46be0b0b` trimmed to its lib sources) with
ONE decode-liveness patch:

`src/decompress/inflate/consume_first_decode.rs` — a corrupted tail inside
one DEFLATE block keeps the libdeflate-style loops reading fabricated zero
bits past an exhausted input forever (per-symbol, inside the loop): the
shipped block-level `blocks_after_input_end` guard never fires because the
block never ends. Observed with `7zz a -m0=deflate` members whose last pack
byte is flipped (`lastbyte.py`, round-22 re-break ancillary): >18 min CPU
plus the 18-rung output-estimate growth ladder in `decompress_raw_bytes`
retrying the same unbounded decode. The fix bounds symbols decoded after
input exhaustion (`EXHAUSTED_SYMBOL_BUDGET`, 1024 vs the ≤ ~10 a valid
stream can produce from ≤ 64 buffered bits) in
`decode_huffman_libdeflate_style`'s fastloop and `decode_huffman_cf`'s
fastloop + generic loop, returning the same InvalidData class the
block-level guard already uses.

Everything else is byte-identical to the registry 1.1.0 tree; the manifest
is trimmed to a lib-only build (the released example/test targets reference
trees this copy does not carry). Upstream PR pending; when a fixed gzippy
publishes this vendor dir collapses back to the registry dep.
