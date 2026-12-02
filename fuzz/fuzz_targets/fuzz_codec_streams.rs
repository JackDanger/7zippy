//! Fuzz the four remaining codec decode surfaces in one target: PPMd
//! (pippyzippy), BZip2 (bzippy2), Deflate and Deflate64 (gzippy) — the
//! sibling decode APIs behind `t`/`x` for the coder rows the container and
//! chain targets don't reach. Every underlying decode function here fuzzes
//! whole-input: no length prefixing between libFuzzer's mutations and the
//! decode, so mutations push all stream shapes.
//!
//! Contract, same as every target in this crate: each surface must yield
//! `Ok` output or a clean `Err` on any input — never a panic, hang, or
//! sanitizer abort. Input-bound resource policy stays caller-side (the
//! folds below); nothing between them and the decode is harness-controlled.
//!
//! Input layout:
//!
//! - byte 0: surface selector `% 4` → ppmd / bzip2 / deflate / deflate64.
//! - ppmd surface (`pippyzippy::decode`): byte 1 is the props byte, bytes
//!   2..6 the claimed unpacked size (LE u32), bytes 6.. the PPMd7 stream.
//!   - The props byte folds to `(order, mem_size)`: order rides the low 6
//!     bits through ppmd-rust's valid band 2..=64; mem_size picks one of
//!     four ladder rungs capped at 1 MiB. This is the caller-side stand-in
//!     for the allocation policy a real caller must apply to the 5-byte
//!     PPMd props blob — `Ppmd7Decoder::new` validates mem_size in
//!     2048..=u32::MAX-36 and allocates the whole model up front, so raw
//!     props would drive a ~4 GiB allocation per exec (the same class as
//!     the dict caps in the LZMA targets).
//!   - The output length is `pippyzippy::decode`'s explicit
//!     `uncompressed_size` argument — the API has no output-length
//!     callback form, and it pre-allocates the whole output buffer inside
//!     the crate before decoding, so this argument is both the stop length
//!     and the allocation gate. The harness clamps it to ≤ input.len() × 16
//!     and 8 MiB (the declared-size mask the other codec targets use).
//! - bzip2 / deflate / deflate64 surfaces: bytes 1.. are the whole stream.
//!   `bzippy2::decode`, `gzippy::deflate_decode` (raw deflate) and
//!   `gzippy::decompress_deflate64` take no size parameter — self-terminating
//!   formats, nothing to gate.
//!
//! Seeds per surface (committed under `fuzz/corpus/fuzz_codec_streams/`):
//! streams built with each sibling's own public encode API
//! (`pippyzippy::encode`, `bzippy2::encode`, `gzippy::deflate_encode`,
//! `gzippy::compress_deflate64`) over repeat / identical-byte /
//! pseudo-random / small / empty shapes, plus truncation and garbage tails.
//! Every pristine seed round-trips through the same decode call the harness
//! makes before it is committed.

#![no_main]

use libfuzzer_sys::fuzz_target;

/// Caller-side output gate for the PPMd surface: `pippyzippy::decode`
/// allocates `uncompressed_size` bytes up front, so the claimed size is
/// clamped to at most 16× the input length — honest callers bound a member's
/// unpacked size from archive metadata, and this is the fuzzing-arena
/// stand-in for that policy (16:1 keeps high-ratio inputs decodable while
/// bounding per-exec work).
const PPMD_OUT_RATIO: u64 = 16;

/// Hard ceiling on the claimed PPMd output, matching the 8 MiB declared-size
/// masks the other codec targets ride.
const PPMD_OUT_CAP: u64 = 8 << 20;

/// ppmd-rust's validated minimum for `Ppmd7Decoder::new` (Memory::new's
/// allocation band floor): the bottom rung of the props-byte ladder.
const PPMD_MEM_MIN: u32 = 2048;

fuzz_target!(|data: &[u8]| {
    if data.len() < 2 {
        return;
    }
    match data[0] % 4 {
        // pippyzippy: PPMd7 with a folded props byte and a gated output
        // length; the stream itself arrives untouched.
        0 => {
            if data.len() < 6 {
                return;
            }
            let props = data[1];
            // order: folded through ppmd-rust's valid band 2..=64, so the
            // whole props byte drives the model walk instead of the
            // parameter reject — out-of-band PPMd props are what the
            // archive route validates before decode ever runs
            // (`Ppmd7Decoder::new` returns `InvalidParameter` before any
            // model allocation).
            let order = 2 + (props & 0x3f) as u32 % 63;
            // mem_size: four ladder rungs capped at 1 MiB — the stand-in
            // for the model allocation this one props byte would otherwise
            // drive up to u32::MAX-36 (~4 GiB) inside Ppmd7Decoder::new.
            let mem_size = match props >> 6 {
                0 => 1 << 20,
                1 => 1 << 13,
                2 => 1 << 16,
                _ => PPMD_MEM_MIN,
            };
            let claimed = u32::from_le_bytes([data[2], data[3], data[4], data[5]]) as u64;
            let out_len = claimed
                .min((data.len() as u64) * PPMD_OUT_RATIO)
                .min(PPMD_OUT_CAP);
            let _ = pippyzippy::decode(&data[6..], out_len, order, mem_size);
        }
        // bzippy2: BZip2 whole-input decompress (the `bzip2`
        // `[0x04 0x02 0x02]` coder's backend).
        1 => {
            let _ = bzippy2::decode(&data[1..]);
        }
        // gzippy: raw DEFLATE inflate (the `[0x04 0x01 0x08]` coder's
        // decode behind pipeline::deflate).
        2 => {
            let _ = gzippy::deflate_decode(&data[1..]);
        }
        // gzippy: Deflate64 decode (the `[0x04 0x01 0x09]` coder's decode
        // behind pipeline::deflate64).
        _ => {
            let _ = gzippy::decompress_deflate64(&data[1..]);
        }
    }
});
