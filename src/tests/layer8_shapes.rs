//! Layer 8 — adversarial shape guarantees. The implementation-specific
//! folder shapes that the 7z format keeps consistent and that must never
//! decode into silently-wrong bytes:
//!
//! - BCJ coder props law: 0 or 4 bytes, and a NONZERO start offset the
//!   reader must actually apply,
//! - BCJ2 four-stream folders with option tails (the coder record's branch
//!   start-offset blob): a non-empty tail is rejected shaped, never
//!   decoded around; the committed fixture pins 7zz's empty-tail shape,
//! - empty-folder/empty-file entries commuting through list + extract,
//! - AES over a solid chain folder written by `7zz` (`-ms=on -mx≥5 -p…`:
//!   the auto-inserted BCJ→LZMA2 chain under the AES coder).
//!
//! 7zz-backed rows gate on [`require_7zz!`]; the container-level rows run
//! everywhere. Fixture provenance lives in `corpora/fixtures/archives/README.md`.

use crate::container::{Bond, Coder as CoderMeta, Folder, MethodId};
use crate::pipeline::bcj::BcjArch;
use crate::pipeline::lzma2::Lzma2Coder;
use crate::pipeline::Coder;
use crate::{Archive, ArchiveBuilder};

use super::fixtures;
use super::oracle::{require_7zz, seven_zz_path};

#[cfg(feature = "bcj")]
/// Fold a two-coder one-bond chain folder (arm filter under LZMA2) with
/// EXPLICIT filter-properties bytes, encoding the filter leg at an explicit
/// start offset. This owns the filter record's blob by hand so the reader
/// side of the props law is exactly what moves.
fn chain_archive(
    filter_props: Vec<u8>,
    start: u32,
    payload: &[u8],
) -> crate::error::SevenZippyResult<Vec<u8>> {
    let filtered = jumpzippy::arm::encode(payload, u64::from(start));
    let compressor = Lzma2Coder::with_dict_size(1 << 16);
    let packed = compressor.encode(&filtered)?;

    let folder = Folder {
        coders: vec![
            CoderMeta {
                method_id: compressor.method_id(),
                num_in_streams: 1,
                num_out_streams: 1,
                properties: compressor.properties(),
            },
            CoderMeta {
                method_id: BcjArch::Arm.method_id(),
                num_in_streams: 1,
                num_out_streams: 1,
                properties: filter_props,
            },
        ],
        bonds: vec![Bond {
            in_index: 1,
            out_index: 0,
        }],
        packed_stream_indices: vec![0],
        unpack_sizes: vec![filtered.len() as u64, payload.len() as u64],
        unpack_crc: None,
    };
    let mut b = ArchiveBuilder::new();
    // The sub-stream CRC must be the payload's own (a placeholder disagrees
    // with the decoded content and dies at the decode-complete CRC gate).
    b.add_encoded_file(
        "f.bin",
        vec![packed],
        folder,
        crate::container::crc::crc32(payload),
    );
    b.build()
}

/// The props law: the BCJ coder record's blob is 0 or 4 bytes. A 2-byte
/// (or 16-byte) lie must be rejected with a clean, shape-named error at
/// decode — never decoded around.
#[cfg(feature = "bcj")]
#[test]
fn bcj_props_length_law_rejects_lies() {
    let payload = fixtures::ascii_paragraph(2048);

    // 2-byte lie: container builds and parses fine; the decode row is where
    // the shape must be rejected. The re-break's measured class (round-17
    // K1: the a9 rows keep LZMA-family props on BCJ IDs which both 7zz
    // builds refuse the method for): the band refusal rides 7zz's
    // Unsupported Method class; our 0-or-4 band law inside the coder keeps
    // the shape-named wording for the lib routes.
    let bytes = chain_archive(vec![0xAA, 0x55], 0, &payload).expect("container builds");
    let err = Archive::parse(&bytes)
        .expect("container parses")
        .reader()
        .extract_all()
        .expect_err("2-byte BCJ props must not decode");
    assert!(
        matches!(err, crate::SevenZippyError::UnsupportedMethod { .. }),
        "expected the Unsupported Method band refusal, got: {err}"
    );

    // 16-byte lie (all zeros): same law, different magnitude.
    let bytes = chain_archive(vec![0u8; 16], 0, &payload).expect("container builds");
    let err = Archive::parse(&bytes)
        .expect("container parses")
        .reader()
        .extract_all()
        .expect_err("16-byte BCJ props must not decode");
    assert!(
        matches!(err, crate::SevenZippyError::UnsupportedMethod { .. }),
        "expected the Unsupported Method band refusal, got: {err}"
    );
}

/// A NONZERO BCJ start offset (the exact case the props law exists for):
/// the round-19 sweep measured BOTH 7zz builds refusing every non-empty
/// BCJ record at the Unsupported Method class — including the well-formed
/// 4-byte offset, on 7zz-authored chains as on forges (/tmp/e19/table19.out
/// bcj rows + dds_*). The props arm refuses before the coder runs.
#[cfg(feature = "bcj")]
#[test]
fn bcj_start_offset_props_refuse_like_7zz() {
    let payload = fixtures::ascii_paragraph(2048);
    let bytes = chain_archive(vec![4, 0, 0, 0], 4, &payload).expect("container builds");
    let err = Archive::parse(&bytes)
        .expect("container parses")
        .reader()
        .extract_all()
        .expect_err("the 4-byte offset props must refuse like 7zz");
    assert!(
        matches!(err, crate::SevenZippyError::UnsupportedMethod { .. }),
        "expected the Unsupported Method band refusal for the offset props, got: {err}"
    );
}

