//! Layer 9 — the streamed target routes (`src/read.rs` `ExtractTarget`):
//! byte-identity against the collect routes over the committed fixture set
//! (solid bundle, single-coder LZMA2, Copy stores, every codec's default
//! fixture), the two-block LZMA2 cut writing each block's disjoint span
//! straight into the member file, and the CRC digest fold.

use crate::container::{Coder as CoderMeta, Folder as FolderMeta, MethodId};
use crate::read::{DigestAcc, ExtractTarget};
#[cfg(test)]
use crate::{Archive, ArchiveBuilder};
use tempfile::TempDir;

/// Path to a committed container fixture (same location layer tests use).
fn fixture_path(name: &str) -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("corpora/fixtures/archives")
        .join(name)
}

/// Pre-create (truncate + size) one member file per stream-carrying entry —
/// with the fd-pool targets the CLI does not pre-create: these tests pin the
/// write-at destination semantics of a caller-sized file (the sink API keeps
/// the caller-owned form; the fd pool is the CLI's lazy-open front end over
/// the same shape).
fn file_targets_for(archive: &Archive, dir: &std::path::Path) -> Vec<Option<ExtractTarget>> {
    let ms = archive.header().main_streams.as_ref().expect("streams");
    let slots = archive.header().file_substream_slots().unwrap();
    let mut targets: Vec<Option<ExtractTarget>> = (0..archive.file_count()).map(|_| None).collect();
    let pool = std::sync::Arc::new(crate::read::FdPool::new());
    for (i, slot) in slots.iter().enumerate() {
        let Some(slot) = slot else { continue };
        if archive.header().files[i].is_dir {
            continue;
        }
        let size = ms.substream_size(*slot).unwrap();
        let dest = dir.join(format!("m{i:02}"));
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        let f = std::fs::File::create(&dest).unwrap();
        f.set_len(size).unwrap();
        drop(f);
        targets[i] = Some(ExtractTarget::File {
            dest,
            pool: std::sync::Arc::clone(&pool),
            mode: None,
            lock: std::sync::Arc::new(std::sync::Mutex::new(())),
        });
    }
    targets
}

/// Run the grouped route over pre-created member files, read the files back
/// indexed by entry (same order the collect route returns).
fn run_grouped_targets(
    archive: &Archive,
    dir: &std::path::Path,
    password: Option<&str>,
) -> Vec<Vec<u8>> {
    let targets = file_targets_for(archive, dir);
    archive
        .reader()
        .extract_all_grouped_targets(password, 4, &targets)
        .unwrap_or_else(|e| panic!("grouped-target route failed: {e}"));
    read_back_by_slotless(archive, dir)
}

/// Same through the block schedule.
fn run_block_targets(
    archive: &Archive,
    dir: &std::path::Path,
    password: Option<&str>,
) -> Vec<Vec<u8>> {
    let targets = file_targets_for(archive, dir);
    archive
        .reader()
        .extract_all_grouped_block_schedule_targets(password, 4, &targets)
        .unwrap_or_else(|e| panic!("block-target route failed: {e}"));
    read_back_by_slotless(archive, dir)
}

/// Read back the member files by their file index (entries without a stream
/// stay empty — they carry no target).
fn read_back_by_slotless(archive: &Archive, dir: &std::path::Path) -> Vec<Vec<u8>> {
    let slots = archive.header().file_substream_slots().unwrap();
    let mut out = vec![Vec::new(); archive.file_count()];
    for (i, slot) in slots.iter().enumerate() {
        let Some(_) = slot else { continue };
        if archive.header().files[i].is_dir {
            continue;
        }
        out[i] = std::fs::read(dir.join(format!("m{i:02}")))
            .unwrap_or_else(|e| panic!("member {i} file: {e}"));
    }
    out
}

/// Stream-carrying members must carry exactly the collect route's bytes.
fn assert_files_match(name: &str, collect: &[(String, Vec<u8>)], got: &[Vec<u8>]) {
    assert_eq!(collect.len(), got.len(), "{name}: entry counts diverge");
    for (i, (_, reference)) in collect.iter().enumerate() {
        assert_eq!(&got[i], reference, "{name}: file {i} bytes diverge");
    }
}

