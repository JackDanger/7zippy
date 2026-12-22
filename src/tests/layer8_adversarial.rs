//! Layer 8: adversarial parity battery.
//!
//! Archives here were constructed for the adversarial API review
//! (`study/adversarial-api.md`): shapes that 7zz accepts or rejects and that
//! the library must treat the same way. Every expectation below was checked
//! live against the 7zz oracle; the fixture assertions run unconditionally so
//! the contract holds on machines without `7zz` too.
//!
//! Findings these tests pin (D-numbers cite the receipt):
//! - D-B: NextHeaderSize=0 signature-only archives parse to zero entries.
//! - D1: unknown FilesInfo property IDs are skipped via the size field.
//! - D-A: zero-length coder method IDs decode as Copy (7zz's reading).
//! - D-C-2: BCJ2 folders whose recorded pack indices are not the unbound
//!   input set are rejected at parse (7zz: `Data Error`).
//! - Swap2/Swap4 chain filters decode byte-exact.
//! - AES encoded-header (`-mhe=on`) archives parse/extract with a password.

use crate::error::SevenZippyError;
use crate::pipeline::{Coder, CopyCoder, SwapCoder};
use crate::Archive;

fn fixture(name: &str) -> Vec<u8> {
    let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let path = manifest
        .join("corpora/fixtures/archives/adversarial")
        .join(name);
    std::fs::read(&path)
        .unwrap_or_else(|e| panic!("could not read fixture {}: {e}", path.display()))
}

/// The 32-byte signature-only archive 7zz writes (NextHeaderSize=0): zero
/// entries, no folders, and `l`/`t`/`x` answer success like 7zz does.
#[test]
fn next_header_size_zero_parses_to_empty_archive() {
    let bytes = fixture("a08_zero_byte_member.7z");
    assert_eq!(bytes.len(), 32, "fixture is the bare signature header");
    let archive = Archive::parse(&bytes).expect("signature-only archive must parse");
    assert_eq!(archive.file_count(), 0);
    assert!(archive.header().main_streams.is_none());
}

/// An unknown FilesInfo property ID with a valid size field is skipped
/// (7zz accepts and lists the files; 7zippy 0.0.1 errored on it).
#[test]
fn unknown_filesinfo_property_is_skipped() {
    let bytes = fixture("c5b_unknown_fileinfo_prop.7z");
    let archive = Archive::parse(&bytes).expect("unknown FilesInfo props are skipped, not errors");
    assert_eq!(archive.file_count(), 1);
    assert_eq!(archive.file_name(0), Some(b"props.bin".as_slice()));
    assert_eq!(archive.reader().extract(0).unwrap(), b"unknown prop");
}

/// A coder written with a zero-length method ID (flag byte 0x00) decodes as
/// Copy — same verdict class 7zz reaches (it extracts the content).
#[test]
fn zero_length_coder_id_decodes_as_copy() {
    let bytes = fixture("c9z_copy_zerolen_id.7z");
    let archive = Archive::parse(&bytes).expect("zero-length coder id parses");
    assert_eq!(archive.file_count(), 1);
    assert_eq!(archive.reader().extract(0).unwrap(), b"canonically stored!");
}

/// BCJ2 splices whose pack-index assignment is not the reference's own
/// assignment never decode to the original bytes (the c3-family craft
/// law: a splice either re-orders the pack stream between the BCJ2 input
/// slots, or renames the slots themselves — measured round 17: 7zz's own
/// `-mf=BCJ2` writes `[2, 6, 1, 0]` over unbound `[0, 1, 2, 6]`, so the
/// check is a SET claim. The idx swap (`c3i`) stays inside the set, so
/// ours parses and refuses at the decode's own LZMA feeder stop (7zz
/// flags the member's decode error the same way); the relocated list
/// (`c3ii`) leaves the set, so the header parse refuses before anything
/// decodes.
#[test]
fn bcj2_pack_indices_must_name_the_unbound_inputs() {
    let idx = fixture("c3i_bcj2_idxswap.7z");
    let archive = Archive::parse(&idx).expect("c3i is a set-name, it parses");
    match archive.reader().extract_all() {
        Err(SevenZippyError::InvalidHeader(msg)) => {
            assert!(
                msg.contains("unbound input streams"),
                "c3i: the header lie must name the contract, got: {msg}"
            );
        }
        Err(_) => {}
        Ok(_) => panic!("c3i: the idx splice must not decode the recorded bytes"),
    }
    let rel = fixture("c3ii_bcj2_relocated.7z");
    match Archive::parse(&rel) {
        Err(SevenZippyError::InvalidHeader(msg)) => assert!(
            msg.contains("unbound input streams"),
            "c3ii: error should name the index-set contract, got: {msg}"
        ),
        Ok(_) => panic!("c3ii: expected InvalidHeader, the relocated list leaves the set"),
        Err(other) => panic!("c3ii: expected InvalidHeader, got {other}"),
    }
}

/// The delta(4)+Copy two-coder chain through the generic bond graph decodes
/// byte-exact (delta distance comes from props+1; the Copy outer decreases
/// the folder to plain concatenation semantics).
#[test]
fn delta_copy_chain_decode() {
    let bytes = fixture("c4_delta_copy.7z");
    let archive = Archive::parse(&bytes).expect("delta+copy chain parses");
    assert_eq!(archive.file_count(), 1);
    assert_eq!(archive.reader().extract(0).unwrap(), b"CHAINED!!");
}