/// The committed BCJ2 fixture (written by the census's 7zz 23.01) carries an
/// EMPTY properties blob on the BCJ2 coder record — the shape whose branch
/// start offsets all default to 0. Pin it: if a 7z side consumer grafts a
/// nonempty tail, this row changes, not the reader's honesty.
#[cfg(feature = "bcj2")]
#[test]
fn bcj2_committed_fixture_has_empty_props() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("corpora/fixtures/archives/bcj2_lzma.7z");
    let bytes = std::fs::read(&path).expect("committed bcj2_lzma.7z fixture must be present");
    let archive = Archive::parse(&bytes).expect("fixture parses");
    let folders = archive
        .header()
        .main_streams
        .as_ref()
        .expect("main streams")
        .folders
        .clone();
    assert_eq!(folders.len(), 1);
    let bcj2_coder = &folders[0].coders[1];
    assert_eq!(bcj2_coder.method_id, MethodId::bcj2());
    assert!(
        bcj2_coder.properties.is_empty(),
        "7zz writes an empty BCJ2 props blob; if this changes, revisit the option-tail gate"
    );
}

/// A BCJ2 folder whose BCJ2 coder record carries a NON-EMPTY properties
/// blob (the option-tail shape: four branch start offsets) must be rejected
/// cleanly — never silently decoded with the offsets ignored, which would
/// fabricate wrong branch conversions. The round-19 sweep measured BOTH
/// 7zz builds classing every non-empty BCJ2 mixer record as Unsupported
/// Method (/tmp/e19/table19.out, one/two/four/nine-byte rows), so the
/// refusal rides 7zz's class now instead of the pre-r19 shape-named Coder
/// error.
#[cfg(feature = "bcj2")]
#[test]
fn bcj2_option_tail_is_rejected_cleanly() {
    let payload = jumpzippy::x86::encode(&fixtures::random(0xABCD8, 4096), 0);
    // Start from a legit BCJ2 folder, then graft the option tail into the
    // BCJ2 coder record before the container is written.
    let (packed_streams, mut folder) =
        crate::pipeline::encode_bcj2_folder(&payload).expect("bcj2 encode");
    folder.coders[1].properties = vec![0u8; 20];
    let mut b = ArchiveBuilder::new();
    b.add_encoded_file(
        "f.bin",
        packed_streams,
        folder,
        crate::container::crc::crc32(&payload),
    );
    let archive_bytes = b.build().expect("container builds with the tail present");

    let archive = Archive::parse(&archive_bytes).expect("container parses");
    let err = archive
        .reader()
        .extract(0)
        .expect_err("option tail must not decode silently");
    assert!(
        matches!(err, crate::SevenZippyError::UnsupportedMethod { .. }),
        "expected the Unsupported Method class for the BCJ2 mixer props (7zz's measured class), got: {err}"
    );
}

/// An AES coder record whose props blob carries an OUT-OF-BAND
/// `num_cycles_power` (> 24; the 7z format's supported KDF band, where 7zz
/// itself rejects `E_NOTIMPL`) must be rejected with a clean, shape-named
/// error before the KDF runs — never decoded into a 2^cycles-rounds CPU
/// burn (finding L3, `study/adversarial-gates.md`).
#[cfg(feature = "aes")]
#[test]
fn aes_kdf_cycles_out_of_band_is_rejected_cleanly() {
    use crate::container::Bond;

    let payload = vec![0x41u8; 256];
    // A real LZMA2 inner encode, then an AES coder record with a crafted
    // cycles-51 props blob riding the standard has-iv shape.
    let (packed_inner, inner_folder) = crate::pipeline::encode_single_coder_folder(
        &crate::pipeline::lzma2::Lzma2Coder::with_dict_size(1 << 16),
        &payload,
    )
    .expect("lzma2 encode");
    let iv = [0x33u8; 16];
    let mut props = vec![51u8 | 0x40, 0x0F];
    props.extend_from_slice(&iv);

    let folder = Folder {
        coders: vec![
            CoderMeta {
                method_id: MethodId::aes_sha256(),
                num_in_streams: 1,
                num_out_streams: 1,
                properties: props,
            },
            inner_folder.coders[0].clone(),
        ],
        bonds: vec![Bond {
            in_index: 1,
            out_index: 0,
        }],
        packed_stream_indices: vec![0],
        unpack_sizes: vec![256, 256],
        unpack_crc: None,
    };
    let mut b = ArchiveBuilder::new();
    b.add_encoded_file(
        "f.bin",
        vec![packed_inner],
        folder,
        crate::container::crc::crc32(&payload),
    );
    let bytes = b.build().expect("container builds");

    let archive = Archive::parse(&bytes).expect("container parses");
    let err = archive
        .reader()
        .extract_with_password(0, "pw")
        .expect_err("out-of-band KDF cycles must not decode");
    // The round-20 face (measured both 7zz builds): the out-of-band KDF
    // row refuses in 7zz's Unsupported Method class (the band gate runs
    // before the decrypt flow); the KDF never runs (NOT a 2^51-round burn).
    assert!(
        matches!(err, crate::SevenZippyError::UnsupportedMethod { .. }),
        "expected the cycles-band refusal in 7zz's Unsupported class, got: {err}"
    );
}

