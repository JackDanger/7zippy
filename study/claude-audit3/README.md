# Round-3 verification pass — zippy family, resource axes (2026-12-11, report-only)

Audited: 7zippy `f29951f` (7z#113 merged) + sibling HEADs listed in `purity.md` (xzippy moved to 7da0c71; umbrella now locks bzippy2's unmerged `engine-streaming` branch; gzippy 1.1.0). Box: linux **aarch64**, 4 cores, shared, no fleet lock, `perf` unusable (substitutes: `/usr/bin/time`, `/proc` sampler, `strace`). Oracle 7zz 25.01. **No library code changed** (this PR adds `study/claude-audit3/` only; probe sources are `.rs.txt` / `.py` artifacts, not compiled).

Files: `purity.md` (task 1), `resources.md` (tasks 2+3, every row with command and numbers), `probes/` (sampler, corpus generator, three scratch-crate probe sources).

## (a) Which round-2 fixes verify live

| fix | verdict | evidence (details in resources.md §A) |
|---|---|---|
| 7z#107 FD pool + KDF hygiene | **VERIFIED** | 2000-member Copy archive `x`/`e` at `ulimit -n 128`: rc 0, 2000 files, tree identical; peak fds 69 (cap 64) vs 2004 in round 2. KDF code-read verified (SHA-256 key, cap 16, derive outside the lock); 2000-folder AES `t` 0.24-0.31 s vs 7zz 0.69 s. Distinct-salt runtime **not** exercised (no producer). Two defects beside it: **G1, G2**. |
| 7z#109 `extract(idx)` memo + mmap guard | **VERIFIED** | 400 calls over a 32 MB solid folder: **0.278 s** (hits 398 / miss 1) vs 122.55 s in round 2. Open-time and slice-time truncation → clean `InvalidArgument`. Truncating a 100 MB archive mid-decode still SIGBUSes (rc 135) — the documented residual. Beside it: **G3, G4**. |
| 7z#108 bzip2 streaming | **VERIFIED** | B64 `t`: peak anon 66.6 → **3.3 MB**, branch `stream-folder`, byte-identical. |
| 7z#110 + gzippy 1.1.0 | **PARTLY**: the restart ladder is gone (**VERIFIED**: DR64 0.091 → 0.048 s, 7 growth/restart steps → one exact allocation); the "~1.6× peak row closed" claim is **NOT verified**: D64 peak anon is **102.5 MB, identical to round 2**, and gzippy 1.0.2 vs 1.1.0 give the same VmHWM (138.3 vs 138.4 MB). **G5**. |
| 7z#112 LZMA2 chains + AES pair | **VERIFIED** | L256 knob-off `t`: VmHWM 362 → **101 MB** (anon 256 → 0.7), wall 2.33 → 2.24 s; knob-ON unchanged (102 MB, 1.12 s); A64 116 → 52 MB, 0.60 → 0.57 s; `x` byte-identical (sha256) on 6 codecs + L256 knob off/on. |

Standing walls spot-checked (not the census): batch route 2000 LZMA2 folders `x` 0.20 s vs 7zz `-mmt=4` 0.70 s (3.5×; r2 tree 0.21 s); knob-ON L256 1.13 vs 7zz 1.18 s (tie); knob-off 2.24 vs 1.18 s (the known G10 row). The v28 decode-lane census numbers were **not** re-run.

## (b) NEW-GAPs (mechanism at file:line; classes and numbers in resources.md §B)

1. **G1 — `x`/`e` over an existing larger file leaves the stale tail (output corruption), regression from 7z#107.** 5-byte member, 100,000-byte pre-existing destination: result stays 100,000 bytes (`SHORTXXXX…`), rc 0; 7zz and the round-2 tree give 5 bytes. `src/read.rs:1446-1450` `FdPool::get_or_open` opens with `.truncate(false)`; `src/cli.rs:1034-1081` `extract_file_targets` no longer creates/truncates/sizes (its docstring still claims it does). *Most important finding of the pass; outside the resource axes, found on the fd route.*
2. **G5 — gzippy inflate's unbounded thread-local Huffman-table cache** (`gzippy src/decompress/inflate/consume_first_decode.rs:33-35`, insert at `:2419-2434`, no eviction): ~36 MB resident on a 64 MB deflate member (the unchanged D64 1.6× row), and it **stays resident on the calling thread** after the call: 39.5 / 29.4 / 10.1 MB of `RssAnon` left after a library `extract(0)` + reader drop (D64 / DR64 / 16 MB member) vs 0.25 MB for lzma2/bzip2.
3. **G7 — quadratic plan building in members of a solid folder:** `src/container/streams.rs:147` (`unpack_stream_sizes[base..slot].iter().sum()` per member, called from `src/read.rs:593,823,2264`). 200k tiny members, one folder: `t` **2.72 s vs 7zz 0.11 s** (0.09/0.26/0.83/2.72 s at 25k/50k/100k/200k). Pre-existing (round-2 tree 2.98 s), no receipt scales past 2000 members.
4. **G6 — raw LZMA holds a packed-sized zero-padded copy** (round-2 M2 origin now located): lazippy `src/decode/rc.rs:77-82` `padded_copy` (cap `:73`, 128 MiB); Z64 anon 88.2 MB vs 7zz 5.4 MB.
5. **G8 — `7zippy a` holds all inputs in memory:** `src/cli.rs:373-388`; 2000 files / 32.8 MB → 114 MB anon (7zz 3.9 MB); one 64 MB file → 145 MB (7zz -mx1 8.1 MB).
6. Low-severity: **G2** FD cap is the constant 64 (`read.rs:1419`), so `ulimit -n` ≤ ~70 still fails where 7zz works at 8 (and the error is mislabelled `invalid header: extract write`, `read.rs:1480,1512,2106`); **G3** the memo is one slot — two interleaved folders = 0 hits / 40 misses, 5.37 s for 40 calls (`read.rs:310-313,486-493`); **G4** no single-flight — 4 concurrent cold calls = 3 full decodes (user 0.81 vs 0.27 s, VmHWM 111 vs 47 MB), and the memo pins one folder (65.8 MB anon after a 64 MB `extract`) until the reader drops.

Also noted (not a resource gap): the umbrella lock depends on bzippy2's **`engine-streaming` git branch** (a4a412a), absent from bzippy2 `main` — a provenance/reproducibility row (purity.md).

## (c) Explicit nulls

* **Purity: no new leak.** 0 `ffi-anchor` in `cargo tree -e features`; no new `build.rs` cc, `extern "C"`, real `asm!`, or subprocess in production; umbrella's only `unsafe` is the mmap (`read.rs:202`). The gzippy default-build C objects row **still stands** and still compile-but-not-link: `libz-ng.a`, `libdeflate.a`, `librpmalloc.a` are built (cmake required — a default build without cmake fails), `nm` of the aarch64 binary shows 0 foreign symbols, `ldd` = libc + libgcc_s.
* **FD-pool lock contention:** none visible (`x` 2000-folder batch 0.20 s vs 0.21 s on the pre-#107 tree).
* **KDF duplicate work on a cold cache:** not measurable (AES 2000-folder user 0.71 vs 0.68 s non-AES).
* **Encode-side fds:** `a` of 2000 inputs at `ulimit -n 128` rc 0.
* **Threads / wakeups:** worker counts 2-3 as 7zz; no change to the scoped-thread design since round 2 (C4 not re-run).
* **Not probed:** distinct-salt KDF runtime, v28 census re-run, x86_64, perf attribution / cpu-migrations, >4 threads.

## (d) Doc errata for round-1/2 receipts

* **round-2 resources.md M1 mechanism was partly wrong.** It attributed D64's 1.6× to the over-sized/zeroed estimate buffer and the restart ladder; the zero pages were never resident. The restart ladder is real (and now fixed for high-ratio streams), but the extra ~36 MB of anon on D64 is the gzippy table cache (G5) and survives the fix. Consequence: the "~1.6× peak row closed" wording in STATUS.md:34 / PR #110 / the lane notes should read "restart ladder closed; ~1.6× peak remains (gzippy table cache)".
* **round-2 M2 "raw-LZMA origin not located"** → lazippy `src/decode/rc.rs:77-82` `padded_copy`. The AES half of M2 is now 88.6 → 24.6 MB (the remaining packed copy is `src/pipeline/mod.rs:410`, acknowledged in `study/engine-streaming-chains.md`).
* **round-2 O1** was fixed as claimed, but the fix traded the fd bound for the lost truncate (G1); the `cli.rs:1034` docstring ("pre-create (or truncate) … and size it") is stale.
* **STATUS.md:34** still says "Engine streaming for LZMA chains / AES follows the landed bzip2 template if the owner wants the remaining knob-off RSS" — superseded by 7z#112 (verified above); the remaining knob-off whole-Vec rows are raw LZMA, PPMd (anon 68.3 MB P64) and Deflate (102.5 MB D64).
* **round-2 purity.md** quoted `unsafe` at `read.rs:152`: now `read.rs:202`; xzippy HEAD is no longer 07e5279 (now 7da0c71) and bzippy2 is no longer a path dependency of the umbrella.
* **study/extract-idx.md** (the #109 receipt) states the memo "holds one folder output … peak RSS does not move" — true for its 32 MB folder; for a 64 MB single-member folder the reader keeps 65.8 MB anon after `extract` returns (G4); worth one sentence.

No decision-log entries: this pass made no judgment calls that change code.
