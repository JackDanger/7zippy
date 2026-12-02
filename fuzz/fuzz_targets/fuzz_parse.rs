//! Fuzz the container parser's byte-level surface: `Archive::parse`.
//!
//! The archive bytes are attacker-shaped garbage more often than not; the
//! parser must reject every malformed shape with a clean `Err`, never a
//! panic, hang, or unbounded allocation. Covers the signature header, the
//! `0x17` EncodedHeader chain, the end header (folders, coder IDs, packed
//! streams, SubStreamsInfo) and every CRC check between them.

#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    // Panics are the only findings; Err/Ok both return cleanly.
    let _ = sevenzippy::Archive::parse(data);
});
