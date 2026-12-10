# Round-2 adversarial audit of the zippy family — resource axes (2026-12-10, report-only)

Audited: 7zippy main b47dba0 + sibling HEADs identical to round 1 (purity.md table). Box: linux **aarch64**, 4 cores, shared; `perf` unusable on this kernel (cpu-migrations/instructions not measured; `/usr/bin/time`, `/proc` samplers, `strace` used instead); no fleet lock present. Oracle 7zz 25.01. No library code changed.

1. **Purity round-1 verdicts all hold.** All 8 siblings are at their round-1 SHAs; 7zippy's only production addition is one `unsafe { Mmap::map }` (`src/read.rs:152`). 0 `ffi-anchor` in `cargo tree -e features`; no new `build.rs` cc, `extern "C"`, `asm!` or subprocess in production.
2. **gzippy C-compile status unchanged:** `libz-ng.a`, `libdeflate.a`, `librpmalloc.a` still compile in the default build (cmake required); `nm` of the aarch64 binary shows 0 foreign symbols; ldd = libc + libgcc_s. Gate is gzippy's manifest (HEAD == registry 1.0.2).
3. **NEW-GAP (important) O1 — fd exhaustion in `x`/`e`:** `src/cli.rs:1075` opens every member's destination up front. At `ulimit -n 1024`, `7zippy x` of 2000 members fails (EMFILE, 1020 partial files left); `7zz x` succeeds; pre-#104 5bad117 succeeded. `t` unaffected.
4. **NEW-GAP T2 — `extract(idx)` on solid folders:** whole-folder decode per call (`src/read.rs:354`): 400 calls = 122.5 s vs `extract_all` 0.32 s; 7zz stops at the member (0.00 s for an early one). Documented behaviour, no receipt.
5. **NEW-GAP M1/T1 — Deflate size hint dropped** (`src/pipeline/deflate.rs:24` → gzippy `decompress/mod.rs:927-945`): 1.6× member anon at ratio 2×; >4× ratio streams re-decode up to 7 times (strace-confirmed); 0.06 vs 7zz 0.03 s at ratio 164×. gzippy owner carve-out: reported only.
6. **NEW-GAP M2 — raw LZMA and AES chains carry a packed-sized private copy** on top of the member (anon 88.5 vs 64.3 MB). AES: `src/pipeline/mod.rs:410`; raw-LZMA origin not located.
7. **Engine-streaming axis quantified (known-open):** knob-off member decode = 1.0× member private heap (+ mapped archive) vs 7zz 4-10 MB: VmHWM 64 MB member 88-135 MB vs 6-10; 256 MB member 356 vs 8.6 (41×).
8. **Metric note M3:** the 101 MB knob-ON receipt is 4.1 MB anon + 100.2 MB file-backed mmap; quote both.
9. **Round-1 memory rows hold:** Copy 3.1-3.3 MB (< 7zz 5.1), knob-ON 256 MB 104 MB (receipt 101), knob-ON L64 30.7 (29.3).
10. **Covered, re-verified:** knob-off 4-core L256 2.43 s vs 7zz 0.62 s (3.9×, one core of four, G10; knob-ON 0.60 s ties); batch route m2000 0.18 vs 0.65 s; XZIPPY_PAR_THREADS 1 file 7.28→2.22 s; page faults 67k vs 2k follow the member buffer.

**Nulls:** over-subscription of decode workers (switch counts at 7zz's level); `XZIPPY_PAR_THREADS` > cores degrades +40-50% but 7zz `-mmt` does the same or worse (+50%/+110%), so not worse than the comparison; `decode_tap` mutex is `#[cfg(test)]`-only; idle path = 1 thread, 1 ctx switch / 3 s; no RSS drift over 200 parse/drop; no temp files left; `Archive::parse` copy is receipted G11.

**Could not probe:** KDF-cache serialization with distinct salts / unbounded growth (`src/pipeline/aes_folder.rs:57-65`, no salted fixture), mmap truncation SIGBUS, cpu-migrations, perf attribution, x86_64 anything, thread counts above 4.

Details and exact commands: purity.md, resources.md.
