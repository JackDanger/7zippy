# Engine streaming — the knob-off LZMA-chains + AES rows close (rec'd, fixed)

**Round:** the memory-axis round's named remainder ("knob-off LZMA chains /
AES keep the 1× member Vec — the sibling engines' next row"; the bzip2 slice
`0c117fd`/7z#108 as the template). Mission: the LZMA2 chunk walker streams
straight into the extraction sink so knob-off members never materialize
whole. Bound: follow the bzip2 template exactly — additive engine API,
production decode internals unchanged, no gate weakened. Telemetry binds
every claim.

## The landed shape

1. **Engine API — JackDanger/xzippy#24 (merged to main, `7da0c71`)** —
   `decode_7z_streaming<W: io::Write>(input, props, size, out)`: the same
   engine, chunk walk and window semantics, decoded bytes handed to the
   caller's `Write` at every LZMA2 chunk boundary and dictionary reset.
   The engine holds the readable dictionary tail plus one chunk in flight
   (`StreamingWindow` + the pointer `StreamingCursor` — the
   `FlatWindow`/`FlatCursor` hot-loop shape over a staging buffer whose
   trims leave exactly the reachable window), never the whole output.
   Identity pinned in the sibling (`tests/stream_shapes.rs`): every encode
   backend (greedy/priced/par-splice/wrapper and lzma-rust2's
   lc-lp-pb grid), every length, truncations, mis-declared sizes, bit
   flips, the garbage sweep, the out-of-window distance errors, and the
   writer-failure contract (a failed sink surfaces its io error first).
   Engine wall: ties `decode_7z` on a 256 MB member (4.19 vs 4.19/4.18 s,
   same-machine ×2 — the window's hot loop is the pointer-cursor shape;
   the sink adds writes only).
2. **Umbrella consumption (this PR)** — the sink extract routes stream
   two more folder shapes:
   - single-coder LZMA2 whole jobs (the knob-off single-member row; the
     multi-block cut knob rides further out as before),
   - the AES bare pair ([AES→LZMA2] over one bond, password runs): the
     decrypt stage is exactly the bond-graph route's stage (the cached-KDF,
     in-place CBC over an owned ciphertext — 7z#107's route) and only the
     LZMA2 output streams. The decrypt's owned ciphertext stays a
     compressed-size buffer; the member never materialises.
   Both carry the `mem_probe` `stream-folder` branch (the bzip2 template's
   counter), and the fragments fan through PR #104's `write_at` member
   pwrites.
