# Adversarial audit over the zippy family — executive summary (2026-12-09, report-only)

Audited HEADs + commands: see purity.md (table) / timing.md (reproduction). Box: linux aarch64, 4 cores, shared; 7zz 25.01 arm64 as oracle. No library code changed.

**A. Purity.** The claim "pure native Rust end-to-end, foreign code bench-only behind gates" is **true for 8 of 9 crates and false as worded for gzippy**.
1. 7zippy, pippyzippy, jumpzippy, jumpzippier, deltazippy, lockzippy(=aeszippy, same sha), bzippy2: PURE-NATIVE (bzippy2 has one libc `madvise`). Every `cc::Build`/`.c`/`.S` in lazippy, xzippy, bzippy2, pippyzippy, jumpzippy, deltazippy, lockzippy is behind `ffi-anchor`; the umbrella feature graph contains 0 `ffi-anchor` lines (`cargo tree -e features`).
2. lazippy (range_coder/decoder.rs:52,72,598,693; decode/rc.rs:169) and xzippy (decode/rc.rs:151) carry hand-written **inline `asm!`** in production decode loops — rustc-assembled, no foreign object code, but not "no assembly". Third-party lzma-rust2 does too.
3. **gzippy 1.0.2 (registry crate that 7zippy actually builds; src == HEAD 18a31e8): NOT-PURE at build level.** `libz-ng-sys` (cmake), `libdeflate-sys` (cc) and `rpmalloc-sys` (cc; via default `pure-rust-inflate→rpmalloc-caches→arena-allocator`) are unconditional/default deps: `cargo build --release --locked` **fails without cmake**, and the C objects are compiled. They are **not linked** into the aarch64 binary (`nm` shows no zng/libdeflate/rpmalloc symbols, release and dev), and 7zippy's call path (`deflate_decode`→`inflate_consume_first`) never touches them or the 1862-line x86_64 `asm_kernel` (parallel gzip decoder only; x86_64 by code-reading, not run).
4. Template sentences (-mhe=on AES route, Swap2/Swap4 coders, BCJ native transforms) are real Rust modules; "in-tree BCJ" lives in jumpzippy, not 7zippy.

**B. Timing gaps.** NEW-GAPs, all on axes the receipts never touch (details/file:line in timing.md):
1. **G1 AES KDF not cached per folder** — 2000 non-solid AES folders `t`: 6.36 s vs 7zz 0.70 s (9×); 20000: 60.7 s vs 0.94 s (≈65×). lockzippy decrypt/mod.rs:241 (5.9 ms per `derive_key`/`encrypt_7z` call). Solid/single-folder AES ties. Largest finding.
2. **G2 memory axis unreceipted** — `t`/`x` hold the whole output (+packed copy): 64 MB member 89.6 MB vs 6.1 MB; 256 MB member 361.7 MB vs 8.8 MB (41×); BLOCK_DECODE knob 626 MB.
3. **G3 Copy folders** — 256 MB `-m0=copy` `t`: 0.19 s vs 0.04 s (4.75×); no census lane for copy.
4. G5 `StreamingLzmaEncoder::push_input` small-push cliff (4 KiB +48%, 512 B 3.97× at a 16 MiB prefix; content-dependent; production caller unaffected); G11 `Archive::parse(&[u8])` copies packed region.
5. STALE-MEASUREMENT G4: the "CBC-encrypt tie vs OpenSSL" receipt is for `HotCbc256`; the route 7zippy calls (`encrypt_7z→encrypt_aes256_cbc`) measures 0.91 GB/s vs 1.54 GB/s.

**Nulls (probed, no gap):** `t` CRC loop (0.6% of wall; serial but inside every census `t` wall), batch/parallel route and per-folder coder re-open for lzma/ppmd/bzip2/deflate at 2000 folders (ours 1.7-2.3× *faster* than 7zz -mmt=2), 20000-member parse (8-15 ms; `l` 5× under 7zz), delta+bcj+lzma2 3-coder chain (+1.8%, noise). Known: BLOCK_DECODE default-off row re-confirmed (2.33 vs 1.16 s). Not probed: xzippy fragment-queue cold paths in isolation, x86_64 anything, thread counts beyond 2 pinned CPUs.