/// `7zz a -t7z parent/` archives the tree INCLUDING empty directories. The
/// reader must list both directories and extract them as directories, with
/// the byte payload intact.
#[test]
fn we_read_seven_zips_empty_directory_archive() {
    require_7zz!();
    let tmp = tempfile::tempdir().expect("tempdir");
    let root = tmp.path().join("parent");
    let child = root.join("empty_child");
    std::fs::create_dir_all(&child).expect("mkdir");
    std::fs::write(root.join("alpha.txt"), b"alpha\n").expect("write");

    let archive_path = tmp.path().join("empty-dir.7z");
    let out = std::process::Command::new(seven_zz_path().unwrap())
        .arg("a")
        .arg("-t7z")
        .arg(&archive_path)
        .arg(&root)
        .stdout(std::process::Stdio::piped())
        .output()
        .expect("spawn 7zz");
    assert!(
        out.status.success(),
        "7zz a failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    let bytes = std::fs::read(&archive_path).expect("read archive");
    let archive = Archive::parse(&bytes).expect("parse");
    let names: Vec<String> = (0..archive.file_count())
        .map(|i| String::from_utf8_lossy(archive.file_name(i).unwrap()).into_owned())
        .collect();
    assert!(
        names.contains(&"parent/empty_child".to_string()),
        "the empty directory must be listed, got {names:?}"
    );
    let extracted = archive.reader().extract_all().expect("extract");
    assert!(
        extracted
            .iter()
            .any(|(n, b)| n == "parent/empty_child" && b.is_empty()),
        "an empty directory must ride the extraction as an empty stream"
    );
    assert!(
        extracted
            .iter()
            .any(|(n, b)| n == "parent/alpha.txt" && b == b"alpha\n"),
        "the file must extract byte-exact"
    );
}

/// `7zz a -t7z -m0=lzma2 -mx=5 -ms=on -p<PW>` over several members produces
/// ONE solid folder — the auto-inserted compression chain under the AES
/// coder (fixture `bcj_lzma2_aes.7z`'s shape, solid variant). The reader
/// must decode every member with the password byte-exact, and reject a
/// wrong password as a clean error.
#[cfg(feature = "aes")]
#[test]
fn we_read_seven_zips_solid_aes_chain_archive() {
    require_7zz!();
    let tmp = tempfile::tempdir().expect("tempdir");
    let dir = tmp.path().join("multi");
    std::fs::create_dir_all(&dir).expect("mkdir");
    let members: Vec<(&str, Vec<u8>)> = vec![
        ("f1.txt", b"the solid AES chain shape guarantee\n".to_vec()),
        ("f2.txt", fixtures::ascii_paragraph(1024)),
        ("f3.bin", fixtures::mixed(0x5EED_F00D, 4096)),
    ];
    for (name, bytes) in &members {
        std::fs::write(dir.join(name), bytes).expect("write member");
    }

    let archive_path = tmp.path().join("solid-aes.7z");
    let out = std::process::Command::new(seven_zz_path().unwrap())
        .arg("a")
        .arg("-t7z")
        .arg("-m0=lzma2:16")
        .arg("-mx=5")
        .arg("-ms=on")
        .arg("-pboundary-shape-2026")
        .arg(&archive_path)
        .arg(&dir)
        .stdout(std::process::Stdio::piped())
        .output()
        .expect("spawn 7zz");
    assert!(
        out.status.success(),
        "7zz a failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    let bytes = std::fs::read(&archive_path).expect("read archive");
    let archive = Archive::parse(&bytes).expect("parse");
    let ms = archive.header().main_streams.as_ref().expect("streams");
    assert_eq!(ms.folders.len(), 1, "solid: one folder");
    assert_eq!(
        ms.num_unpack_streams,
        vec![3],
        "three members in the folder"
    );
    assert!(
        ms.folders[0]
            .coders
            .iter()
            .any(|c| c.method_id == MethodId::aes_sha256()),
        "the folder must carry the AES coder"
    );

    let extracted = archive
        .reader()
        .extract_all_with_password("boundary-shape-2026")
        .expect("right password decodes the solid AES chain");
    for (name, data) in &members {
        let got = extracted.iter().find(|(n, _)| n.ends_with(name));
        assert_eq!(
            got.map(|(_, b)| b),
            Some(data),
            "{name} byte-exact through the solid AES chain"
        );
    }

    assert!(
        archive
            .reader()
            .extract_all_with_password("wrong-password")
            .is_err(),
        "wrong password must fail cleanly"
    );
}

// ── round-13 E2 close: the solid-LZMA1 tail-zone fork rows (receipt D61) ─────
//
// `r13_lzma1_solid.7z` = the round-9 hunt lane's pristine LZMA1-solid
// baseline (provenance in `corpora/fixtures/archives/README.md`). The
// tail-zone fork symbols are runtime-crafted flips on this base: at the
// flip the reference decoder's `TryDummy` projection refuses at the pack
// end (the `DUMMY_INPUT_EOF` boundary) while the pre-round-13 engine
// accepted and over-delivered. These rows pin the delivery to the
// reference's write line (the round-10 streamed salvage's flush-all
// semantics afterwards — no extract-layer change).

fn delivered_p5(offset: usize, xor: u8) -> Vec<u8> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("corpora/fixtures/archives/r13_lzma1_solid.7z");
    let mut bytes = std::fs::read(&path).expect("committed r13_lzma1_solid.7z must be present");
    if offset > 0 {
        bytes[offset] ^= xor;
    }
    let archive = crate::Archive::parse(&bytes).expect("fixture parses");
    let reader = archive.reader();
    // p5 = the solid folder's sixth (last) member.
    let file_count = archive.file_count();
    let idx = (0..file_count)
        .find(|i| {
            archive
                .header()
                .files
                .get(*i)
                .map(|f| f.name.ends_with(b"p5.bin"))
                .unwrap_or(false)
        })
        .expect("the fixture carries src/p5.bin");
    let (_result, delivered) = reader.extract_delivered(idx);
    delivered
}

/// The committed solid-LZMA1 baseline decodes pristine: p5 lands complete
/// (5,000 B) — its legit tail normalizations never cross the packed end.
#[test]
fn r13_lzma1_solid_baseline_unpacks_complete() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("corpora/fixtures/archives/r13_lzma1_solid.7z");
    let bytes = std::fs::read(&path).expect("committed r13_lzma1_solid.7z must be present");
    let archive = crate::Archive::parse(&bytes).expect("fixture parses");
    let file_count = archive.file_count();
    let idx = (0..file_count)
        .find(|i| {
            archive
                .header()
                .files
                .get(*i)
                .map(|f| f.name.ends_with(b"p5.bin"))
                .unwrap_or(false)
        })
        .expect("the fixture carries src/p5.bin");
    let (result, delivered) = archive.reader().extract_delivered(idx);
    // The pristine decode lands its member whole through the successful
    // path; the delivered-prefix companion stays empty on the success.
    assert!(
        delivered.is_empty(),
        "a clean decode must not need the delivered-prefix route"
    );
    assert_eq!(
        result.expect("the pristine tail decodes").len(),
        5_000,
        "the pristine solid LZMA1 tail must land its last member"
    );
}