3. **Honest NO-GO rows (unchanged routes by contract, named):**
   - **Filter chains (BCJ/Delta under LZMA2)** — the LZMA2 output is the
     filter's *input*; the filters (jumpzippy/jumpzippier/deltazippy) are
     whole-slice in-place transforms whose state carry would need a
     chunkwise restructure of their hot loops (out of this slice's
     contract). `bcj_lzma2_aes.7z` and the delta/chain fixtures keep the
     whole-folder route (identity gates included).
   - **AES-over-chain (3 coders)** — the same filter coupling one stage
     deeper.
   - **raw LZMA1** (lazippy's engine) — not in the row's quantified set
     (the umbrella row named knob-off LZMA-chain + AES lanes; both ride
     LZMA2); the same additive template applies if the `a`-default raw
     LZMA lane's RSS is added to the axis later.
   - **streaming AES decrypt** — a lockzippy additive API (CBC is 16-byte
     separable) would drop the ciphertext Vec as well; left for a
     follow-up row (this slice keeps production internals unchanged, per
     the bzip2 template's rule).

## Memory table — BEFORE main `18788ff` / AFTER this change

Protocol: `flock /tmp/jz-fleet/bench.lock && taskset -c 0,1`, `/usr/bin/time`
maxrss, med-of-5, quiet windows (a load-gated runner; both matrices from the
same archives). Members: the word-salad `L64`/`L256` (64/256 MB LZMA2 at
`-mx1`), `Lc256` (the same member through `-m0=copy`), `m2000_ns` (2000
16 KiB folders, non-solid), `aes64`/`aes256` (the same members through
7zz's `-p` bare AES pair, one folder each). Oracle column: 7zz 23.01
(reference rows from the memory-axis receipts).

| archive | route | branch before → after | before MB | after MB | 7zz MB |
|---|---|---|---|---|---|
| L64 | t | whole-folder → stream-folder | 90.2 | **26.9** | ~11.8 |
| L64 | x | whole-folder → stream-folder | 90.2 | **26.9** | ~11.5 |
| L256 | t | whole-folder → stream-folder | 354.6 | **99.1** | 12.5 |
| L256 | x | whole-folder → stream-folder | 354.6 | **99.1** | 12.2 |
| Lc256 | t | copy (unchanged) | 3.1 | 3.2 | 5.4 |
| Lc256 | x | copy (unchanged) | 3.1 | 3.2 | 5.1 |
| aes64 | t | aes-folder → stream-folder | 114.4 | **51.0** | n/a |
| aes64 | x | aes-folder → stream-folder | 114.4 | **51.1** | n/a |
| aes256 | t | aes-folder → stream-folder | 451.1 | **195.6** | n/a |
| aes256 | x | aes-folder → stream-folder | 451.1 | **195.6** | n/a |
| m2000 | t | whole-folder ×2000 → stream-folder ×2000 | 11.8 | 11.9 | 5.6 |
| m2000 | x | whole-folder ×2000 → stream-folder ×2000 | 11.8 | 11.8 | 5.5 |

Round-2's quantified numbers (the row's opening): "88-135 MB on 64 MB
members vs 7zz 6-10; 356 MB on 256 MB" — after: **26.9 / 99.1 MB** (LZMA2
lanes), **51.0 / 195.6 MB** (AES lanes — the ciphertext Vec remains a
compressed-size buffer per the NO-GO note above; the member never
exists). The remaining LZMA2 residency is the mapped packed pages resident
on touch (~ the archive's compressed size) — the same page-cache class
7zz's own reader also pays with its positional reads direct-pages (7zz's
column reads lower because its reads go through small buffers; ours keep
the mapped pages counted in RSS for the run's length; the positional-read
route for decoders is the memory-axis round's next lever, not this slice's).

## Telemetry samples (per branch — the steer's requirement)

`7ZIPPY_MEM_PROBE` (one pass per row; unset = zero cost):

```
[OLD] [mem] knob-off branch whole-folder:  1 sample(s), sampled peak 363312 KB   # L256 knob-off
[NEW] [mem] knob-off branch stream-folder: 1 sample(s), sampled peak 101716 KB   # L256 knob-off
[OLD] [mem] knob-off branch aes-folder:    1 sample(s), sampled peak 363328 KB   # aes256
[NEW] [mem] knob-off branch stream-folder: 1 sample(s), sampled peak 200488 KB   # aes256
[OLD] [mem] knob-off branch whole-folder:  2000 sample(s), peak 12124 KB         # m2000
[NEW] [mem] knob-off branch stream-folder: 2000 sample(s), peak 12264 KB         # m2000
```

## Wall A/B (interleaved med-of-5, fleet lock, taskset 0,1)

Iteration k runs the same row on the baseline binary then the new binary
back to back, same destination files (page-hot):

| row | wall before → after | RSS before → after |
|---|---|---|
| t_L256 | 3.04 → **2.96** s | 363.1 → 101.5 MB |
| x_L256 | 3.12 → **3.00** s | 363.1 → 101.5 MB |
| t_aes256 | 3.16 → **3.03** s | 462.0 → 200.3 MB |
| t_m2000 | 0.20 → 0.20 s | 11.9 → 12.2 MB |
| x_m2000 | 0.22 → 0.22 s | 12.0 → 12.0 MB |
| x_L64 | 0.77 → **0.75** s | 92.4 → 27.5 MB |

Walls tie-or-improve on every row — the streamed route's decode wall is the
window's tied wall (the engine A/B above read 4.19 vs 4.19 s at the exact
0.03% scale), the perchunk writes land in the already-receipted sink path,
and the memmove-per-flush unstages only the reachable dictionary tail.

## Census battery A/B (the standing lanes at the decode walls)

Two full census runs, sequential on this box (`CENSUS_THREADS=2`, silesia +
squishy core, repeat 1, 7zz 23.01 both sides; `es_cens_before` on the main
`18788ff` release binary, `es_cens_after` on this build — same-machine
defaults everywhere): decode ours/7zz t=1 geomean **0.8543 → 0.8010**
(ours-under before; ours-under after with more headroom — the streamed
route's decode-write overlap lands in the census `t` wall), cross rows ok
210/210 on both sides, zero FAIL rows. The standing decode band reads
ours-under on the census corpus with the change in.


## Byte-identity gates (green)

- full workspace release suite (`cargo test --workspace --release`): 287
  passed incl. **new** `layer9_stream_targets` gates — the committed
  `aes_lzma2.7z` (7zz's own bare pair) and the 3-coder AES-over-chain
  fixture (unchanged whole-route) both validate byte-identical member
  bytes + digest folds, plus a builder-built encrypted pair at 700 KB
  (multi-chunk) through the streamed route.
- `diff -r` vs 7zz on every matrix archive (L64/L256/Lc256/m2000_ns/
  aes64/aes256), knob OFF and knob ON — IDENTICAL on all.
- layer5 (oracle cross-engine), layer8 (shape sweeps), and the bzip2/
  copy/deflate streaming gates untouched green.
- sibling gates: xzippy's full suite (90 tests + doc-tests) green;
  clippy/fmt clean on both trees.

## Receipt notes

- Sister commit (engine): `7da0c71` — JackDanger/xzippy `decode_7z_streaming`
  (the umbrella's path dep clones master, so the consumption PR's CI
  resolves it without a git pin; the bzip2 slice pinned a branch because
  bzippy2 carries no path deps).
- The `stream-folder` probe branch label covers both streamed shapes
  (bzip2's per-block and LZMA2's per-chunk; the bzip2 slice's text now
  reads the general streamed-folder counter).
- Error-class parity: streamed decodes fail with the engine's own
  (`decode_7z`-class) messages when the stream is corrupt and surface the
  target io error first when the sink is the failing side — the same
  precedence the bzip2 template froze.
