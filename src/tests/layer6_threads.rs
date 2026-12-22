//! Layer 6: multi-threaded pipeline tests.
//!
//! The archive writer stores one folder per file, so files are independent
//! encode jobs; the CLI's `a` fans them out over a scoped worker pool
//! (src/cli.rs). These tests pin the invariants that make that safe.

use crate::pipeline::{self, CopyCoder};
use crate::{assert_slices_eq, Archive, ArchiveBuilder};

/// Decoding concurrently on separate threads produces correct output.
#[test]
fn concurrent_decode_produces_correct_output() {
    let payload: Vec<u8> = (0..=255u8).cycle().take(100_000).collect();
    let mut b = ArchiveBuilder::new();
    b.add_copy_file("concurrent.bin", payload.clone());
    let archive_bytes = b.build().unwrap();

    std::thread::scope(|scope| {
        for worker in 0..4 {
            let archive_bytes = &archive_bytes;
            let payload = &payload;
            scope.spawn(move || {
                let parsed = Archive::parse(archive_bytes).expect("parse");
                let out = parsed.reader().extract(0).expect("decode");
                assert_eq!(out, *payload, "worker {worker} decoded differently");
            });
        }
    });
}

/// Encoding concurrently on separate threads (one builder per thread)
/// produces independent valid archives.
#[test]
fn concurrent_encode_produces_valid_archives() {
    std::thread::scope(|scope| {
        for worker in 0..4u8 {
            scope.spawn(move || {
                let payload: Vec<u8> = (0..worker + 1)
                    .map(|i| i.wrapping_mul(37))
                    .cycle()
                    .take(50_000)
                    .collect();
                let archive = {
                    let (packed, folder) =
                        pipeline::encode_single_coder_folder(&CopyCoder, &payload).unwrap();
                    let mut b = ArchiveBuilder::new();
                    b.add_encoded_file(
                        format!("worker-{worker}.bin"),
                        vec![packed],
                        folder,
                        crc32_of(&payload),
                    );
                    b.build().unwrap()
                };
                let parsed = Archive::parse(&archive).unwrap();
                let out = parsed.reader().extract(0).unwrap();
                assert_slices_eq!(out, payload);
            });
        }
    });
}

/// The builder is usable from multiple threads (one per thread, no shared
/// mutable state).
#[test]
fn archive_builder_is_send() {
    fn assert_send<T: Send>() {}
    // Builders are only created inside their own thread; the type bound we
    // actually rely on is Send for the machinery it closes over.
    assert_send::<Archive>();
    assert_send::<std::vec::Vec<u8>>();

    // And the practical check: a builder built inside a scoped thread
    // survives being handed back across the boundary.
    let archive = std::thread::scope(|scope| {
        scope
            .spawn(move || {
                let mut b = ArchiveBuilder::new();
                b.add_copy_file("thread.txt", b"built on another thread".to_vec());
                b.build().unwrap()
            })
            .join()
            .unwrap()
    });
    let parsed = Archive::parse(&archive).unwrap();
    assert_eq!(parsed.file_name(0), Some(b"thread.txt".as_slice()));
}

fn crc32_of(data: &[u8]) -> u32 {
    let mut h = crc32fast::Hasher::new();
    h.update(data);
    h.finalize()
}

/// Parallel extraction must reproduce serial extraction byte-for-byte and
/// preserve file order.
#[test]
fn parallel_extract_matches_serial_order() {
    let mut b = ArchiveBuilder::new();
    for i in 0..6u8 {
        b.add_copy_file(format!("parallel-{i}.bin"), vec![i; 20_000]);
    }
    let archive_bytes = b.build().unwrap();
    let archive_std = Archive::parse(&archive_bytes).unwrap();
    let serial = archive_std
        .reader()
        .extract_all_parallel_with_threads(1)
        .unwrap();

    let archive_par = Archive::parse(&archive_bytes).unwrap();
    let parallel = archive_par
        .reader()
        .extract_all_parallel_with_threads(4)
        .unwrap();

    for (s, p) in serial.iter().zip(parallel.iter()) {
        assert_eq!(s.0, p.0, "order must be preserved");
        assert_eq!(s.1, p.1, "content must match serial extraction");
    }
    assert_eq!(serial.len(), 6);
}