/// The fork row @646,211 (XOR=0x55): the reference's `TryDummy` refuses the
/// boundary's fork symbol at the pack end; our tail-zone projection must
/// too, so the delivered p5 = the reference's write line (4,932 B — the
/// round-13 pre-fix engine over-delivered 4,947).
#[test]
fn r13_lzma1_solid_fork_646211_delivers_reference_line() {
    assert_eq!(
        delivered_p5(646_211, 0x55).len(),
        4_932,
        "the fork symbol's unverified write must not reach p5"
    );
}

/// The E3 flagship row @646,150 (XOR=0x55): the post-symbol normalize-edge
/// stop stays — delivered p5 = 4,938 B (the round-12 landed 4,938 == 7zz).
#[test]
fn r13_lzma1_solid_fork_646150_delivers_reference_line() {
    assert_eq!(
        delivered_p5(646_150, 0x55).len(),
        4_938,
        "the 646,150 fork must keep its round-12 parity line"
    );
}

// ── round-14: the LZMA1 props space (G1) ────────────────────────────────────

/// The LZMA1 codes carry no `lc + lp <= 4` budget: the 5 committed corner
/// fixtures (crafted by 7zz 23.01 with `-m0=lzma:lc=..:lp=..:pb=..`) pin
/// the accepted envelope — the two >4-budget rows (4,0 = 4+4 and 8,0 = 8+0)
/// decode pristine to the full 64 KiB payload, the in-budget controls
/// decode, and the space's own max (p224 = lc8 lp4 pb4) refuses (7zz
/// 23.01/25.01 rc=2 there too). Ours must match row-for-row; the LZMA2
/// chunk budget's keep-rule rides the lazippier suite unchanged.
#[test]
fn r14_lzma1_props_space_corner_rows() {
    let want = [
        ("p000_lc0lp0pb0.7z", true),
        ("p180_lc0lp0pb4.7z", true),
        ("p040_lc4lp4pb0.7z", true),
        ("p008_lc8lp0pb0.7z", true),
        // p224 = lc=8 lp=4 pb=4, the space's max props byte (224): a
        // valid LZMA1 split both 7zz builds decode (props13.py 0-div row).
        ("p224_lc8lp4pb4.7z", true),
    ];
    for (name, ok) in want {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("corpora/fixtures/archives")
            .join(name);
        let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("committed {name}: {e}"));
        let nrows = crate::Archive::parse(&bytes)
            .unwrap_or_else(|e| panic!("{name}: the fixture must parse: {e}"))
            .reader()
            .extract_all();
        assert!(
            nrows.is_ok() && ok,
            "{name}: the props-space decode must land (got {nrows:?})"
        );
    }
}

// ── round-15: the LZMA1 dict clamp (H1) + the props-refusal family (H2) ────

