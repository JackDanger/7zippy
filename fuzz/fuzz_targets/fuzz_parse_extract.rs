//! Fuzz parse + whole-archive extraction: the folder-decode pipeline behind
//! the reader.
//!
//! Archives that parse far enough are decoded (`extract_all`), so the codec
//! wrappers (LZMA/LZMA2/Deflate64/PPMd/…), the AES and BCJ2 dedicated
//! paths, and the sub-stream slicing all run on mutated container bytes.
//! Extraction errors (`SevenZippyError`) are expected and ignored — only a
//! panic, hang, or sanitizer hit is a finding.

#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let archive = match sevenzippy::Archive::parse(data) {
        Ok(archive) => archive,
        Err(_) => return,
    };
    // Panics are the only findings; extraction errors stay wrapped.
    let _ = archive.reader().extract_all();
});
