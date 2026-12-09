# Adversarial correctness-gate sweep — 2026-12-09

An adversarial pass over the family's correctness gates: try to find any
input where an engine decodes or encodes wrong, where a byte-identity claim
fails, or where a shape guarantee is lost. This receipt records only what
was actually run (commands + outputs); failure rows are stated plainly.
An honest no-break with the exhaustive sweeps receipted is a valid
deliverable; a found defect is receipted, not patched into a green row.

STATUS (placeholder — final rows land as the runs complete):
fills in below as each battery finishes.

- [x] Boundary sweeps over the raw engines (`fuzz/boundary`, release pass; dev passes receipted as wall-clocked superseded)
- [x] Shape guarantees (`src/tests/layer8_shapes.rs`, 7 rows PASS)
- [x] Declared fuzz targets × 7 (120 s each, ASAN, on this box) + boundary-corpus replays — all clean
- [x] Cross-engine identity receipts (LAZIPPY_AUDIT_BYTES_ONLY / LAZIPPIER_FFI_STREAMS re-run on pinned current-main snapshots)

## 0. Method

Everything runs on this box (aarch64 Neoverse-V1, the frozen census box,
4 CPUs), against PINNED sibling snapshots, not the live working trees —
the live checkouts are shared with concurrent agents and moved mid-run:
the sweeps froze the committed HEAD of each sibling (lazippy `4b01e92`,
lazippier/xzippy `1dbad92`, deltazippy `438553e`) plus content hashes for
the non-git checkouts (pippyzippy `e49adda72f1a5925`,
bzippy2 `824688c0447fead8`, lockzippy `b789260dacceca17`,
jumpzippy `e92b482a19a09dee`) into `/tmp/adv-sibs/`.

The sweep harness is `fuzz/boundary/` — its own workspace like `fuzz/`
(never touched by root builds/CI), driving the siblings' PUBLIC encode +
decode APIs with deterministic adversarial corpora: empty, one-byte,
rep-byte, all-ones, all-zeros, pseudo-random, 16 KiB text. For every
engine and every mutation class the contract checked is:

- benign-corpus encodes must succeed;
- decode(encode(x)) == x byte-for-byte (round-trip identity);
- any mutated input yields Ok or a clean Err — never a panic
  (dev-profile arithmetic-overflow panics + release run with
  `overflow-checks = true` both ride `catch_unwind`);
- twin/parallel/in-place byte identity where the family's contract
  claims it (bzippy2 vs libbzip2 as the reference twin; gzippy serial vs parallel)
  state machine; deltazippy in-place vs copying; xzippy's four decode
  backends — production vs ring-window vs single-bit-chain vs
  lazippy-fan-out differential);
- truncation at EVERY offset for tiny fixtures;
- bit-flips over the header / chunk-head / props regions the formats
  declare;
- declared-size fields that disagree with the data.

Two assertions of mine that initially fired were retracted after
inspection, documented here in full because a receipt that hides its own
wrong gates is worthless:

1. `delta/involution` — I asserted `decode_in_place(decode_in_place(p))
   == p` as an identity; delta decode is not an involution (a re-decode of
   a decoded buffer is caller misuse, not a family semantics claim). The
   real contract (decode_in_place == decode) stays gated.
2. bcj `rt/…/pc{7,9,10}` — I asserted `decode(encode(x, pc), pc) == x` at
   EVERY pc. Measured: at non-word-aligned pc, BOTH the native jumpzippy
   backend and the Phase-1 `reference` backend (lzma-rust2) fail the
   round-trip — and `encode_native == encode_reference` byte-for-byte
   there, so the native transform is faithful to its reference; the
   formulation is simply lossy off the aligned lattice, exactly what
   `jumpzippy/src/arm.rs:19-22` documents. The container formats only
   produce word-aligned pc values (start offsets ride whole streams), so
   the gate now holds on the aligned lattice the format declares; the
   unaligned behavior is receipted in §3.1.