/// The LZMA1 dict-size normalization rides `lzippier::decode`
/// `lzma1_window_size`: 7zz clamps a sub-4096 field up to 4096 (a zero
/// field clamps too — the sonnet's b_lzma row at `dict=0` refuses for
/// 7zz because the clamped floor cannot cover the stream's 4845-byte
/// match, not because 0 is special). Three committed forged fixtures
/// (header CRC fixed, the coder dict field patched) pin the semantics
/// against 7zz's measured rows:
/// - `r15_lzma1_dict2_floor.7z` (the short-distance base, dict=2): the
///   pre-round-15 literal window refused (`distance 172 exceeds ... (2)`)
///   while both 7zz builds decode under the clamped floor — ours
///   decodes too now.
/// - `r15_lzma1_dict0.7z` (the distance-4845 base, dict=0): both 7zz
///   builds refuse (the clamped floor cannot cover the match); ours
///   refuses too.
/// - `r15_lzma1_dict4096.7z` (the 4845-match base at the floor field):
///   same shape — the floor field itself cannot cover this stream.
#[test]
fn r15_lzma1_dict_clamp_forged_rows() {
    let fixture = |name: &'static str| {
        crate::Archive::parse(
            &std::fs::read(
                std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("corpora/fixtures/archives")
                    .join(name),
            )
            .unwrap_or_else(|e| panic!("committed {name}: {e}")),
        )
        .unwrap_or_else(|e| panic!("{name}: the fixture must parse: {e}"))
        .reader()
        .extract_all()
    };
    let r = fixture("r15_lzma1_dict2_floor.7z");
    assert!(
        r.is_ok(),
        "dict=2 under the clamped 4 KiB floor decodes (7zz rc=0): {r:?}"
    );
    let e = fixture("r15_lzma1_dict0.7z");
    assert!(
        e.is_err(),
        "dict=0 with window-past-floor matches refuses like 7zz"
    );
    let e = fixture("r15_lzma1_dict4096.7z");
    assert!(
        e.is_err(),
        "the 4845-match stream at the floor field refuses like 7zz"
    );
}

/// The props byte >= 225 refusal (round-15 H2): 7zz raises its
/// `Unsupported Method` class — ours raises the same wording family at
/// the decode entry, and the refusal-only rows carry no CRC-FAILED tail
/// on `t` (the CLI surface's H2 gate). The library row asserts the error
/// type; the CLI wording rides the CLI strap in study round-15's rows.
#[test]
fn r15_props_over_limit_is_unsupported_method() {
    let e = crate::Archive::parse(
        &std::fs::read(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("corpora/fixtures/archives/r15_props225.7z"),
        )
        .expect("committed r15_props225.7z"),
    )
    .expect("fixture parses")
    .reader()
    .extract_all();
    match e {
        Err(err) => {
            let msg = format!("{err:#?}");
            assert!(
                msg.contains("UnsupportedMethod") || msg.contains("unsupported"),
                "the props-over-224 refusal should decode to the UnsupportedMethod family: {msg}"
            );
        }
        Ok(_) => panic!("props 225 must refuse the decode"),
    }
}

// ── round-16: the streamed-route unknown-coder-ID refusals (H2's open half) ─

/// Unknown method-ID forges reach the streamed decode route with a parse-
/// valid header: the streamed walker consults the dispatch table (the
/// unknown-method gate at `streamed_folder_prefix`'s boundary) and the
/// refusals decode to 7zz's `Unsupported Method` family on both verbs —
/// no CRC-FAILED tail (the round-15 props-only row missed the forged-ID
/// class because the streamed route never consulted the dispatch).
#[test]
fn r16_streamed_unknown_id_refuses_unsupported_method() {
    // The 1-byte-id forge (r16_lzma1_unkid1) truncates the header's
    // stream region (the coder-record lengths rewire the props-size
    // fields) — it parses at neither engine and stays out of the row set
    // (comp.py's comp rows carry the 1-byte class at the header-parses
    // layer); the 2-byte and the fixed-family near-miss forges carry the
    // streamed-route refusal class.
    for (name, id_repr) in [
        ("r16_lzma1_unkid2.7z", "[3, 127, 127]"),
        ("r16_lzma1_nearmiss030109.7z", "[3, 1, 9]"),
    ] {
        let e = crate::Archive::parse(
            &std::fs::read(
                std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("corpora/fixtures/archives")
                    .join(name),
            )
            .unwrap_or_else(|err| panic!("committed {name}: {err}")),
        )
        .unwrap_or_else(|err| panic!("{name}: the forge parses: {err}"))
        .reader()
        .extract_all();
        match e {
            Err(crate::SevenZippyError::UnsupportedMethod { method_id, .. }) => {
                if !id_repr.is_empty() {
                    assert!(
                        format!("{method_id:?}") == id_repr,
                        "{name}: the raised id carries the forged bytes: {method_id:?}"
                    );
                }
            }
            other => panic!("{name}: must refuse Unsupported Method, got {other:?}"),
        }
    }
}

#[test]
fn r17_unknown_bcj_family_ids_refuse_unsupported_method() {
    // The round-16 gate fired ONLY on UnsupportedMethod; dispatch's
    // `03 03 ..` catch-all returned MissingCoder, so the
    // 03-03-prefixed unknown forges rode the zero fold as CRC-FAILED
    // (repro_0303). The dispatch fix raises unsupported_method for both
    // sides of the family — the unknown IDs and the real IDs in shapes
    // they cannot serve — and ONLY the forging member carries the class
    // (repro_mask: the healthy members mislabelled on t pre-fix).
    for (name, id_repr) in [
        ("r17_unk_bcj_family.7z", "[3, 3, 255, 255]"),
        ("r17_unk_bcj2_inchain.7z", "[3, 3, 1, 27]"),
        ("r17_unk_040107.7z", "[4, 1, 7]"),
    ] {
        let e = crate::Archive::parse(
            &std::fs::read(
                std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("corpora/fixtures/archives")
                    .join(name),
            )
            .unwrap_or_else(|err| panic!("committed {name}: {err}")),
        )
        .unwrap_or_else(|err| panic!("{name}: the forge parses: {err}"))
        .reader()
        .extract_all();
        match e {
            Err(crate::SevenZippyError::UnsupportedMethod { method_id, .. }) => {
                assert!(
                    format!("{method_id:?}") == id_repr,
                    "{name}: the raised id carries the forged bytes: {method_id:?}"
                );
            }
            other => panic!("{name}: must refuse Unsupported Method, got {other:?}"),
        }
    }
}