/// The streamed routes write exactly the collect route's bytes: every
/// committed codec fixture round-trips through pre-created member files
/// (grouped + block schedule).
#[test]
fn target_routes_match_collect_route_on_fixtures() {
    for name in [
        "solid_multi_lzma2.7z",
        "lzma2_default.7z",
        "copy_only.7z",
        "copy_only_64k.7z",
        "deflate_default.7z",
        "ppmd_default.7z",
        "bzip2_default.7z",
        "lzma_default.7z",
        "bcj_x86.7z",
        "delta_distance1.7z",
        "bcj2_lzma.7z",
    ] {
        let path = fixture_path(name);
        let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("could not read {name}: {e}"));
        let archive = Archive::from_vec(bytes).unwrap();

        let collect = archive
            .reader()
            .extract_all_parallel_with_threads(4)
            .unwrap_or_else(|e| panic!("{name}: collect route failed: {e}"));

        let dir = TempDir::new().unwrap();
        let grouped = run_grouped_targets(&archive, dir.path(), None);
        assert_files_match(name, &collect, &grouped);

        let dir = TempDir::new().unwrap();
        let blocks = run_block_targets(&archive, dir.path(), None);
        assert_files_match(name, &collect, &blocks);
    }
}

/// Same identity gate over the AES encrypted folder route (the password run
/// keeps whole-folder decrypt semantics; Copy stays whole-decode there).
#[cfg(feature = "aes")]
#[test]
fn target_routes_match_collect_route_on_aes_chain() {
    let path = fixture_path("bcj_lzma2_aes.7z");
    let bytes = std::fs::read(&path).unwrap();
    let archive = Archive::from_vec(bytes).unwrap();

    let collect = archive
        .reader()
        .extract_all_parallel_with_password_and_threads("bcj-chain-2026", 4)
        .unwrap();

    let dir = TempDir::new().unwrap();
    let grouped = run_grouped_targets(&archive, dir.path(), Some("bcj-chain-2026"));
    assert_files_match("bcj_lzma2_aes", &collect, &grouped);
}

/// A two-dict-reset-block LZMA2 archive: the block schedule streams each
/// block's span into the member where it lands — no concat buffer exists —
/// and lands exactly the collect route's bytes (which decode-then-concat
/// in memory).
#[cfg(feature = "lzma2")]
#[test]
fn block_schedule_targets_write_member_spans() {
    let a: Vec<u8> = (0..200_000u32)
        .map(|i| ((i * 31 + 7) % 251) as u8)
        .collect();
    let b: Vec<u8> = (0..150_000u32)
        .map(|i| ((i * 13 + 101) % 241) as u8)
        .collect();
    let (props_a, stream_a) = lazippier::encode::encode_7z(&a, 1 << 20).unwrap();
    let (props_b, stream_b) = lazippier::encode::encode_7z(&b, 1 << 20).unwrap();
    assert_eq!(props_a, props_b, "both streams share the props byte");
    assert_eq!(*stream_a.last().unwrap(), 0, "encoded stream ends 0x00");

    let mut concat = stream_a.clone();
    concat.pop(); // strip A's end marker; B's first chunk follows
    concat.extend_from_slice(&stream_b);

    let expected: Vec<u8> = a.iter().chain(b.iter()).copied().collect();
    let folder = FolderMeta {
        coders: vec![CoderMeta {
            method_id: MethodId::lzma2(),
            num_in_streams: 1,
            num_out_streams: 1,
            properties: props_a,
        }],
        bonds: vec![],
        packed_stream_indices: vec![0],
        unpack_sizes: vec![expected.len() as u64],
        unpack_crc: Some(crate::container::crc::crc32(&expected)),
    };
    let mut builder = ArchiveBuilder::new();
    builder.add_encoded_file(
        "one.bin",
        vec![concat],
        folder,
        crate::container::crc::crc32(&expected),
    );
    let bytes = builder.build().unwrap();

    let archive = Archive::from_vec(bytes).unwrap();
    let collect = archive
        .reader()
        .extract_all_parallel_with_threads(4)
        .unwrap();

    let dir = TempDir::new().unwrap();
    let grouped = run_grouped_targets(&archive, dir.path(), None);
    assert_files_match("two-block grouped", &collect, &grouped);

    let dir = TempDir::new().unwrap();
    let blocks = run_block_targets(&archive, dir.path(), None);
    assert_files_match("two-block schedule", &collect, &blocks);

    // and the file outside the routes (read directly) carries both spans
    let one = std::fs::read(dir.path().join("m00")).unwrap();
    assert_eq!(one, expected);
}

