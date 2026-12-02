//! Fuzz the sub-stream bookkeeping the solid-parse fix (#46) introduced,
//! via the public header surface.
//!
//! Only archives that parse with more than one unpack stream reach the
//! interesting shape: several folders (`main_streams.num_unpack_streams`
//! with a SubStreamsInfo block) or one solid folder serving several files.
//! Those drive `file_substream_slots()`, the per-slot size accounting, and
//! the `extract_all` folder-shared decode route. Single-stream archives
//! return early — they carry no sub-stream logic to hit.

#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let archive = match sevenzippy::Archive::parse(data) {
        Ok(archive) => archive,
        Err(_) => return,
    };
    let header = archive.header();
    let Some(ms) = header.main_streams.as_ref() else {
        return;
    };
    if ms.num_total_unpack_streams() < 2 {
        return;
    }
    // Panics are the only findings; errors stay wrapped.
    let _ = header.file_substream_slots();
    let _ = archive.reader().extract_all();
});