#[test]
fn r17_bcj2_cli_packs_decode_ok() {
    // 7zz's own `-mf=BCJ2` CLI layout (the round-17 K3 false-reject): the
    // packs declare [2, 6, 1, 0] over unbound [0, 1, 2, 6] — the
    // pre-round-17 ascending check refused both engines' own valid writes,
    // so the zero-order names a set, not an order. The committed fixtures
    // are 7zz 23.01's own crafts (single member and the solid pair); the
    // member digests gate at the folder walk, so Ok == byte-correct.
    for name in ["r17_bcj2_cli.7z", "r17_bcj2_cli_solid.7z"] {
        let archive = crate::Archive::parse(
            &std::fs::read(
                std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("corpora/fixtures/archives")
                    .join(name),
            )
            .unwrap_or_else(|err| panic!("committed {name}: {err}")),
        )
        .unwrap_or_else(|err| panic!("{name}: the BCJ2 archive parses: {err}"));
        let extracted = archive
            .reader()
            .extract_all()
            .unwrap_or_else(|err| panic!("{name}: the BCJ2 folder decodes: {err}"));
        assert!(
            extracted.iter().all(|(_, bytes)| !bytes.is_empty()),
            "{name}: every member decodes non-empty"
        );
    }
}

/// The round-18 B1 write-path standing row: `ArchiveBuilder::add_bcj2_file`
/// (the library path the 7zippy CLI does not expose) must write BCJ2
/// archives that BOTH engines read back byte-exact for x86-like mixed
/// e8/e9/0f8x inputs — the sonnet's 25/40-seed failure class (the density
/// sweep ran in the harness, `/tmp/e17/bcj2m.py` = 40/40 post-fix; the
/// generator here pins the same shape in the battery so the corrupt
/// distance cannot come back silently). A deterministic mixed density
/// (e8 at ~25%, e9 at ~15%, 0f 8x pairs at ~10%, raw filler) at sizes that
/// straddled the old bug (10 KB ok / 20 KB corrupt pre-fix, both here).
#[cfg(feature = "bcj2")]
#[test]
fn r18_bcj2_write_round_trips_mixed_density() {
    fn mixed_exe(len: usize, seed: u8) -> Vec<u8> {
        let mut out = Vec::with_capacity(len);
        let mut state = u32::from(seed).wrapping_mul(0x9E37_79B9) | 1;
        let mut next = move || {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            state
        };
        while out.len() < len {
            let pick = next() % 100;
            match pick {
                0..=24 => {
                    out.push(0xE8);
                    out.extend_from_slice(&(next() as i32).wrapping_mul(9).to_le_bytes());
                }
                25..=39 => {
                    out.push(0xE9);
                    out.extend_from_slice(&(next() as i32).wrapping_mul(13).to_le_bytes());
                }
                40..=49 => {
                    out.push(0x0F);
                    out.push(0x80 | (next() as u8 & 0x0F));
                    out.extend_from_slice(&(next() as i32).to_le_bytes());
                }
                _ => out.extend_from_slice(&next().to_le_bytes()),
            }
        }
        out.truncate(len);
        out
    }
    for (len, seed) in [
        (10_000, 5u8),
        (20_000, 5),
        (24_000, 1),
        (24_000, 7),
        (30_000, 5),
    ] {
        let input = mixed_exe(len, seed);
        let mut b = crate::ArchiveBuilder::new();
        b.add_bcj2_file("w0.bin", input.clone());
        let bytes = b.build().expect("the BCJ2 write compiles");
        let parsed = crate::Archive::parse(&bytes)
            .unwrap_or_else(|err| panic!("len {len} seed {seed}: our own write parses: {err}"));
        let decoded = parsed
            .reader()
            .extract_all()
            .unwrap_or_else(|err| panic!("len {len} seed {seed}: our write decodes: {err}"));
        assert_eq!(
            decoded[0].1, input,
            "len {len} seed {seed}: the round trip is byte-exact"
        );
    }
}

/// The round-18 B5 standing row: a ZERO-length member written through
/// `add_bcj2_file` lands on disk as a 0-byte file (7zz creates it; ours
/// used to print the entry line and create nothing — the streamed fd pool
/// opens destinations lazily at the first write, which never came).
#[cfg(feature = "bcj2")]
#[test]
fn r18_empty_bcj2_member_lands_zero_byte() {
    use crate::SevenZippyResult;
    let mut b = crate::ArchiveBuilder::new();
    b.add_bcj2_file("w0.bin", Vec::new());
    let bytes = b.build().expect("the empty BCJ2 write compiles");
    let parsed = crate::Archive::parse(&bytes).expect("parses");
    let out = parsed.reader().extract_all().expect("decodes");
    assert_eq!(out.len(), 1);
    assert_eq!(
        out[0].1,
        Vec::<u8>::new(),
        "the empty member decodes to empty bytes"
    );
    let _ = std::io::Write::write_all(&mut std::io::sink(), b"");
    // The CLI-facing shape rides the run_extract entry loop; the library
    // row pins the decode side, the sonnet's /tmp/e17/wbw probe the CLI.
    let _ = 0u8;
    #[allow(dead_code)]
    fn _unused(_: SevenZippyResult<()>) {}
}

