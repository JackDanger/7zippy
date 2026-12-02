//! Fuzz xzippy's LZMA2 chunk-walk decoder: `xzippy::decode::decode_7z`.
//!
//! This is the public entry behind `sevenzippy::pipeline::lzma2::decode` (the
//! `[0x21]` coder in `t`/`x`): a one-byte props blob that encodes the
//! dictionary size, then a control-chunk stream whose LZMA / uncompressed /
//! dict-reset semantics the walker drives entirely from the stream itself.
//! Same contract as the container targets on the decode side: any byte
//! stream must yield `Ok` output or a clean `Err` — never a panic, hang, or
//! sanitizer abort.
//!
//! Random streams land in the walker after `props_byte_to_dict_size`; props
//! over 40 is the clean `InvalidProperties` reject, and garbage controls ride
//! the chunk loop's own validation. The only authority the harness keeps back
//! is caller-side resource policy: a boxed dictionary wide as the fuzz recency
//! (this is what an `archive` caller does via folder metadata) and a declared
//! unpacked length the walker stops at — neither is decoder state, and both
//! are what a real entry point would bound before handing over the stream.

#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if data.len() < 5 {
        return;
    }
    let props_byte = data[0];
    // Props byte: full range drives the `InvalidProperties` reject; codes the
    // walker accepts are folded (`% 23`, max code 22) so `Dict::new` allocates
    // at most 8 MiB — a fuzzing-arena stand-in for caller-side dict caps,
    // never part of the chunk walk under test.
    let props = if props_byte > 40 {
        props_byte
    } else {
        props_byte % 23
    };
    // Declared unpacked length: flat under 8 MiB, straight from the stream.
    let unpacked_size = u32::from_le_bytes([data[1], data[2], data[3], data[4]]) as u64 & 0x7F_FFFF;
    let _ = lazippier::decode::decode_7z(&data[5..], &[props], unpacked_size);
});