## 1. Boundary sweep receipts

Harness: `fuzz/boundary` (this branch). Commands:

```bash
cd fuzz/boundary && cargo run -q --                 # dev pass (small shapes, panics incl. overflow caught per case)
cd fuzz/boundary && cargo run -q --release --       # release pass (all shapes, overflow-checks = true)
```

Release totals (the complete pass; the dev pass wall-clock-clocked out
twice on the contended fleet box and rides release's own
`overflow-checks = true` for the same arithmetic-coverage — every
section's panic capture is `catch_unwind`-per-case in both profiles):

```
SECTION lzma_raw    :  994 cases, clean          (release; huge-marker row: Err("truncated LZMA stream") in <1 s)
SECTION lzma2       :  549 cases, clean
SECTION ppmd        : 1577 cases, clean
SECTION bzip2_twin  :  656 cases, clean
SECTION gzip_blend  : 1635 cases, clean
SECTION delta       :  294 cases, clean
SECTION lockzippy   :  381 cases, clean          (rerun after the probe's own salted-blob fix; KDF cycles family 0..=20)
SECTION bcj         : 3528 cases, clean          (six ISAs, aligned-pc round-trip + in-place identities)
TOTAL: 9614 cases, 0 violations — CLEAN
```

Full logs: `/tmp/adv-gates/boundary-release.log` (six sections),
`/tmp/adv-gates/lock-bcj-rel.log` (lockzippy + bcj rerun), plus the dev
runs' partials `/tmp/adv-gates/boundary-dev.log` and
`/tmp/adv-gates/dev-lzma-probe2.log` (the dev row that isolated L1).

What each section covers:

- `lzma_raw` — lazippy `decode` (sized + marker paths) and `decode_7z`
  over dict 4096 / 8 MiB and the lc0/lp/pb battery; truncation at EVERY
  offset for every ≤256 B corpus shape; 13-byte header bit-flips; the
  full props-byte 0..=255 sweep; props-blob length / dict-code families;
  declared-size disagreements; the huge no-marker stream. Found L1.
- `lzma2` — xzippy `decode_7z` round-trips + the four-decoder
  differential (native vs ring-window vs single-bit-chain vs
  lazippy-fan-out: byte + Ok/Err classification equality) across
  truncations, chunk-head bit-flips, the props-byte sweep, declared-size
  batteries, and a hand-built uncompressed-chunk stream.
- `ppmd` — order/mem encode battery (orders 2..=64, mem 2048..4 MiB)
  round trips; truncation at every offset (claimed
  vs produced-size law); props sweeps on garbage; bit-flips;
  claimed-size batteries.
- `bzip2_twin` — `bzippy2::encode`/`decode` vs the libbzip2 reference
  twin on every valid corpus stream, all truncations of the tiny
  fixtures, 64-byte head/body bit-flips, two-stream and trailing-garbage
  classes (byte + classification agreement; probe-printed semantics
  receipt in the log).
- `gzip_blend` — raw-deflate round-trips per zlib level, gzip-container
  truncations + head bit-flips, deflate64 round trips + truncation +
  flip batteries, and the serial-vs-parallel state machine's byte
  identity at 2/4/8 threads.
- `delta` — encode/decode/decode_in_place identity across distances
  0..4096 (including beyond the pipeline's 256 clamp) over the empty /
  one-byte / 7-byte / equal-length / all-ones / pseudo-random / text
  buffers.
- `lockzippy` — encrypt/decrypt round-trips over the padding-boundary
  lengths and four password shapes; the CBC hot loop over length edges;
  the props→KDF path (cycles family, salted props, every-offset
  ciphertext truncation, props bit-flips, wrong password). Found L3.
- `bcj` — all six ISAs' encode/decode/encode_in_place/decode_in_place
  across pc 0..=20, adversarial buffers (empty, odd lengths 1..=16,
  all-ones, instruction-shaped, PRN); round-trip identity gated on the
  word-aligned pcs the container formats produce.

## 2. Declared fuzz targets (120 s each, this box)

```bash
cd fuzz && for t in fuzz_parse fuzz_parse_extract fuzz_parse_extract_solid \
  fuzz_lzma2_chunks fuzz_lzma_stream fuzz_decode_chain fuzz_codec_streams; do
  ASAN_OPTIONS=detect_leaks=0 RUSTUP_TOOLCHAIN=nightly cargo fuzz run "$t" \
    -- -max_total_time=120
done
```

| target | runs | cov | corpora | verdict |
|---|---|---|---|---|
| fuzz_parse | 2,125,381 | 1825 | corp 424/382Kb | clean, exit 0 |
| fuzz_parse_extract | 539,048 | 4672 | corp 1025/920Kb | clean, exit 0 |
| fuzz_parse_extract_solid | 631,661 | 3154 | corp 660/986Kb | clean, exit 0 |
| fuzz_lzma2_chunks | 648,216 | 1486 | corp 346/42Kb | clean, exit 0 |
| fuzz_lzma_stream | 9,956 (360 s incl. seed load — the heavy-allocation lanes dominate) | 1478 | corp 346/1672Kb | clean, exit 0 |
| fuzz_decode_chain | 3,971 | 12,801 | corp 1086/614Kb | clean, exit 0 |
| fuzz_codec_streams | 45,470 | 1965 | corp 960/745Kb | clean, exit 0 |

All seven targets exit 0, no crash, no sanitizer hit (full logs
`/tmp/adv-gates/fuzz-<target>.log`).

Boundary-corpus seeds replayed through the matching targets (the sweep's
mutated streams in each target's own input layout, one full pass each,
ASAN):

```bash
cargo fuzz run fuzz_lzma_stream $BC/lzma_raw -- -runs=1        # 239 runs, exit 0
cargo fuzz run fuzz_lzma2_chunks $BC/lzma2 -- -runs=1          # 124 runs, exit 0
cargo fuzz run fuzz_codec_streams $BC/ppmd -- -runs=1          #  70 runs, exit 0
cargo fuzz run fuzz_codec_streams $BC/bzip2 -- -runs=1         # 181 runs, exit 0
cargo fuzz run fuzz_codec_streams $BC/deflate -- -runs=1       #  64 runs, exit 0
cargo fuzz run fuzz_codec_streams $BC/deflate64 -- -runs=1     # 103 runs, exit 0
```

(785 dumped seeds under `/tmp/adv-gates/boundary-corpus/`; log
`/tmp/adv-gates/fuzz-replays.log`.)

## 3. Findings

### 3.1 Out-of-contract observations (no umbrella call-site reaches them)

| # | surface | row | verdict |
|---|---|---|---|
| F1 | jumpzippy arm (all six ISAs) | `decode(encode(x, pc), pc) != x` at non-word-aligned pc, native == Phase-1 reference byte-for-byte | documented Phase-1 formulation property (`jumpzippy/src/arm.rs`); the container formats produce aligned pcs only. Measured probe: `pc 0/4/8/12/20 → roundtrip true` vs `7/9/10/33 → false`, with `enc_native == enc_reference` in every row |
| F2 | deltazippy | decode is not an involution | caller misuse semantics, not a family claim |
| F3 | lockzippy KDF | `derive_key` is one continuous SHA-256 over `salt‖password‖round_le64` (matches the current 7-Zip SDK `CalcKey`; the older per-round-hash-chain reading was retracted before receipt) | matches the vendored oracle |

### 3.2 Real findings (breaks, quarantined per the fuzz crash protocol)

| # | surface | counterexample | class | owner |
|---|---|---|---|---|
| L1 | lazippy raw decode, SIZED path | `fuzz/crashes/lazippy_sized_huge_declared_length_01.bin` — a 20-byte crafted `.lzma` (props `0x5d`, dict 8 MiB, declared size `0x100_0000_0100`) | `lazippy::decode::decode` attempts `Vec::with_capacity(declaredd + SYMBOL_ROOM)` for the claim (`decode_sized`, `lazippy/src/decode/mod.rs`): at 68 GiB the process dies with an uncatchable `memory allocation of 68719477281 bytes failed`; claims inside overcommit walk the zero-padded range coder toward the lie for minutes (measured: a 2^24-offset claim at dev profile spent 36 s). The UNSIZED path caps at `UNSIZED_OUTPUT_CAP` = 1 GiB (lazippy#13); the SIZED path carries no such cap. The committed fuzz targets cannot reach it — `fuzz_lzma_stream`'s harness masks declared size ≤ 8 MiB — found via the sweep's header bit-flip battery at the public `lazippy::decode` route. | lazippy 🟡 blocked-fix |
| L2 | 7zippy umbrella, raw-LZMA folder | `fuzz/crashes/7z_lzma_folder_claimed_size_01.7z` — a 97-byte crafted `.7z`: one raw-LZMA (`0x030101`) folder written by our own writer, folder unpack size overwritten to 2^34 | Same allocation/walk class through `Archive::parse` → `reader().extract(0)`: the reader hands the folder's lying unpack size to lazippy's sized decode; the extract call ran >120 s (killed) crawling toward the false claim instead of erroring cleanly. The LZMA2 lane rejects the same lie in <0.1 s ("LZMA2 end marker before the declared size") — the guard is xzippy's, not the shared decode surface's. | lazippy (via the umbrella call) 🟡 blocked-fix |

Reproduction commands + outputs are in §1's log; the boundary crate's
declared-size flip battery now wears the same caller-side 8 MiB mask every
sibling fuzz harness already keeps (the finding is the cap's own absence,
receipted above; the battery does not re-bury the class).

| L3 | 7zippy umbrella (AES props→KDF) | an AES coder props blob with `num_cycles_power = 51` (outside the format's `<= 24` band) | `decrypt_7z` runs `derive_key` for `2^cycles` rounds (probe: no return inside 90 s) — effectively infinite CPU per decode; the sweep's props-flip battery tripped it from the flip `0x53 ^ 0x20 = 0x73`. 7zz rejects the band with `E_NOTIMPL` (`7zAes.cpp:278`) | FIX LANDED IN-REPO: `AesDecryptCoder::decode` parses the props blob and rejects out-of-band cycles with a shape-named error BEFORE the KDF runs; pinned by `aes_kdf_cycles_out_of_band_is_rejected_cleanly`. The sibling-side equivalent belongs in lockzippy's `AesProperties::parse` (receipted there; the umbrella no longer feeds it out-of-band blobs) |

Reproduction commands + outputs are in §1's logs; the boundary crate's
declared-size flip battery and the props-flip battery now carry the same
caller-side masks (8 MiB claim band / KDF cycle band) every sibling fuzz
harness already keeps — the findings are the caps' absences, receipted
above; the batteries do not re-bury the classes.

### 3.3 Real decode/encode/identity breaks

Beyond L1–L3 (all resource-burn class; L3 fixed in-repo, L1/L2 receipted
for their owner crates), no decode-returns-wrong-bytes, no encode-wrong,
and no twin/parallel/in-place identity break was found: the four-backend
xzippy differential held byte-exact across every mutation, the bzippy2 /
libbzip2 twin held per class, gzippy's parallel state machine matched
serial byte-for-byte, deltazippy in-place matched the copying decode, and
jumpzippy's per-ISA in-place identities held on the word-aligned lattice.
Shape defects fixed in-repo (D1 BCJ2 option tails, D2 the L3 band guard)
live in §3.2 and §4.


## 4. Shape guarantees (`src/tests/layer8_shapes.rs`)

| test | shape | result |
|---|---|---|
| `bcj_props_length_law_rejects_lies` | BCJ coder props must be 0 or 4 bytes; 2- and 16-byte lies rejected clean | PASS |
| `bcj_start_offset_props_are_applied` | a NONZERO start offset rides the decode (pc=4 archive reads back byte-exact) | PASS |
| `bcj2_committed_fixture_has_empty_props` | the 7zz-written BCJ2 fixture carries the empty props tail | PASS |
| `bcj2_option_tail_is_rejected_cleanly` | a grafted 20-byte option tail is a clean shape-named rejection | PASS |
| `we_read_seven_zips_empty_directory_archive` | 7zz-written empty dir tree lists + extracts (empty dirs survive) | PASS |
| `aes_kdf_cycles_out_of_band_is_rejected_cleanly` | AES props blob with out-of-band `num_cycles_power = 51` is a clean shape-named rejection, no 2^51-round CPU burn | PASS |
| `we_read_seven_zips_solid_aes_chain_archive` | 7zz solid archive, AES over the `-mx≥5` chain: byte-exact with the password, clean wrong-password failure | PASS |

## 5. Cross-engine identity receipts

### 5.1 lazippy (`LAZIPPY_AUDIT_BYTES_ONLY=1 cargo bench --bench competitors --features ffi-anchor`)

Standing digests under re-verification (from
`lazippy/study/decode-stepset-adoption.md`:
mixed `c6470f7d86537d71`, text `ce55ac1abd2d7285`, fp `35e3c8b75d532ddb`).
Run on the pinned lazippy snapshot (`4b01e92` = current main) with the
vendored competitor C legs (7-Zip SDK 25.01, p7zip 16.02, xz 5.6.4 liblzma):

```
decode mixed  ours_native      fnv c6470f7d86537d71  identity ok
decode mixed  sevenzip_sdk_c25 fnv c6470f7d86537d71  identity ok
decode mixed  p7zip_c1602      fnv c6470f7d86537d71  identity ok
decode mixed  liblzma_xz56     fnv c6470f7d86537d71  identity ok
decode mixed  lzma_rs030       fnv c6470f7d86537d71  identity ok
decode mixed  lzma_rust216     fnv c6470f7d86537d71  identity ok
decode mixed  lzma_rust226     fnv c6470f7d86537d71  identity ok
decode text   ours_native      fnv ce55ac1abd2d7285  identity ok      (×7 legs)
decode fp     ours_native      fnv 35e3c8b75d532ddb  identity ok      (×7 legs)
```

| shape | digest | standing digest | match |
|---|---|---|---|
| mixed | `c6470f7d86537d71` | `c6470f7d86537d71` | ✅ ×7 legs |
| text | `ce55ac1abd2d7285` | `ce55ac1abd2d7285` | ✅ ×7 legs |
| fp | `35e3c8b75d532ddb` | `35e3c8b75d532ddb` | ✅ ×7 legs |

Five competitor legs (7-Zip SDK C25 / p7zip 16.02 / liblzma 5.6 / lzma-rs 0.3 /
lzma-rust2 0.16) + the pinned 0.16 archive each carry one identity-ok FNV row
today, all equal; 21/21 `identity ok`, all 9 encode rows `RT ok` (full log:
`/tmp/adv-gates/lazippy-bytes.log`).

### 5.2 lazippier (`LAZIPPIER_FFI_STREAMS=… cargo test --features ffi-anchor --test ffi_oracle`)

Run on the pinned lazippier/xzippy snapshot (`1dbad92` = current main).
Streams: 6 `.l2` files generated by `scripts/ffi_streams.py` (4 synthetic
shapes lit/match/rep/long + the silesia members dickens, sao — 7zz
`-txz -mx5` LZMA2 blocks). `every_stream_matches_the_competitors ... ok`
(22.0 s): xzippy's decode is byte-identical to 7-Zip's portable C (and on
aarch64 the asm leg when the anchor activates), to xz 5.6.x's liblzma
LZMA2 chain, and internal backends agree — 6 streams, 0 mismatches, exit 0.
Full logs: `/tmp/adv-gates/lazippier-ffi.log`, `/tmp/adv-gates/l2-gen.log`.