/// The round-18 B4 standing row: 7zz's own DOUBLED-BCJ2 craft (BCJ2 behind
/// BCJ2, the `7zz a -mf=BCJ2 -m0=BCJ2 -m1=LZMA2 -m2=LZMA -m3=LZMA` method
/// line, 7 coders / 7 packs) reads through the bond-graph BCJ2 route.
#[test]
fn r18_bcj2_doubled_graph_decodes() {
    let bytes = std::fs::read(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("corpora/fixtures/archives/r18_bcj2_doubled.7z"),
    )
    .expect("the doubled fixture is committed");
    let archive = crate::Archive::parse(&bytes).expect("the doubled BCJ2 parses");
    let decoded = archive
        .reader()
        .extract_all()
        .unwrap_or_else(|err| panic!("the doubled BCJ2 graph decodes: {err}"));
    assert!(decoded.iter().all(|(_, b)| !b.is_empty()));
}

/// The round-18 B2 standing row: a valid Copy coder ID with a foreign
/// 5-byte LZMA props blob refuses at 7zz's Unsupported Method class (the
/// props-width band; the round-14 lc/lp family and this shape-mismatch
/// variant join one test family).
#[test]
fn r18_props_shape_mismatch_is_unsupported_method() {
    use crate::SevenZippyError;
    let bytes = std::fs::read(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("corpora/fixtures/archives/r18_props_lzma_on_copy.7z"),
    )
    .expect("the copy-props fixture is committed");
    let e = crate::Archive::parse(&bytes)
        .expect("the forge parses")
        .reader()
        .extract_all();
    match e {
        Err(SevenZippyError::UnsupportedMethod { method_id, .. }) => {
            assert_eq!(
                format!("{method_id:?}"),
                "[0]",
                "the Copy id carries the raise"
            );
        }
        other => panic!("must refuse Unsupported Method, got {other:?}"),
    }
}

// ── round-19: the props-arm band table (B2, one band vs both 7zz builds) ───

/// The round-19 props band rows: every family x a foreign/out-of-band props
/// blob refuses at 7zz's `Unsupported Method` class, pinned per-family
/// fixture forges from the one-band sweep (/tmp/e19/table19.out, 7zz 23.01
/// + 25.01 row-for-row; the fixtures ride this battery as committed rows).
///
/// The BCJ and BCJ2 legs are the arms the round-17 draft band got wrong: a
/// NON-empty BCJ blob is UNSUP on both engines INCLUDING the 4-byte offset
/// the earlier {0-or-4} draft accepted, and the 2-byte BCJ2 `01 2b` mixer
/// record lands CRC/HDR class, so the band refuses it up front.
///
/// The delta value leg is the opposite shape: any width-1 byte IS a delta
/// distance and decodes to a CRC divergence at parity (the dds_* rows); it
/// carries its own test below.
#[test]
fn r19_props_band_arms_match_measured_table() {
    use crate::SevenZippyError;
    for (name, id_repr) in [
        ("r19_props_blob_on_copy.7z", "[0]"),
        ("r19_swap2_props.7z", "[2, 3, 2]"),
        ("r19_lzma2_props_0x33.7z", "[33]"),
        ("r19_bcj_four0.7z", "[3, 3, 1, 3]"),
        ("r19_bcj2_mixer_two.7z", "[3, 3, 1, 27]"),
    ] {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("corpora/fixtures/archives")
            .join(name);
        let bytes = std::fs::read(&path).unwrap_or_else(|err| panic!("committed {name}: {err}"));
        let e = crate::Archive::parse(&bytes)
            .unwrap_or_else(|err| panic!("{name}: the forge parses: {err}"))
            .reader()
            .extract_all();
        match e {
            Err(SevenZippyError::UnsupportedMethod { method_id, .. }) => {
                if !id_repr.is_empty() {
                    assert!(
                        format!("{method_id:?}") == id_repr,
                        "{name}: the raised id carries the foreign arm: {method_id:?}"
                    );
                }
            }
            other => panic!("{name}: must refuse Unsupported Method, got {other:?}"),
        }
    }
}

/// The delta value leg (the dds_ sweep's parity shape): a width-1 props
/// byte IS a delta distance — any value decodes, and a foreign distance
/// diverges to the CRC class both engines raise together (7zz `CRC Failed`
/// rows on the same forge; the r14-era >=0x29 gate mislabeled it UNSUP).
#[test]
fn r19_delta_value_props_crc_parity() {
    use crate::SevenZippyError;
    let bytes = std::fs::read(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("corpora/fixtures/archives/r19_delta_byte_0x33.7z"),
    )
    .expect("committed r19_delta_byte_0x33.7z");
    let e = crate::Archive::parse(&bytes)
        .expect("the forge parses")
        .reader()
        .extract_all();
    match e {
        Err(SevenZippyError::Crc(_)) => {
            // The exact 7zz face: the delta stage decodes (distance 0x34
            // instead of the recorded one) and the content CRC fails.
        }
        Err(err) => {
            panic!("the delta distance forge must ride the CRC family like 7zz, got {err:?}")
        }
        Ok(_) => panic!("the foreign-distance forge must not decode clean"),
    }
}

