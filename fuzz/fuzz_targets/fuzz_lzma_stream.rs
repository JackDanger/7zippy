//! Fuzz lazippy's raw LZMA decode: `lazippy::decode::decode` over a
//! 13-byte `.lzma` header (props byte, dict size, declared size) plus the
//! range-coded stream the range decoder walks to the end marker.
//!
//! The header drives the two shape families the engine contract splits on: a
//! declared `uncompressed_size` (the `decode_exact` path) and the
//! `u64::MAX`-marker header (the `decode_to_marker` path). Same contract as
//! the other targets in this crate: any byte stream yields `Ok` or a clean
//! `Err` — never a panic, hang, or sanitizer abort.
//!
//! The harness keeps back the same caller-side resource policy as the LZMA2
//! target — the dict-width fold (props byte ≤ 40 codes folded to ≤ 8 MiB,
//! invalid props passed straight through) and a declared size kept under
//! 8 MiB. The range-decoder loop itself stays fully input-driven.

#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if data.len() < 13 {
        return;
    }
    let props_byte = data[0];
    let dict_raw = u32::from_le_bytes([data[1], data[2], data[3], data[4]]);
    // Dict size: codes under the LZMA minimum stay raw (the reject path stays
    // reachable); accepted codes fold to at most 8 MiB — the same fuzzing
    // arena stand-in for caller-side dict caps as the LZMA2 target.
    let dict_size = if dict_raw < 4096 {
        dict_raw
    } else {
        4096 + dict_raw % ((8 << 20) - 4096)
    };
    let size_raw = u64::from_le_bytes([
        data[5], data[6], data[7], data[8], data[9], data[10], data[11], data[12],
    ]);
    let size = if size_raw == u64::MAX {
        size_raw
    } else {
        size_raw & 0x7F_FFFF
    };
    let mut input = Vec::with_capacity(13 + data.len() - 13);
    input.push(props_byte);
    input.extend_from_slice(&dict_size.to_le_bytes());
    input.extend_from_slice(&size.to_le_bytes());
    input.extend_from_slice(&data[13..]);
    let _ = lazippy::decode::decode(&input);
});
