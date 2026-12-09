# TASK A — production-path purity audit (2026-12-09)

Claim attacked: *"the production graph is pure native Rust end-to-end; everything foreign is bench-only behind feature gates."*

## Audited state

| repo | HEAD sha audited (`git rev-parse HEAD` after `git clone https://github.com/JackDanger/<c>.git /tmp/sib-audit/<c>`) |
|---|---|
| 7zippy (umbrella, this clone) | 92da96a5fd4f5ddc9ad37264235ccd8066e25a9e |
| lazippy | d82058bdba4eba10ca3d329b8860ebc442210df8 |
| xzippy (= `lazippier` alias) | 07e5279076b8f158f8ff0620fe7e66c56adcb9b8 |
| bzippy2 | 64d4178efb994976c1db627d3e1494ac08452b6c |
| pippyzippy | b1c8396c7b12a0ec2e910e94c57fb325be7ced98 |
| jumpzippy | 49295b9023f63f44e6c818ca15af08e12e85b4c3 |
| jumpzippier (BCJ2; 7zippy dep, not in the task list) | 0f371f4b10647dd6383c9457d66ad118af05c02a |
| deltazippy | 983912c2e2e5f541fe9187aa2931f522a0506eb1 |
| lockzippy | 204d86b9d4a41c84b4de928cdc771109d9cda3c4 |
| aeszippy | 204d86b9… — **identical sha to lockzippy** (the URL resolves to the same repo; one crate, not two) |
| gzippy | 18a31e832d218ddce737ddaebf919b025383829c (HEAD). **7zippy does not build this**: `Cargo.toml` says `gzippy = { version = "1.0" }` (no path) and `Cargo.lock` pins registry `gzippy 1.0.2`. `diff -rq ~/.cargo/registry/src/*/gzippy-1.0.2/src /tmp/sib-audit/gzippy/src` → empty (src identical to HEAD); `build.rs` differs only by the `ffi-anchor` hook. |

Platform caveat (printed, not hidden): the box is **linux aarch64**. Everything below that is a *link/symbol* observation was made on aarch64. x86_64-only code (gzippy `asm_kernel`, `simd_copy` AVX2) was read, not executed.

