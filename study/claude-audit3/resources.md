# Round 3 — Task 2+3: fix verification and new-gap hunt on the resource axes (2026-12-11, report-only)

**Conditions (printed, not hidden).** linux **aarch64**, 4 cores, 31 GB, shared box, load 0.7-1.1 (`uptime`), **no fleet lock** (`/tmp/jz-fleet` absent), **`perf` unusable** (no cpu-migrations / cycles / instructions; substitutes: `/usr/bin/time -f '%e %U %S %M'`, a `/proc/<pid>/status` 2 ms sampler `probes/samp.py` → peak `RssAnon`/`RssFile`/`VmHWM`/`Threads`/`/proc/pid/fd`, and `strace`). Oracle `7zz 25.01 (arm64)` from 7-zip.org (`/tmp/a3/7z/7zz`). Umbrella `f29951f`, siblings per purity.md, `cargo build --release --locked` with strip off (cmake from a venv). `taskset -c 0,1` for memory rows (round-1/2 comparability), `-c 0-3` where stated. Rows are 3 runs, single machine, one synthetic corpus family (word-salad text, `probes/gen.py`): magnitude confirmation, not census rows. Old trees for A/B: `18788ff` (pre-#112), `b47dba0` (round-2 audited tree) built in worktrees. Probe sources: `study/claude-audit3/probes/` (library probes are `.rs.txt` — scratch crates depending on the umbrella by path; none are in the library).

Row classes: **COVERED** (standing receipt) / **STALE-RECEIPT** / **NEW-GAP** / **NULL**; fix rows: **VERIFIED** / **NOT-VERIFIED**.

---

## A. Fix verification (the five round-2 fixes)

### A1. 7z#107 — FD-pool destinations + KDF hygiene → **VERIFIED, with two defects found beside it (G1, G2 below)**

Corpus: 2000 files × 2 KB random bytes, `7zz a -t7z -m0=Copy -mmt=2 m2000copy.7z` (4.1 MB).

| row | command | result |
|---|---|---|
| `x` at ulimit 128 | `(ulimit -n 128; cd o; 7zippy x ../m2000copy.7z)` | **rc 0, 2000 files**, `diff -r` vs source: identical (round 2: EMFILE at 1024, 1020 partial files) |
| `e` at ulimit 128 | same with `e` | rc 0, 2000 files |
| peak fds | `/proc/pid/fd` sampler | **69** (pool cap 64 + 5 base; round 2: 2004) |
| `strace -c` | `openat 2012 (2 err), pwrite64 2000, close 2010` | one open/close per member |
| smaller limits | `ulimit -n 40` / `16` | **rc 1** `invalid header: extract write: Too many open files`, 37 / 13 files left; **7zz x -y succeeds at 40, 16 and 8** → see **G2** |

KDF cache (read, `src/pipeline/aes_folder.rs:45-97`): key = `(power, salt, SHA-256(salt‖password))` — plaintext not retained; `KDF_CACHE_CAP = 16` (:63), clear-plus-replace at :93; lock released before `derive_key` (lookup :80-84, derive :88, insert :91-94) — **verified by reading**. Runtime: 2000-folder AES archive (`7zz a -ppw -ms=off`, same password): `t -ppw` ours **0.24-0.31 s** (4 cpus) / 0.36 s (2) vs 7zz 0.69/0.68 s; user 0.71 vs 0.69-0.66 (no sign of the KDF being re-run per folder; at most `threads-1` redundant 16 ms KDFs on a cold start, ≈ 50 ms CPU, not measurable here). **Not exercised at runtime:** distinct-salt keys / the 16-entry clear (no salted fixture producer: 7zz and lockzippy write `has_salt=0`).

### A2. 7z#109 — `extract(idx)` memo + mmap truncation guard → **VERIFIED (memo, open-time guard, slice-time guard); mid-read race remains as documented**

Probe `probes/reader-probe.rs.txt` (scratch crate, `Archive::from_file` + one hoisted `reader()`); corpus `m2000s.7z` = 2000 × 16 KB solid LZMA2 (one 32 MB folder, 12.2 MB):

| row | command | result |
|---|---|---|
| 400 calls, one reader | `taskset -c 0,1 probe loop m2000s.7z 400` | **0.278 s**, counters `(hits 398, misses 1)`; round 2: 122.55 s |
| `extract_all` | `probe all` | 0.292 s |
| fresh reader per call | `probe fresh m2000s.7z 10` | 2.43 s (243 ms/call) — the documented unchanged contract |
| open-time truncation | `7zippy t` on `head -c 600000` / `head -c 20` | clean `invalid argument … (file truncated?)`, rc 1 |
| late truncation (map live → `set_len(512)` → `extract`) | `probe late late_<a>.7z 5` ×{m2000s, m2000n} | clean `InvalidArgument("packed stream … lies beyond the archive file's current 512 bytes")`, no fault |
| truncation mid-decode | `7zippy t race.7z` (100 MB archive, `truncate -s 5000000` 0.4 s into a 1.1 s decode) | **SIGBUS, rc 135** — the residual window the receipt (`study/extract-idx.md` §SIGBUS-2: "the guard divides it, it cannot close it") already documents → **COVERED** |

Beside the fix: **G3/G4** (memo semantics) below.

### A3. 7z#108 — bzip2 engine streaming → **VERIFIED**
`B64.7z` (64 MB, `7zz -m0=bzip2 -mx=3`): `7ZIPPY_MEM_PROBE=1 … t` → branch `stream-folder`, **peak anon 3.3 MB** (VmHWM 24.7 MB = 21.4 MB mapped archive), round 2: 66.6 / 88.5 MB. Wall 0.79 s vs 7zz 0.64 s (2 cpus; round 2: 0.81 vs 0.64-0.70 — unchanged, not chased). `x` output sha256 == source.

### A4. 7z#110 + gzippy 1.1.0 — deflate declared size → **VERIFIED for the restart ladder; the "~1.6× peak" claim is NOT verified (STALE-RECEIPT, finding G5)**

`probes/gzippy-seq-probe.rs.txt` / `gzprobe` against registry `gzippy =1.0.2` (`deflate_decode`) vs `=1.1.0` (`decompress_raw_declared`), same packed bytes, `taskset -c 0,1`, 3 runs each:

| stream | 1.0.2 `deflate_decode` | 1.1.0 `decompress_raw_declared` |
|---|---|---|
| DR64 (64 MB out, packed 1.70 MB, ratio 40×) | wall **0.091 s**, VmHWM 119.3 MB; `strace` mmaps: 1.7→3.3→6.5→13.6→27.1→54.3→**108.5 MB** (7 RW growth steps, restarts) | wall **0.048 s**, VmHWM 98.3 MB; **one** 67.1 MB output mmap, no re-decode |
| D64 (64 MB out, packed 32.3 MB, ratio 2×) | 0.155 s, VmHWM **138.3 MB** | 0.155 s, VmHWM **138.4 MB** (identical) |

End-to-end `7zippy t DR64.7z` (7zippy, `deflate.rs:24-34` passes `unpacked_size`): 0.06 s vs 7zz 0.05 s (3 runs; round 2: 0.06 vs 0.03); peak anon 92.7 MB vs 7zz 1.4 MB. `7zippy t D64.7z`: **peak anon 102.5 MB, VmHWM 135.6 MB — identical to round 2** (the "~1.6× peak row closed" in STATUS.md:34 / PR #110 does not hold on D64: see G5).

### A5. 7z#112 — LZMA2 chains + AES-pair knob-off streaming → **VERIFIED (356 → ~100 MB, walls tied, byte-identical)**

Peak = `RssAnon / RssFile / VmHWM` MB via `samp.py` (`taskset -c 0,1`), branch = `7ZIPPY_MEM_PROBE=1` printout:

| archive | route (probe) | ours anon / file / VmHWM | 7zz anon / VmHWM | round-2 ours VmHWM |
|---|---|---|---|---|
| L256 `t` knob-off (256 MB lzma2) | `stream-folder` | **0.7 / 98.0 / 98.7** | 4.2 / 8.6 | 356.4 (anon 256.3) |
| L256 `t` knob-ON (`7ZIPPY_BLOCK_DECODE=1`) | `block-jobs` (257 samples) | 4.1 / 98.0 / 102.1 | same | 104.4 |
| L64 `t` knob-off | `stream-folder` | 0.7 / 26.1 / 26.8 | 4.2 / 8.6 | 90.8 |
| A64 `t -ppw` (AES→LZMA2) | `stream-folder` | **24.6** / 26.2 / 50.7 | 4.8 / 9.2 | 115.2 |

A/B against pre-#112 `18788ff` (same box, `/usr/bin/time`, 3 runs each, no other jobs): L256 `t` knob-off **2.33 s → 2.24 s**, maxrss 362,240 → **100,864 KB**; L256 knob-ON 1.12 / 1.12 s, 103.4 / 103.4 MB (unchanged); A64 `t` 0.60 → 0.57 s, 116.5 → 51.7 MB; L256 `x` knob-off 2.43 → 2.33 s, 362.4 → 100.9 MB. `sha256` of `x` output == source for L64, Z64, B64, P64, D64, A64 and L256 knob-off/on. **Walls tie, memory falls**, as claimed. Remaining 24.6 MB anon on A64 = a packed-sized copy: `src/pipeline/mod.rs:403-410` (`eval_coder` `.to_vec()` of the packed slice for the in-place AES coder) — acknowledged in `study/engine-streaming-chains.md` ("the ciphertext Vec remains") → **COVERED**, but round-2's M2 AES wording (88.6 → 24.6 MB) is now stale in the table sense (see Errata).

Standing walls spot-check (not the full census): knob-off L256 vs `7zz t -mmt=2`: 2.24 s vs 1.18 s (one core; G10 covered); knob-ON 1.13 vs 1.18 s (tie, 0.96×); L64 knob-off 0.56 vs 0.30 s, A64 0.57 vs 0.30 s (same cause); **batch route, 2000 non-solid LZMA2 folders**: `x` 4 cpus ours **0.20 s** (r2 tree 0.21 s) vs `7zz x -mmt=4` **0.70 s** (3.5×); `t` 2 cpus 0.47-0.66 s (build still running in the background for the first row) / 0.36 s (AES) vs 7zz 0.71-0.77 / 0.68 s; AES 2000-folder 0.24-0.31 s vs 0.69 s. The v28 decode-lane census itself (1.011/1.016/0.925/1.106/1.069/0.935) was **not re-run** here (needs the lane harness; out of this pass's scope).

---

## B. New gaps (routes no standing receipt covers)

| # | surface | axis | measurement | mechanism (file:line) | class |
|---|---|---|---|---|---|
| **G1** | `x`/`e` over an **existing larger file** leaves the stale tail — corrupt output | correctness (found while probing fds) | archive member = 5 bytes (`SHORT`); destination pre-exists as 100,000 × `X`: `7zippy x` (HEAD f29951f **and** 18788ff) → size **100000**, content `SHORTXXXXXXXX…`, rc 0, no error; `7zippy e` same; `7zz x -y` → size 5; round-2 tree b47dba0 → size 5 (truncates) | `src/read.rs:1446-1450` `FdPool::get_or_open` opens `.write(true).create(true).truncate(false)` and nothing sizes/truncates the file; `src/cli.rs:1034-1037` docstring still says "pre-create (or truncate) … and size it" but `extract_file_targets` (:1040-1081) no longer does since #107 removed `File::create`. The member CRC is computed over the decoded stream, not the file, so nothing flags it. **Regression introduced by 7z#107** (b47dba0 truncated). | **NEW-GAP (important; data integrity — outside the resource axes, found on the fd route)** |
| **G2** | FD pool cap is a constant, not derived from `RLIMIT_NOFILE` | fd | `ulimit -n 40` and `16`: rc 1 `extract write: Too many open files`, 37/13 of 2000 files written; peak fds 69 at the default; 7zz succeeds at `ulimit -n 8` (5 fds) | `src/read.rs:1419` `FD_POOL_CAP = 64`; the comment at :1409 reasons from "the smallest `ulimit -n` 1024". Also the error is reported as `invalid header: extract write: …` (`read.rs:1480,1512,2106` map every write io error to `invalid_header`). | NEW-GAP (low: the receipted 128-limit passes; limits < ~70 fail; error class misleading) |
| **G3** | `extract(idx)` memo is **one slot**: two interleaved folders re-decode every call | time | `m2f.7z` = 2 solid folders (`-ms=1000f`, 16 MB each): `probe alt m2f.7z 10 1500 40` → **5.37 s, counters (0 hits, 40 misses)** = 134 ms/call; same archive, in-folder order `probe loop … 400` → 0.139 s (398 hits) | `src/read.rs:310-313` single `Option<MemoSlot>`, replaced on a folder change (:486-493). Documented ("holds at most one folder"), but no receipt prices the alternating / name-sorted access pattern — it falls back to the pre-fix quadratic behaviour. | NEW-GAP (low; embedder-pattern dependent) |
| **G4** | memo has no single-flight: concurrent cold `extract(idx)` calls each decode the folder; memo pins one folder per reader | time/memory | 4 threads on one reader, 3 non-empty members, same cold folder (m2000s): counters **(0 hits, 3 misses)**, user **0.81 s vs 0.27 s** (1 thread), VmHWM **111 MB vs 47 MB**, wall unchanged (0.28 s, 4 free cpus). Retention: `retain` mode, single 64 MB member: `RssAnon` after the call **65.8 MB** (memo), → 0.25 MB after the reader drops; peak VmHWM 157 MB (decode + `to_vec` + memo) | `src/read.rs:452-493`: the lock is dropped before the decode (:470-489) and re-taken to store; `Arc<Vec>` output retained until reader drop. Documented trade-off in the PR (`study/extract-idx.md`: "holds at most one folder output … drops at reader drop"); the concurrency duplication and the 1× retention are not priced. | NEW-GAP (low; N× CPU/heap only under concurrent cold calls) |
| **G5** | **gzippy inflate keeps an unbounded thread-local Huffman-table cache** — ~36 MB resident on a 64 MB member, retained after the call on the caller's thread | memory | D64 (deflate 2×): `7zippy t` anon **102.5 MB** (= 64 output + ~36 cache; **same as round 2 and unchanged by #110**); `strace -f -e mmap` shows, after the exact 67.1 MB output buffer, a doubling `Vec`/hash ladder 143,360 → … → **35,770,368** bytes inside `decompress_raw_declared`. DR64 (packed 1.7 MB): the same ladder to the same 35.77 MB. Retention: library `extract(0)` (decode on the caller's thread), then drop the output **and** the reader: `RssAnon` **39.5 MB (D64), 29.4 MB (DR64), 10.1 MB (16 MB member)** stay resident vs 0.25 MB for lzma2/bzip2; sequential distinct streams on one thread (`gzprobe seq`): RSS-after-drop 24.6 → 34.3 → 44.8 → 64.3 MB (plateau when fingerprints repeat) | gzippy `src/decompress/inflate/consume_first_decode.rs:33-35` `thread_local! TABLE_CACHE: HashMap<TableFingerprint,(LitLenTable,DistTable)>`; `decode_dynamic` (:2355-2370) sends **every** dynamic block to `decode_dynamic_fallback`, whose `TABLE_CACHE.insert` at :2419-2434 has no cap/eviction; only `reset_cache_stats` (:149) clears it, and nothing in the production path calls that. (`SPEC_CACHE` at :37 / `specialized_decode.rs:360-365` is likewise unbounded but unused by this route.) | **NEW-GAP** (gzippy owner carve-out: reported, not judged; the 7zippy symptom is the standing D64 1.6× row) |
| **G6** | **raw LZMA (single coder) holds a packed-sized zero-padded copy** (round-2 M2: origin "not located") | memory | Z64 (`-m0=lzma -mx=3`, 64 MB, packed 25.3 MB): `t` peak anon **88.2 MB**, VmHWM 114.6 MB (= 64.3 + 24); 7zz 5.4 / 9.8 MB. Direct `lazippy::decode::decode_7z` probe: `mmap(25,264,128)` appears right after the 67 MB output allocation (strace) | lazippy `src/decode/rc.rs:77-82` `padded_copy` (`Vec::with_capacity(body.len()+CHUNK_PAD)` + `extend_from_slice`), used by the padded range-coder mode up to `PADDED_INPUT_CAP = 1<<27` (:73). Deliberate speed trade (lazippy#25 "zero-padded input"), not receipted as a memory cost; `study/engine-streaming-chains.md:50` leaves raw LZMA1 out of the quantified set | NEW-GAP (named mechanism; owner trade-off) |
| **G7** | `t`/`x`/`extract_all` plan building is **quadratic in members of a solid folder** | time | one solid LZMA2 folder, tiny members (`7zz a -ms=on`, 200k files, 888 KB archive): `7zippy t` **2.72 s vs 7zz 0.11 s** (24×), peak anon 77.5 vs 22.9 MB; scaling 25k / 50k / 100k / 200k members = **0.09 / 0.26 / 0.83 / 2.72 s** (×2.9, ×3.2, ×3.3 per doubling) vs 7zz 0.01 / 0.03 / 0.05 / 0.11 s; `x` 6.19 s vs 4.35 s; round-2 tree b47dba0 `t` 2.98 s (**pre-existing, not a regression**); `l` is fine (0.15 s vs 0.54 s) | `src/container/streams.rs:147` `folder_offset_for_substream`: `self.unpack_stream_sizes[base..slot].iter().sum()` is O(slot) and is called once per member at `src/read.rs:593`, `:823`, `:2264` (`build_target_plans`) → O(n²). (`read.rs:402` `substream_slot` is the same shape for `extract(idx)`: `files[..idx].iter().filter().count()`.) No receipt scales members past 2000 (G7 = batch route 2000 folders; memory-axis m2000). | **NEW-GAP** |
| **G8** | `7zippy a` holds the whole input (and the encoded output) in memory | memory | 2000 files / 32.8 MB total: peak anon **114 MB** (7zz `-ms=off -mx1` 3.9 MB); one 64 MB file: **145 MB** (7zz `-mx1` 8.1 MB; levels differ, so no wall claim) | `src/cli.rs:373-388` reads every input with `std::fs::read` into `contents: Vec<Vec<u8>>` before encoding; `ArchiveBuilder` takes owned buffers. `study/memory-axis.md` covers `t`/`x` only. | NEW-GAP (memory only; `a` is Phase-1 whole-file by design) |

## C. Explicit nulls / covered rows re-checked

| surface | measurement | class |
|---|---|---|
| concurrency of fd-pool lock | batch route 2000 LZMA2 folders `x`, 4 cpus: new 0.20 s vs r2 tree 0.21 s (3 runs each) — the pool mutex + lazy open costs nothing visible; opens under the pool lock are ~19 µs (`strace -c`) | NULL |
| KDF cold-start duplicate work | AES 2000-folder user 0.71 vs non-AES 0.68 (4 cpus) | NULL |
| idle / wakeups, thread counts | `samp.py` maxThreads: ours 2-3 (knob-off/knob-ON), 7zz 2-3; fd peak 4-5 (`t`), 69 (`x`, 2000 members) | NULL (round-2 C4 not re-run; no change to the scoped-thread design in #107-#113) |
| `a` with 2000 inputs under `ulimit -n 128` | rc 0, 1.01 s, 18.2 MB archive; `7zz t` OK (`a` reads each file once, holds no fds) | NULL (fd axis); memory = G8 |
| mid-decode truncation SIGBUS | reproduced (A2) | COVERED (`study/extract-idx.md`) |
| knob-off wall vs 7zz | L256 2.24 vs 1.18 s (one core vs two) | COVERED (G10) |
| round-1 memory rows | Copy `t` and the batch `m2000` not re-run beyond the 2000-member copy `x` (maxrss 8.2 MB at the 2000-member copy archive); L256 knob-ON 102.1 MB (receipt 101) | holds |

## D. Not probed

* KDF cache with **distinct salts** (no salted producer; code-read only). * The v28 decode-lane census (needs the lane harness). * x86_64 anything. * cpu-migrations / perf attribution (perf unusable). * Thread counts above 4. * Windows/macOS fd semantics.
