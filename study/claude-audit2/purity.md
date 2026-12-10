# Round 2 — Task 1: purity re-verification (2026-12-10, report-only)

Box: linux **aarch64**, 4 cores, shared, no fleet lock (`/tmp/jz-fleet` absent). Everything link/symbol-level below was observed on aarch64; x86_64-only code (gzippy `asm_kernel`, AVX2 `simd_copy`) is read, not run. cmake was not installed: I used `pip install cmake` into a venv (`/tmp/venv-cm`) — which itself re-proves that a default build needs cmake.

## Audited state (`git rev-parse HEAD` after `git clone https://github.com/JackDanger/<c>.git /tmp/sib-r2/<c>`)

| repo | HEAD | vs round 1 |
|---|---|---|
| 7zippy (this clone, built in `/tmp/lay3/7zippy`) | b47dba0bdec4e5194a09484181d9afba16e5c133 | 92da96a → b47dba0 (PRs #103-#105) |
| lazippy | d82058bdba4eba10ca3d329b8860ebc442210df8 | same |
| xzippy (= `lazippier` alias) | 07e5279076b8f158f8ff0620fe7e66c56adcb9b8 | same |
| bzippy2 | 64d4178efb994976c1db627d3e1494ac08452b6c | same |
| pippyzippy | b1c8396c7b12a0ec2e910e94c57fb325be7ced98 | same |
| jumpzippy | 49295b9023f63f44e6c818ca15af08e12e85b4c3 | same |
| jumpzippier | 0f371f4b10647dd6383c9457d66ad118af05c02a | same |
| deltazippy | 983912c2e2e5f541fe9187aa2931f522a0506eb1 | same |
| lockzippy | 204d86b9d4a41c84b4de928cdc771109d9cda3c4 | same |
| aeszippy | 204d86b9… | identical sha to lockzippy (one repo) |
| gzippy | 18a31e832d218ddce737ddaebf919b025383829c; `Cargo.lock` still pins registry `gzippy 1.0.2` | same; `diff -rq ~/.cargo/registry/src/*/gzippy-1.0.2/src /tmp/sib-r2/gzippy/src` → identical |

So every sibling is **byte-for-byte the round-1 state**; only the umbrella moved. Umbrella delta that matters for purity: `git diff 92da96a..HEAD -- Cargo.toml` adds only `getrandom 0.2` (optional, `aes` feature) and `memmap2 0.9.10` (promoted from transitive-via-gzippy to direct). Neither is foreign code (`cargo tree --locked -e normal -i memmap2` → memmap2 ← gzippy, sevenzippy; both pure-Rust crates over `libc` syscalls).

## Verdict per crate

| crate | verdict | receipt (command → result) |
|---|---|---|
| 7zippy | **PURE-NATIVE** (one new `unsafe`) | `grep -rnE 'extern "C"\|#\[link\|asm!\|global_asm\|Command::new\|core::arch\|target_feature\|unsafe ' src --include=*.rs \| grep -v '^src/tests'` → only `src/read.rs:152` `unsafe { memmap2::Mmap::map(&file)? }` (NEW since round 1, PR #104; the file-map contract: a concurrent truncation of the archive by another process is UB/SIGBUS — a robustness note, not a purity leak) plus 3 string hits "unsafe path in archive". `build.rs` has no `cc::`/`Command` (`grep -nE 'cc::\|Command\|\.c"\|\.S"' build.rs` → empty). No `.c/.S/.s/.cpp/.asm` outside `fuzz/` (`find . -path ./fuzz -prune -o \( -name '*.c' -o -name '*.S' -o -name '*.s' -o -name '*.cpp' -o -name '*.asm' \) -print` → empty). No `Command::new` in production `src/`. |
| lazippy | **NATIVE RUST + hand-written inline `asm!`** (unchanged) | `core::arch::asm!` at `src/range_coder/decoder.rs:52,72,598,693` (production decode loops, rustc-assembled; no foreign object). `build.rs` `Command::new("gcc"/"nm"/"objcopy")` (lines 58-287) all sit inside `build_ffi_anchor()` behind `CARGO_FEATURE_FFI_ANCHOR` (build.rs:13). `ffi_anchor.rs:29` `extern "C"` is the bench module. |
| xzippy | **NATIVE RUST + one inline `asm!`** | `src/decode/rc.rs:151`; `build.rs` entirely `#[cfg(feature="ffi-anchor")]` (:12,:20). |
| bzippy2 | **PURE-NATIVE** (+ libc `madvise`) | `src/hugebuf.rs:25` `extern "C" { fn madvise }` under `#[cfg(target_os="linux")]` (syscall wrapper, not codec). `build.rs` `cmake` calls (:124,:154) are inside `#[cfg(feature="ffi-anchor")]` fns (:55 build_bzip3, :115 build_libarchive). `cargo tree --locked -e normal -i libbz2-rs-sys` → libbz2-rs-sys ← bzip2 0.6.1 ← bzippy2 ← sevenzippy (pure-Rust port; no `bzip2-sys`). |
| pippyzippy | **PURE-NATIVE** | grep for extern/asm/arch/Command in `src/` → none; `build.rs` gated (:11). |
| jumpzippy | **PURE-NATIVE** (Rust intrinsics) | `build.rs` cc entry behind `#[cfg(feature="ffi-anchor")]` (:15,:23,:56). |
| jumpzippier | **PURE-NATIVE** | no `build.rs` cc/extern/asm hits. |
| deltazippy | **PURE-NATIVE** (NEON intrinsics) | `build.rs` gated (:11,:19,:38). |
| lockzippy (=aeszippy) | **PURE-NATIVE** (RustCrypto + AES intrinsics) | `build.rs` `perl`/`make`/openssl/mbedtls all behind `#[cfg(feature="ffi-anchor")]` (:11,:21,:41,:80,:88); `ffi_anchor.rs` `unsafe extern "C"` behind lib.rs:37. `cbc_hot/fold.rs:14` states "no inline asm". |
| gzippy 1.0.2 | **BUILD-GRAPH: NOT-PURE (unchanged); LINKED BINARY: PURE (aarch64)** | see next section |

Bench-only gate check: `cargo tree --locked -e features | grep -ciE 'ffi-anchor\|ffi_anchor\|ffi-oracle\|isal'` → **0**. The `ffi-anchor` gates still gate everything in the seven path-dep siblings.

## gzippy C-compile status — STILL STANDS

```
cd /tmp/lay3/7zippy && PATH=/tmp/venv-cm/bin:$PATH CARGO_TARGET_DIR=/tmp/lay3/tgt CARGO_PROFILE_RELEASE_STRIP=false cargo build --release --locked   # 44 s, ok (with cmake on PATH)
cargo tree --locked -e normal -i libz-ng-sys   # libz-ng-sys 1.1.28 ← flate2 1.1.9 ← gzippy 1.0.2 ← sevenzippy ; and ← gzippy directly
cargo tree --locked -e normal -i libdeflate-sys # libdeflate-sys 1.25.2 ← gzippy, ← libdeflater ← gzippy
cargo tree --locked -e normal -i rpmalloc-sys   # rpmalloc-sys 0.2.3+b097fd0 ← gzippy ← sevenzippy
find /tmp/lay3/tgt/release/build \( -name '*.a' -o -name '*.o' \) -newer /tmp/marker
  → libz-ng.a (+ CMakeFiles/*.c.o e.g. slide_hash_neon.c.o, trees.c.o…), libdeflate.a (+ deflate_decompress.o, crc32.o, adler32.o, gzip_*.o, cpu_features.o…), librpmalloc.a / rpmalloc.o
nm /tmp/lay3/tgt/release/7zippy | grep -vE ' _R|_ZN' | grep -E ' [TtDdBbWw] ' | grep -iE 'zng|zlib|libdeflate|rpmalloc|rpfree|adler32|crc32|deflate|isal|mz_|BZ2|lzma_|aes_|SHA|EVP'   → no output (exit 1)
nm -D … | grep ' U '  → only GLIBC / libgcc _Unwind_* ; ldd → libc.so.6, libgcc_s.so.1, ld-linux only
```

Verdict (same as round 1): the default build **compiles** libz-ng (cmake), libdeflate (cc), rpmalloc (cc) because gzippy's manifest has them as unconditional/default dependencies (`flate2{zlib-ng}`, `libdeflater`, `libdeflate-sys`, `libz-ng-sys` non-optional; `rpmalloc-sys` via default `pure-rust-inflate → rpmalloc-caches → arena-allocator`). They are **not linked** into the aarch64 7zippy binary (nm: 0 foreign symbols; linker GC) and 7zippy's calls (`src/pipeline/deflate.rs:24,35`, `deflate64.rs`) reach only gzippy's Rust raw-deflate path. The gate is gzippy's manifest and has **not** moved: `gzippy` HEAD 18a31e8 == registry 1.0.2. No *new* foreign object since round 1: the `.a` set is the same three archives; `Cargo.lock` `-sys`/build crates list unchanged in kind (`cc`, `cmake`, `libdeflate-sys`, `libz-ng-sys`, `rpmalloc-sys`, `libbz2-rs-sys`, plus OS `*-sys` shims).

## New purity leaks hunted (since round 1) — result: none

* New `build.rs` cc entries in the family: none (all siblings at round-1 SHAs; umbrella build.rs compiles nothing).
* New `extern "C"` / `#[link]` / real `asm!` in production: none. The only umbrella addition is the `unsafe mmap` (`src/read.rs:152`).
* External subprocess in a production path: none (`Command::new` only in `build.rs` ffi-anchor fns and `src/tests`).
* Caveat (not a leak): umbrella `build.rs` writes `scripts/pre-commit,pre-push` into `.git/hooks` — a developer-side side effect, unchanged.