Build layout used: `/tmp/lay2/{7zippy (clone of this repo),lazippy,lazippier->xzippy,bzippy2,pippyzippy,jumpzippy,jumpzippier,deltazippy,lockzippy}` (symlinks to the clones, matching the umbrella's `../<name>` path deps).

## Verdict per crate (one line each)

| crate | verdict | receipts |
|---|---|---|
| 7zippy | **PURE-NATIVE** | `grep -rnE 'extern "C"\|#\[link\|asm!\|global_asm\|Command::new\|core::arch\|target_feature\|unsafe' src --include=*.rs` outside `src/tests` → only two string hits (`"unsafe path in archive"`, cli.rs:933/969) + `#![deny(unsafe_op_in_unsafe_fn)]` (lib.rs:11). `build.rs` compiles nothing: it only copies `scripts/pre-commit`,`pre-push` into `.git/hooks` (side effect on the developer's `.git`, not foreign code). No `.c/.S/.s/.cpp/.asm` outside fuzz (`find . -path ./fuzz -prune -o … -print` → empty). |
| lazippy | **NATIVE RUST + hand-written inline `asm!`** (no foreign object code) | `build.rs`: `cc`/`.c`/`.S` only inside `build_ffi_anchor()` guarded by `CARGO_FEATURE_FFI_ANCHOR` (build.rs:13); `cargo tree -e features` of the umbrella contains 0 `ffi-anchor` lines. `ffi_anchor.rs` (`extern "C"`, :29) is `#[cfg(feature="ffi-anchor")]` (lib.rs:14). Production `core::arch::asm!`: range_coder/decoder.rs:52 (aarch64 `cmp/csel`), :72 (x86_64 `cmovae`), :598 (aarch64 multi-instruction direct-bits loop, `#[cfg(all(feature="optimization",target_arch="aarch64"))]` at :578), :693 (x86_64 loop, cfg at :673), decode/rc.rs:169 (aarch64). `optimization` is in lazippy's `default`. These are rustc/LLVM-assembled Rust inline asm — no `.S`, no linker-visible foreign symbols — but they are hand-written assembly in the production decode loop. Third-party `lzma-rust2 0.16.2` (production dep) also carries `asm!` (range_dec.rs:191,274). |
| xzippy | **NATIVE RUST + one tiny inline `asm!`** | `build.rs` is entirely `#[cfg(feature="ffi-anchor")]` (build.rs:12,20; `ffi-anchor = ["dep:cc"]`); `asm!` only in decode/rc.rs:151 (aarch64 `lsr/subs/csel/adc` direct-bit step). `Command::new` appears only in `src/tests/oracle.rs`. |
| bzippy2 | **PURE-NATIVE** (+ one libc `madvise`) | `build.rs` gated by `ffi-anchor` (build.rs:11). `extern "C" { fn madvise }` at src/hugebuf.rs:25 = a Linux syscall wrapper for THP advice, not codec code. Codec dep `bzip2 = "0.6"` resolves to `libbz2-rs-sys 0.2.4` (the pure-Rust port): `cargo tree --locked -e normal -i libbz2-rs-sys` → bzip2 ← bzippy2 ← sevenzippy; no `bzip2-sys`/`cc` in the tree. `Command::new("bzip2")` only in src/tests/encode_gates.rs. |
| pippyzippy | **PURE-NATIVE** | grep for `extern "C"/asm!/core::arch/target_feature/libc::/Command::new` in `src/` → no hits at all; only dep `thiserror`; `build.rs` gated by `ffi-anchor` (:11). |
| jumpzippy | **PURE-NATIVE** (Rust intrinsics) | `core::arch::{aarch64,x86_64}::*` intrinsics at src/x86.rs:129,152 (Rust std intrinsics = native Rust). `build.rs` gated (:15). `lzma_rust2` appears only as the byte-identity test backend (ia64.rs:56-62). "BCJ in-tree native transforms": real modules `src/{x86,arm,arm_thumb,ppc,ia64,sparc}.rs`; umbrella calls them at src/pipeline/bcj.rs:100-116. |
| jumpzippier (BCJ2) | **PURE-NATIVE** | build.rs 46 lines, no cc/file(); no `asm!/extern "C"` hits. |
| deltazippy | **PURE-NATIVE** (NEON intrinsics) | `core::arch::aarch64::*` + `#[target_feature(enable="neon")]` at src/lib.rs:112,137,152 (intrinsics). `build.rs` gated (:11). |
| lockzippy (= aeszippy) | **PURE-NATIVE** (RustCrypto + AES intrinsics) | deps `aes 0.9`, `sha2 0.11`, `cbc 0.2`, `cipher`, `getrandom`; `src/encrypt/cbc_hot/fold.rs:26-138` aarch64 AES intrinsics `#[target_feature(enable="aes")]`. `ffi_anchor.rs` (`unsafe extern "C"`, :13) gated at lib.rs:36. `build.rs` (cc/mbedtls/tiny-AES/openssl `rustc-link-lib=static=crypto` at :80-83) entirely `#[cfg(feature="ffi-anchor")]`. |
| gzippy 1.0.2 (as built by 7zippy) | **BUILD-GRAPH: NOT-PURE; LINKED BINARY (aarch64): PURE** | See next section. This is the one place the claim is false as worded. |

## gzippy — the exception, with exact recipe

`gzippy-1.0.2/Cargo.toml` `[dependencies]` are **non-optional**: `flate2 {features=["zlib-ng"]}`, `libdeflater = "1.0"`, `libdeflate-sys`, `libz-ng-sys = "1"`; `[build-dependencies] cc`. Its `default = ["pure-rust-inflate","near-opt-bt-probebudget"]`, and `pure-rust-inflate = ["rpmalloc-caches","asm-kernel"]` → `rpmalloc-caches` → `arena-allocator` → `dep:rpmalloc-sys` (a C allocator). The `ffi-oracle` / `ffi-anchor` / `isal-compression` features are indeed OFF (umbrella `cargo tree -e features | grep -ciE 'ffi-anchor|ffi_anchor|ffi-oracle|isal|oracle'` → `0`), but the C *dependencies* above are not feature-gated at all.

Evidence the C is **compiled** in a production build:
* `cd /tmp/lay2/7zippy && cargo build --release --locked` **fails without cmake**: `libz-ng-sys` runs `cmake … zlib-ng` ("failed to execute command: No such file or directory … is `cmake` not installed?"). A production build therefore *requires* cmake + a C compiler.
* After installing cmake: `find /tmp/lay2/tgt/release/build -name '*.a' -o -name '*.o'` shows `libz-ng.a` (+ ~27 `zlib-ng.dir/*.c.o`), `libdeflate.a` (+ `deflate_decompress.o`, `deflate_compress.o`, `crc32.o`, …), `librpmalloc.a`/`rpmalloc.o`. (`cargo tree --locked -e normal -i libz-ng-sys`, `-i libdeflater`, `-i rpmalloc-sys` all root at gzippy ← sevenzippy.)

Evidence the C is **not linked/run** (aarch64):
* `CARGO_PROFILE_RELEASE_STRIP=false cargo build --release --locked --target-dir /tmp/lay2/tgt` then `nm /tmp/lay2/tgt/release/7zippy | grep -vE ' _R|_ZN' | grep -E ' [TtDdBb] ' | grep -iE 'zng|zlib|libdeflate|rpmalloc|rpfree|adler32|crc32|deflate|isal|mz_'` → **no output** (108 non-Rust text symbols, all `OUTLINED_FUNCTION_*`). Same check on a `dev`-profile binary (`/tmp/lay2/tgtdbg`) → 0. `ldd` → libc + libgcc_s only.
* Source: 7zippy calls only `gzippy::deflate_decode` (= `decompress_raw` → `decompress_raw_bytes` → `inflate_consume_first`, decompress/mod.rs:927-945, serial pure Rust), `gzippy::deflate_encode` (= `compress_raw` → `encode_deflate_bytes_to_vec`), `decompress_deflate64`/`compress_deflate64` (src/pipeline/deflate.rs:24,35; deflate64.rs:26,37). `libdeflater/flate2/libz_ng` are referenced under `#[cfg(any(test, feature="ffi-oracle"))]` (compress/mod.rs:33-34).
* The big hand-written assembly region, `src/decompress/parallel/asm_kernel.rs` (1862 lines; the `core::arch::asm!` at :404, Intel-syntax x86_64) is `#[cfg(asm_kernel)]` = `asm-kernel` feature (default) ∧ `x86_64` ∧ `linux` (build.rs:93-107). Its only caller is `parallel/marker_inflate.rs:3185-3278` — the parallel single-member **gzip** decoder, not reachable from `deflate_decode`. rpmalloc is used only by `parallel/rpmalloc_alloc.rs:390-762` (same parallel decoder). So even on x86_64 the 7zippy call path should not hit `asm_kernel`/rpmalloc — **READ, not executed on x86_64** (no x86_64 box).
* Other gzippy `asm!`: `matchfinder/common.rs:179`, `ldx/matchfinder_common.rs:126,153`, `inflate/consume_first_decode.rs:369` = single-instruction `prfm` prefetch hints (aarch64); `decompress/simd_copy.rs:26-60` = AVX2 `vmovdqu` asm, only `#[cfg(all(target_arch="x86_64", target_feature="avx2"))]` (not on in a default build: no `.cargo/config`, no `rustflags` in the repo). No `.S/.s/.asm` outside vendor/external (`find $G \( -name '*.S' -o -name '*.s' -o -name '*.asm' \)` → empty for the published crate).

Verdict: **gzippy = NOT-PURE at build level (C compiled by cmake/cc in every default build, rpmalloc in the default feature chain), PURE-NATIVE at run/link level for the API 7zippy calls (aarch64-verified; x86_64 by code-reading).** The sentence "everything foreign is bench-only behind feature gates" is wrong for gzippy: libz-ng-sys/libdeflate-sys/rpmalloc-sys are unconditional/default deps, held out of the binary only by routing + linker GC, not by a gate.

## Template sentences, confirmed at code level
* "`-mhe=on` AES route" — real: src/read.rs:69,93,1007 (`decode_header_folder_pwd`) → `lockzippy::decrypt::decrypt_7z` (src/pipeline/aes_folder.rs:120,284); fixtures in src/tests/layer8_adversarial.rs:192+.
* "Swap2/Swap4 in-tree self-inverse Coders" — real: src/pipeline/swap.rs (`SwapCoder`, `swapped()` = `chunk.reverse()` per word; decode = encode), dispatched at src/pipeline/dispatch.rs:31.
* "BCJ in-tree native transforms" — real: jumpzippy `src/{x86,arm,arm_thumb,ppc,ia64,sparc}.rs`; the umbrella delegates (src/pipeline/bcj.rs:100-116). "In-tree" means in the *sibling* crate, not 7zippy.

## Third-party production deps worth a reviewer's eye (not foreign code, but hand asm)
`lzma-rust2 0.16.2` range_dec.rs:191,274 (`asm!`); `sha2 0.11.3` has `asm!` only in riscv/loongarch modules (not compiled on aarch64/x86_64); `aes 0.9.4` none.

## Command a reviewer runs to see the foreign code in a production config
```
# layout: siblings as ../<name> next to the umbrella (see scripts/checkout_siblings.sh); cmake + cc installed
cd 7zippy
cargo build --release --locked -vv 2>&1 | grep -E 'running: .*(cmake|/cc )|libz-ng-sys|libdeflate-sys|rpmalloc-sys' | head
find target/release/build \( -name 'libz-ng.a' -o -name 'libdeflate.a' -o -name 'librpmalloc.a' \)
cargo tree --locked -e normal -i libz-ng-sys   # and -i libdeflater, -i rpmalloc-sys
# and to see that it is NOT linked:
CARGO_PROFILE_RELEASE_STRIP=false cargo build --release --locked --target-dir /tmp/t && nm /tmp/t/release/7zippy | grep -vE ' _R|_ZN' | grep -iE 'zng|libdeflate|rpmalloc'   # empty on aarch64
```