/// A multi-block BZip2 member through the streamed route: the engine
/// hands back one fragment per decoded block and the route writes each
/// fragment at its member offset — exactly the collect route's bytes
/// (which decode the whole member in memory first).
#[cfg(feature = "bzip2")]
#[test]
fn bzip2_stream_targets_match_collect_route_on_multiblock() {
    // ~3 MB of alternating compressible runs and pseudo-random bytes:
    // hundreds of 100 KB bzip2 blocks at level 1.
    let data: Vec<u8> = (0..3 * 1024 * 1024)
        .map(|i| {
            if i % 2 == 0 {
                (i & 0x1f) as u8
            } else {
                ((i * 31) % 251) as u8
            }
        })
        .collect();
    let packed = bzippy2::encode(&data, 1).unwrap();
    let folder = FolderMeta {
        coders: vec![CoderMeta {
            method_id: MethodId::bzip2(),
            num_in_streams: 1,
            num_out_streams: 1,
            properties: Vec::new(),
        }],
        bonds: vec![],
        packed_stream_indices: vec![0],
        unpack_sizes: vec![data.len() as u64],
        unpack_crc: Some(crate::container::crc::crc32(&data)),
    };
    let mut builder = ArchiveBuilder::new();
    builder.add_encoded_file(
        "one.bin",
        vec![packed],
        folder,
        crate::container::crc::crc32(&data),
    );
    let bytes = builder.build().unwrap();

    let archive = Archive::from_vec(bytes).unwrap();
    let collect = archive
        .reader()
        .extract_all_parallel_with_threads(4)
        .unwrap_or_else(|e| panic!("collect route failed: {e}"));

    let dir = TempDir::new().unwrap();
    let grouped = run_grouped_targets(&archive, dir.path(), None);
    assert_files_match("bzip2 multiblock grouped", &collect, &grouped);

    let dir = TempDir::new().unwrap();
    let blocks = run_block_targets(&archive, dir.path(), None);
    assert_files_match("bzip2 multiblock schedule", &collect, &blocks);

    let one = std::fs::read(dir.path().join("m00")).unwrap();
    assert_eq!(one, data);
}

/// The AES bare pair ([`ArchiveBuilder::add_encrypted_file`], the 7zz-`-p`
/// shape) streams its LZMA2 stage on password runs: the streamed route's
/// member bytes are the collect route's, byte for byte. `aes_lzma2.7z` is
/// 7zz's own bare pair (its LZMA2 lane is the streamed route); the other
/// shape is the AES-over-chain (BCJ between LZMA2 and the member), which
/// keeps the whole-folder route by contract — both must stay identical.
#[cfg(feature = "aes")]
#[test]
fn aes_pair_target_routes_match_collect_route() {
    for (name, password) in [
        ("aes_lzma2.7z", "test1234"),
        ("bcj_lzma2_aes.7z", "bcj-chain-2026"),
    ] {
        let path = fixture_path(name);
        let bytes = std::fs::read(&path).unwrap();
        let archive = Archive::from_vec(bytes).unwrap();
        let collect = archive
            .reader()
            .extract_all_parallel_with_password_and_threads(password, 4)
            .unwrap();
        let dir = TempDir::new().unwrap();
        let grouped = run_password_grouped(&archive, dir.path(), password);
        assert_files_match(name, &collect, &grouped);
    }

    // The builder's own bare pair (our writer's AES-256 + LZMA2 shape).
    let src_dir = TempDir::new().unwrap();
    let payload_path = src_dir.path().join("enc.bin");
    std::fs::write(&payload_path, fixtures_payload(700_000)).unwrap();
    let archive_path = src_dir.path().join("enc.7z");
    let mut builder = ArchiveBuilder::new();
    {
        let password = "pr-scale-2026";
        builder.add_encrypted_file("enc.bin", std::fs::read(&payload_path).unwrap(), password);
        let bytes = builder.build().unwrap();
        std::fs::write(&archive_path, bytes).unwrap();
    }
    let archive = Archive::from_vec(std::fs::read(&archive_path).unwrap()).unwrap();
    assert!(
        archive
            .header()
            .main_streams
            .as_ref()
            .map(|ms| ms.folders.iter().any(|f| f
                .coders
                .iter()
                .any(|c| c.method_id == crate::container::MethodId::aes_sha256())))
            .unwrap_or(false),
        "the builder must write the AES-bare-pair shape"
    );
    let collect = archive
        .reader()
        .extract_all_parallel_with_password_and_threads("pr-scale-2026", 4)
        .unwrap();
    let dir = TempDir::new().unwrap();
    let grouped = run_password_grouped(&archive, dir.path(), "pr-scale-2026");
    assert_files_match("builder aes pair", &collect, &grouped);
}