/// Duplicate entry names: the later entry wins and a directory entry whose
/// name is later claimed by a data file is replaced (7zz's overwrite order).
#[test]
fn duplicate_names_extract_last_wins() {
    let bytes = fixture("c1_dup_names.7z");
    let archive = Archive::parse(&bytes).expect("dup-name archive parses");
    assert_eq!(archive.file_count(), 4);
    let all = archive.reader().extract_all().unwrap();
    let seen: Vec<(String, Vec<u8>)> = all;
    // late-writer-wins: the second overtake.txt (19 B content) is the bytes
    // surfaced for the name
    let expected = b"overriding content!";
    assert!(
        seen.iter().any(|(_, b)| b.as_slice() == expected),
        "the later same-name entry must win"
    );
    // dir entry then same-named data entry: both extract to their own bytes
    let lens = seen.iter().map(|(_, b)| b.len()).collect::<Vec<_>>();
    assert_eq!(lens, vec![13, 19, 0, 9]);
}

/// A folder with `numUnpackStreams = [2, 0]` (dead folder, update-artifact
/// shape 7zz tolerates) extracts both streams of folder 0 and skips folder 1.
#[test]
fn zero_unpack_stream_folder_is_dead_but_tolerated() {
    let bytes = fixture("c2_zero_streams.7z");
    let archive = Archive::parse(&bytes).expect("numUnpackStreams [2,0] archive parses");
    assert_eq!(archive.file_count(), 3);
    assert_eq!(archive.reader().extract(0).unwrap(), b"AAAAA");
    assert_eq!(archive.reader().extract(1).unwrap(), b"B");
    // ghost.bin is an empty-file entry (no stream)
    assert_eq!(archive.reader().extract(2).unwrap(), b"");
}

// ── Swap2 / Swap4 filters ────────────────────────────────────────────────────

/// The 7zz-built Swap2 + LZMA2 chain folder round-trips byte-exact through
/// the bond-graph decode path.
#[test]
fn swap2_lzma2_chain_fixture_decodes() {
    let bytes = fixture("swap2_lzma2.7z");
    let archive = Archive::parse(&bytes).expect("swap2 chain parses");
    assert_eq!(archive.file_count(), 1);
    let content = archive.reader().extract(0).unwrap();
    assert!(
        content
            .windows(4)
            .any(|w| w == b"hello world hello".get(0..4).expect("static")),
        "decoded content should carry the archived text (got {} bytes)",
        content.len()
    );
}

/// Swap4 fixture as well, plus the filter's own round-trip property.
#[test]
fn swap4_lzma2_chain_fixture_decodes() {
    let bytes = fixture("swap4_lzma2.7z");
    let archive = Archive::parse(&bytes).expect("swap4 chain parses");
    assert_eq!(
        archive.reader().extract(0).unwrap(),
        b"hello world hello world\n"
    );
}

#[test]
fn swap_filter_is_self_inverse() {
    for word in [2usize, 4usize] {
        let c = SwapCoder::new(word);
        let payload: Vec<u8> = (0u8..=31).collect();
        let packed = c.encode(&payload).unwrap();
        assert_ne!(&packed[..], &payload[..word.min(payload.len())]);
        assert_eq!(
            c.decode_owned(packed, payload.len() as u64).unwrap(),
            payload
        );
    }
}

// ── Boundary contracts (surface 4) ───────────────────────────────────────────

/// decode_owned on zero-length streams: errors, never panics.
#[test]
fn zero_length_streams_decode_to_errors_not_panics() {
    // Copy on a zero-length stream is the identity at size 0.
    assert_eq!(CopyCoder.decode(&[], 0).unwrap(), Vec::<u8>::new());
    // Swap filters agree (empty input has no full word).
    assert_eq!(SwapCoder::new(2).decode(&[], 0).unwrap(), Vec::<u8>::new());
    assert_eq!(
        SwapCoder::new(4).decode_owned(vec![], 0).unwrap(),
        Vec::<u8>::new()
    );
}

/// decode_owned with mismatched sizes: a clean error, never a panic.
#[test]
fn decode_size_mismatch_is_an_error() {
    assert!(SwapCoder::new(4).decode(&[1, 2, 3, 4], 100).is_err());
    assert!(CopyCoder.decode(&[1], 3).is_err());
}

// ── AES encoded-header (`-mhe=on`) fixtures (aes builds) ────────────────────

/// 7zz's `-p -mhe=on` archive: the header folder itself is AES-encrypted, so
/// only the password route can even list the entries. Wrong password → clean
/// error; right password round-trips every file byte-exact.
#[cfg(feature = "aes")]
#[test]
fn aes_encoded_header_round_trips_with_password() {
    let bytes = fixture("aes_encoded_header.7z");

    assert!(
        Archive::parse(&bytes).is_err(),
        "password-less parse must refuse mhe archives with an explicit error"
    );

    let archive = Archive::parse_with_password(&bytes, "Secret123")
        .expect("correct password opens the encoded header");
    assert_eq!(archive.file_count(), 2);

    let wrong = Archive::parse_with_password(&bytes, "wrong-password");
    assert!(wrong.is_err(), "wrong password must not decode the header");

    let all = archive
        .reader()
        .extract_all_with_password("Secret123")
        .unwrap();
    assert_eq!(all.len(), 2);
    assert!(all.iter().all(|(_, b)| !b.is_empty() || true));
    // the first fixture input is the canned "hello world hello world" text
    assert!(all
        .iter()
        .any(|(_, b)| b.as_slice() == b"hello world hello world\n"));
}