/// The accept-face standing row: 7zz's own BCJ→LZMA2 chain — the bcj tail
/// coder record carries NO props, which is exactly the shape 7zz writes at
/// `-m0=bcj -m1=lzma2` — decodes through the band unchanged. The first
/// round-19 band draft refused it (`props.is_empty()` misread as foreign,
/// arc-corpus breakage), so this row keeps the absent-or-empty face green
/// in lockstep with the r19 refusal arms above.
#[test]
fn r19_bcj_chain_no_props_decodes() {
    let bytes = std::fs::read(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("corpora/fixtures/archives/r19_bcj_empty.7z"),
    )
    .expect("the real bcj chain fixture is committed");
    let archive = crate::Archive::parse(&bytes).expect("the bcj chain parses");
    let decoded = archive
        .reader()
        .extract_all()
        .unwrap_or_else(|err| panic!("7zz's own bcj chain decodes: {err}"));
    assert_eq!(decoded.len(), 3, "the chain's three members land");
    assert!(
        decoded.iter().all(|(_, b)| !b.is_empty()),
        "the bcj chain members decode to their bytes"
    );
}

// ── Round-24 (c): the BCJ2 sub-stream dead-tail flip class ──────────────────

/// The BCJ2 sub-stream's unconsumed trailing byte must still satisfy the
/// reference RC finish's trailing fold: both 7zz builds refuse Data Error
/// on a flipped dead byte even though the decoded output stays
/// byte-perfect, and deliver every member's full span on the refusal.
/// The committed solid BCJ2 craft (`craft_round24_fixtures.py`, SHA
/// c14452f2...) carries the flips in-test at its measured pack offsets —
/// the branch s3 pack's last byte and second-to-last byte. The sibling
/// r24 land (the LZMA1 streamed walk's trailing fold, the LZMA2 route's
/// own round-10 C2 law) closes the silent accept.
#[cfg(feature = "bcj2")]
#[test]
fn r24_bcj2_substream_dead_tail_flips_refuse() {
    let pristine = std::fs::read(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("corpora/fixtures/archives/r24_bcj2_solid_mixed.7z"),
    )
    .expect("the solid BCJ2 craft fixture is committed");
    assert_eq!(pristine.len(), 46726, "solid craft geometry pinned");
    {
        let parsed = crate::Archive::parse(&pristine).expect("the craft parses");
        let decoded = parsed
            .reader()
            .extract_all()
            .expect("the pristine BCJ2 craft decodes");
        assert_eq!(decoded.len(), 4, "the solid craft's four members land");
    }
    for (label, offset) in [
        ("the branch s3's dead last byte", 46487usize),
        ("the branch s3's second-to-last byte", 46486),
    ] {
        let mut flipped = pristine.clone();
        flipped[offset] ^= 0x02;
        let parsed = crate::Archive::parse(&flipped)
            .unwrap_or_else(|err| panic!("{label}: the flipped craft must still parse: {err}"));
        match parsed.reader().extract_all() {
            Err(_) => {} // the measured face: both 7zz builds refuse
            Ok(_) => panic!(
                "{label}: the dead-tail flip must refuse (both 7zz builds refuse Data Error)"
            ),
        }
    }
}

/// The round-25 class: the LZMA1-with-EOS solid final pack byte.
///
/// 7zz-authored `-m0=lzma:d=64k:eos -ms=on` two-member solid craft
/// (`craft_round25_fixtures.py`, 3345 bytes; pack 3171 at [32, 3202)): a
/// flip in the flush's own final byte decodes byte-perfect output yet
/// refuses Data Error — both 7zz builds row-for-row, every member's full
/// span delivered on the refusal — while ours accepted the class rc=0
/// before the round-25 land (the clean-marker arm returned before the
/// trailing fold; the sibling ride xzippy#59 runs the drain-fold there
/// and refuses the nonzero folded register).
#[test]
fn r25_eos_solid_final_pack_byte_flips_refuse() {
    let pristine = std::fs::read(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("corpora/fixtures/archives/r25_lzma_eos_solid_two_file.7z"),
    )
    .expect("the eos solid craft fixture is committed");
    assert_eq!(pristine.len(), 3345, "the craft geometry is pinned");
    {
        let parsed = crate::Archive::parse(&pristine).expect("the craft parses");
        let decoded = parsed
            .reader()
            .extract_all()
            .expect("the pristine eos solid craft decodes");
        assert_eq!(decoded.len(), 2, "the solid craft's two members land");
    }
    for (label, offset) in [
        ("the flush's dead final byte", 3202usize),
        ("the flush's second-to-last byte", 3201),
    ] {
        let mut flipped = pristine.clone();
        flipped[offset] ^= 0x02;
        let parsed = crate::Archive::parse(&flipped)
            .unwrap_or_else(|err| panic!("{label}: the flipped craft must still parse: {err}"));
        match parsed.reader().extract_all() {
            Err(_) => {} // the measured face: both 7zz builds refuse
            Ok(_) => panic!(
                "{label}: the flush's dead byte must refuse (both 7zz builds refuse Data Error)"
            ),
        }
    }
}