/// Password-run grouped route over pre-created member files.
#[cfg(feature = "aes")]
fn run_password_grouped(archive: &Archive, dir: &std::path::Path, password: &str) -> Vec<Vec<u8>> {
    let targets = file_targets_for(archive, dir);
    archive
        .reader()
        .extract_all_grouped_targets(Some(password), 4, &targets)
        .unwrap_or_else(|e| panic!("aes-pair grouped route failed: {e}"));
    read_back_by_slotless(archive, dir)
}

/// A pseudorandom but deterministic payload at the 700 KB scale so the
/// builder's `add_encrypted_file` produces multi-chunk LZMA2 streams.
#[cfg(feature = "aes")]
fn fixtures_payload(len: usize) -> Vec<u8> {
    let mut s = 0x2B1E_992A_C7C5u64;
    let mut out = Vec::with_capacity(len);
    while out.len() < len {
        s ^= s >> 12;
        s ^= s << 25;
        s ^= s >> 27;
        out.extend_from_slice(&s.to_le_bytes());
        // Interleave repeated phrases so the LZMA2 stage writes
        // uncompressed passthrough chunks occasionally.
        out.extend_from_slice(b"phrase ");
        out.extend_from_slice(&[0u8; 4096]);
    }
    out.truncate(len);
    out
}

/// The digest targets fold to the header's sub-stream CRCs wherever the
/// archive carries one (the `t` route's verification shape, fragment-wise).
#[test]
fn digest_targets_fold_to_header_crcs() {
    for name in [
        "solid_multi_lzma2.7z",
        "lzma2_default.7z",
        "copy_only.7z",
        "copy_only_64k.7z",
    ] {
        let path = fixture_path(name);
        let bytes = std::fs::read(&path).unwrap();
        let archive = Archive::from_vec(bytes).unwrap();
        let ms = archive.header().main_streams.as_ref().unwrap();
        let slots = archive.header().file_substream_slots().unwrap();

        let mut targets: Vec<Option<ExtractTarget>> =
            (0..archive.file_count()).map(|_| None).collect();
        for (i, slot) in slots.iter().enumerate() {
            targets[i] = (!slot.is_none() && !archive.header().files[i].is_dir)
                .then(|| {
                    Some(ExtractTarget::Digest(std::sync::Arc::new(
                        std::sync::Mutex::new(DigestAcc::default()),
                    )))
                })
                .flatten();
        }
        archive
            .reader()
            .extract_all_grouped_targets(None, 4, &targets)
            .unwrap_or_else(|e| panic!("{name}: grouped-target failed: {e}"));

        for (i, slot) in slots.iter().enumerate() {
            let Some(slot) = slot else { continue };
            let slot = *slot;
            let Some(crate::read::ExtractTarget::Digest(digest)) = &targets[i] else {
                continue;
            };
            if let Some(expected) = ms.unpack_stream_crcs[slot] {
                assert_eq!(
                    digest
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .compute_crc(),
                    Some(expected),
                    "{name}: file {i} digest fold"
                );
            }
        }
    }
}
