# Round 3 — Task 1: purity re-check (2026-12-11, report-only)

Box: linux **aarch64**, 4 cores, shared, load 0.7-1.1, no `/tmp/jz-fleet` lock present, `perf` unusable (`perf stat true` → "perf not found for kernel 6.8.0-1073"). Link/symbol facts below were observed on aarch64; x86_64-only code is read, not run. Fresh clone of every sibling into `/tmp/a3/<crate>` (path deps resolve as `../<crate>`; `lazippier -> xzippy` symlink), umbrella = this clone at `f29951f` (7z#113 merged).

## Audited state

| repo | HEAD | vs round 2 |
|---|---|---|
| 7zippy | f29951fdf0d16bdc1334d5ac3458937144cf7e8a | b47dba0 → f29951f (#106-#113) |
| lazippy | d82058b | same |
| xzippy (= `lazippier` alias) | **7da0c71** (#24 `decode_7z_streaming`) | 07e5279 → 7da0c71 (moved) |
| bzippy2 | main 64d4178 (same); **umbrella locks `engine-streaming` branch a4a412a**, which is NOT on `main` (`git branch -r --contains a4a412a` → only `origin/engine-streaming`) | umbrella dep changed from path to git-branch |
| pippyzippy | b1c8396 | same |
| jumpzippy | 49295b9 | same |
| jumpzippier | 0f371f4 | same |
| deltazippy | 983912c | same |
| lockzippy (= aeszippy) | 204d86b | same |
| gzippy | 1606193a (tag v1.1.0 = registry `gzippy 1.1.0`; `diff -rq ~/.cargo/registry/src/*/gzippy-1.1.0/src /tmp/a3/gzippy/src` → identical) | 18a31e8/1.0.2 → 1.1.0 (`Cargo.lock` pins registry 1.1.0) |

## Verdict per crate (all unchanged in kind)

| crate | verdict | receipt |
|---|---|---|
| 7zippy | **PURE-NATIVE** (one `unsafe` = mmap) | `grep -rnE 'extern "C"\|#\[link\|asm!\|global_asm\|Command::new\|core::arch\|target_feature\|unsafe ' src --include=*.rs \| grep -v '^src/tests'` → `src/read.rs:202` `unsafe { memmap2::Mmap::map(&file)? }` (moved from :152) + 3 "unsafe path in archive" string hits. `build.rs`: `grep -nE 'cc::\|Command\|\.c"\|\.S"' build.rs` → empty. No `.c/.S/.s/.cpp/.asm` outside `fuzz/`. |
| lazippy | NATIVE RUST + inline `asm!` (production: `range_coder/decoder.rs:52,72,598,693`, `decode/rc.rs:169`); `build.rs` gcc/nm/objcopy only in `build_ffi_anchor()` behind `CARGO_FEATURE_FFI_ANCHOR`; `ffi_anchor.rs:29 extern "C"` bench-only | grep + build.rs read |
| xzippy | NATIVE + one inline `asm!` (`src/decode/rc.rs:151`); `build.rs` `cc::Build` at :41,:72 all `#[cfg(feature="ffi-anchor")]` | |
| bzippy2 | PURE-NATIVE + libc `madvise` (`src/hugebuf.rs:25`); `build.rs` cc/cmake gated `#[cfg(feature="ffi-anchor")]` (:11,:55,:76) | |
| pippyzippy / jumpzippy / jumpzippier / deltazippy | PURE-NATIVE; `build.rs` cc entries gated `ffi-anchor` | |
| lockzippy (= aeszippy) | PURE-NATIVE; perl/make/openssl/mbedtls in `build.rs` gated `ffi-anchor`; `ffi_anchor.rs:13 unsafe extern "C"` gated | |
| gzippy 1.1.0 | **BUILD-GRAPH NOT-PURE (unchanged owner-call row); LINKED BINARY PURE** | below |

Bench-only gate: `cargo tree --locked -e features | grep -ciE 'ffi-anchor|ffi_anchor|ffi-oracle|isal'` → **0**.

New leaks hunted since round 2: none. Umbrella production `src/` has no `Command::new`, no `extern "C"`, no `asm!`; no sibling gained a build.rs cc entry outside `ffi-anchor`.

## gzippy default-build C objects — owner-call row STILL STANDS, still compile-but-not-link

```
cd /tmp/a3/7zippy && cargo build --release --locked        # without cmake on PATH:
   → libz-ng-sys build script: "is `cmake` not installed?" → build failed (re-proves: a default build needs cmake)
PATH=/tmp/a3/venv/bin:$PATH CARGO_TARGET_DIR=/tmp/a3/tgt CARGO_PROFILE_RELEASE_STRIP=false cargo build --release --locked   # 49.6 s, ok
find /tmp/a3/tgt/release/build -name '*.a'
   → libdeflate.a, librpmalloc.a, libz-ng.a (×2: build/ and lib/ copies)
cargo tree --locked -e all -i libz-ng-sys   # ← flate2 1.1.9 {zlib-ng, any_c_zlib} ← gzippy 1.1.0 ← sevenzippy
cargo tree --locked -e all -i libdeflate-sys # ← gzippy 1.1.0 (+ libdeflater)
cargo tree --locked -e all -i rpmalloc-sys   # ← gzippy feature rpmalloc-caches ← pure-rust-inflate ← default ← sevenzippy
cargo tree --locked -e all -i cmake / cc      # cmake v0.1.58, cc v1.2.62 are [build-dependencies] of libz-ng-sys
nm tgt/release/7zippy | grep -vE ' _R|_ZN' | grep -E ' [TtDdBbWw] ' | grep -iE 'zng|zlib|libdeflate|rpmalloc|rpfree|adler32|crc32|isal|mz_|BZ2|lzma_|aes_|SHA|EVP'   → no output
nm tgt/release/7zippy | grep -ciE 'rpmalloc|libdeflate|zng_|deflate_decompress'   → 10, all Rust-mangled gzippy symbols (`_RNv…gzippy…libdeflate_entry/libdeflate_decode`: Rust ports named after libdeflate), 0 C symbols
nm -D … | grep ' U '  → libc/pthread/_Unwind_* only; ldd → libgcc_s.so.1, libc.so.6, ld-linux
```

Verdict: **unchanged**. The default build still *compiles* libz-ng (cmake), libdeflate and rpmalloc (cc) because gzippy 1.1.0's manifest keeps `flate2{zlib-ng}`, `libdeflater`/`libdeflate-sys`, `libz-ng-sys` as unconditional dependencies and `rpmalloc-sys` through default `pure-rust-inflate → rpmalloc-caches → arena-allocator`; the static archives are **not linked** into the aarch64 binary (0 foreign symbols; linker GC) and 7zippy's Deflate calls (`src/pipeline/deflate.rs:24`, `deflate64.rs`) reach gzippy's Rust inflate only. `git diff --stat v1.0.2..v1.1.0` touches 48 files (mostly a `vendor/libdeflater-1.27.0` tree in the repo plus the declared-size API and a 40-line `Cargo.toml` change); no new link edge appears in the built binary. The gate is gzippy's manifest; it has not moved.

## New purity-adjacent note (not a foreign object)

**bzippy2 is a git-branch dependency in the umbrella lock** (`Cargo.toml: bzippy2 = { git = "https://github.com/JackDanger/bzippy2.git", branch = "engine-streaming" }`, `Cargo.lock` → `#a4a412ad`). `origin/main` of bzippy2 (64d4178) does not contain it. A default build therefore fetches code from an unmerged branch of a sibling (needs network on first build; if that branch is rebased/deleted the umbrella lock breaks), and the family-wide "siblings at their main SHAs" claim no longer describes the production graph. Not a purity leak; a reproducibility/provenance row. (The Cargo.toml comment states the intent: return to a sibling path dep on merge.)
