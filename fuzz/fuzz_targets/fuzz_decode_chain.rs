//! Fuzz the chained-coder folder-decode dispatch behind `x`/`t`: the generic
//! bond-graph walk (`pipeline::decode_chain`) and the dedicated BCJ2 / AES
//! folder routes it hands off to.
//!
//! Unlike the codec targets (#64) this one does not drive a sibling decode
//! API directly — it drives the *archive* route: the harness builds a real
//! chain archive with this repo's own writer (`ArchiveBuilder`, the same
//! encode path the CLI rides — the LZMA2-outer chain lanes through the
//! `chain` hook surface those writes ride since `encode_all` opened up),
//! then the fuzz input mangles those bytes before
//! `Archive::parse → reader().extract*()` runs. Everything the
//! builder emits must not panic the reader: a clean `Err` (invalid header,
//! CRC reject, codec error, unsupported coder, …) or a successful decode is
//! the only acceptable outcome; a panic, hang, or sanitizer abort is a
//! finding.
//!
//! The input's first three bytes pick a bounded CoderSpec over the layer5 /
//! layer1 route (the same shapes `oracle::CoderSpec` encodes as `-m`
//! arguments):
//!
//! - byte 0: lane selector (`% 32`): copy, lzma2, lzma, memory-safe pairs
//!   (copy→copy, delta→copy, delta→lzma, delta→lzma2), the BCJ family ×6
//!   before lzma2 (7zz's default-shaped two-coder folders) plus x86→lzma,
//!   the BCJ2 four-stream lane, the AES lanes (bit 5 of byte 2 picks
//!   between the bare AES+LZMA2 pair and AES wrapped over the BCJ→LZMA2
//!   chain — the shape 7zz's own `-mx≥5` chainer writes on winexe-like
//!   members, the census v19 probe's FAIL shape), and the codec-breadth
//!   singles (ppmd, bzip2, deflate, deflate64) — the DECODE_LEDGER's
//!   "archive seeds beyond codec-good form" row: these decode through the
//!   archive route while `fuzz_codec_streams` drives the codec APIs;
//!   lanes 20..31 fall back to copy so the selector stays bounded.
//! - byte 1: level selector over bounded dicts (64 KiB–1 MiB) and bounded
//!   delta distances (1–8; `DeltaCoder` itself clamps the spec max 256 —
//!   the harness cap sits far under the format's ceiling).
//! - byte 2: shape selector: low 3 bits = patch steps (0 → the lane's
//!   pristine archive), high 2 bits = tail truncation (none / 7/8 / 3/4 /
//!   1/2 of the bytes kept).
//! - bytes 3..: the live payload for the builder **and** the patch program —
//!   3-byte steps `(offset LE u16, xor-value)` applied to the built archive.
//!   Zeroed steps keep the archive valid, so the corpus lands directly on
//!   deep decode paths; a step flips one byte anywhere in the container
//!   (coded streams, folder metadata, CRC fields).

#![no_main]

use libfuzzer_sys::fuzz_target;
use sevenzippy::container::{Bond, Coder as CoderMeta, Folder, MethodId};
use sevenzippy::pipeline::bcj::{BcjArch, BcjCoder};
use sevenzippy::pipeline::chain::{ChainCoder, PreStage};
use sevenzippy::pipeline::delta::DeltaCoder;
use sevenzippy::pipeline::lzma::LzmaCoder;
use sevenzippy::pipeline::lzma2::Lzma2Coder;
use sevenzippy::pipeline::bzip2::Bzip2Coder;
use sevenzippy::pipeline::deflate::DeflateCoder;
use sevenzippy::pipeline::deflate64::Deflate64Coder;
use sevenzippy::pipeline::ppmd::PpmdCoder;
use sevenzippy::pipeline::{Coder, CopyCoder};
use sevenzippy::ArchiveBuilder;

/// Password for the AES+LZMA2 lane (`ArchiveBuilder::add_encrypted_file`)
/// and the password-routed extraction pass.
const PASSWORD: &str = "decode-chain-fuzz";

/// Bounded dictionary sizes for the LZMA / LZMA2 lanes (byte 1 picks).
const DICTS: [u32; 3] = [1 << 16, 1 << 18, 1 << 20];

/// Caller-side payload cap: chain encodes run per exec, so keep the live
/// payload (and each exec's encode work) bounded.
const PAYLOAD_CAP: usize = 4 * 1024;

/// Patch-program cap: at most 7 byte flips per input.
const PATCH_STEP_CAP: usize = 7;

/// Fallback payloads for inputs too short to carry bytes (keeps every lane
/// reachable from sub-8-byte inputs).
const LEVEL0_PAYLOADS: [&[u8]; 4] = [
    b"7zippy decode-chain fuzzer empty lane payload",
    &[0u8; 64],
    b"x86\x90binary-ish\x90payload\x90e8e8ebebebc3c3c3909090",
    b"audio-ish interleaved channels \x40\x80\x41\x81\x42\x82 for delta lanes",
];

/// Delta distances the harness calls good practice (spec max is 256 and
/// `DeltaCoder` clamps to it; the fuzz-side cap stays far under).
const DELTA_DISTANCES: [usize; 8] = [1, 2, 3, 4, 5, 6, 7, 8];

/// Chain-fold one inner filter (applied first on encode) under one outer
/// compressor: the two-coder one-bond folder shape 7zz writes for
/// `-m0=<filter> -m1=<coder>` (gotcha #2: plain `7zz a` at `-mx≥5` emits
/// these chains by default, so the reader's bond-graph path must be honest).
fn filter_under_compressor(
    filter: &dyn Coder,
    compressor: &dyn Coder,
    payload: &[u8],
) -> Option<(Folder, Vec<u8>)> {
    let filtered: Vec<u8> = filter.encode(payload).ok()?;
    let packed: Vec<u8> = compressor.encode(&filtered).ok()?;
    let folder = Folder {
        coders: vec![
            // Outer coder: reads the packed stream, outputs `filtered`.
            CoderMeta {
                method_id: compressor.method_id(),
                num_in_streams: 1,
                num_out_streams: 1,
                properties: compressor.properties(),
            },
            // Inner coder: bonded to the outer coder's output, its own output
            // is the folder's final stream (the plaintext).
            CoderMeta {
                method_id: filter.method_id(),
                num_in_streams: 1,
                num_out_streams: 1,
                properties: filter.properties(),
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
    Some((folder, packed))
}


/// Chain-fold a head filter under LZMA2 through the hook surface — the
/// `ChainCoder` route (`encode_all`'s own surface; the writer path
/// `cmd_add`'s `-m0/-m1` chain spec rides). Same two-coder one-bond folder
/// shape, written through the BATCHED entry so both of its legs ride: the
/// knob-off serial shape reads byte-identical to the singular form, and a
/// set `XZIPPY_PAR_THREADS`/`XZIPPY_PAR_CHUNK` env (the shape byte's
/// 0x40 bit flips it per exec, adversarial review F51) drives the same
/// fragment framer the census's CENSUS_CHAIN_MULTI cell and the A/B
/// receipts ride — the fuzz now covers both, not knob-off only.
fn chain_under_lzma2(
    chain: &ChainCoder,
    payload: &[u8],
) -> Option<(Folder, Vec<u8>)> {
    let out = sevenzippy::pipeline::chain::encode_chain_folders_batched(chain, &[payload])?;
    match out {
        Ok(mut streams) => {
            if streams.len() != 1 {
                return None;
            }
            streams.pop().map(|(packed, folder)| (folder, packed))
        }
        // One failed fragment failed the queue call; the target's build-ok
        // bookkeeping treats a writer reject as a non-finding, same as the
        // other lanes' `.ok()?`-style rejections.
        Err(_) => None,
    }
}

/// Wrap a `filter_under_compressor`-shaped chain in the AES coder: encrypt
/// the chain's packed stream (raw, the same way 7zz straps AES over an
/// already-compressed stream). The folder keeps the chain's coder list and
/// gains the outer AES stage: coders `[AES, compressor, filter]`, bonds
/// `{(1,0),(2,1)}`, one implicit packed stream, and unpack sizes
/// `[plain chain stream, filtered, payload]` — the pre-encryption length
/// goes on the AES coder's output, exactly as 7zz records it.
fn aes_over_chain(
    chain: (Folder, Vec<u8>),
    password: &str,
) -> Option<(Folder, Vec<u8>)> {
    let (inner, packed) = chain;
    if inner.coders.len() != 2 || inner.bonds.len() != 1 {
        return None;
    }
    let enc = lockzippy::encrypt::encrypt_7z(&packed, password).ok()?;
    let (compressor, filter) = (inner.coders[0].clone(), inner.coders[1].clone());
    let folder = Folder {
        coders: vec![
            CoderMeta {
                method_id: MethodId::aes_sha256(),
                num_in_streams: 1,
                num_out_streams: 1,
                properties: enc.props,
            },
            compressor,
            filter,
        ],
        bonds: vec![
            Bond {
                in_index: 1,
                out_index: 0,
            },
            Bond {
                in_index: 2,
                out_index: 1,
            },
        ],
        packed_stream_indices: vec![0],
        unpack_sizes: vec![packed.len() as u64, inner.unpack_sizes[0], inner.unpack_sizes[1]],
        unpack_crc: None,
    };
    Some((folder, enc.ciphertext))


}

fuzz_target!(|data: &[u8]| {
    // ── Spec selection (bounded; short inputs fall back to defaults) ──────────
    let lane = data.first().map_or(0, |&b| b % 32);
    let level = data.get(1).map_or(0, |&b| b);
    let shape = data.get(2).map_or(0, |&b| b);
    // shape bit 6 (0x40): the chain lanes build through the knob-ON fragment
    // queue (XZIPPY_PAR_THREADS=2, 64 KiB fragments); off: the serial leg.
    // The env flips per exec and is removed at the target's end so a class
    // of execs never leaks into the next one (adversarial review F51).
    if shape & 0x40 != 0 {
        std::env::set_var("XZIPPY_PAR_THREADS", "2");
        std::env::set_var("XZIPPY_PAR_CHUNK", "65536");
    }
    let dict_size = DICTS[level as usize % DICTS.len()];
    let delta_distance = DELTA_DISTANCES[(level % 8) as usize];

    // ── Live payload: the archive is rebuilt from in-memory bytes per exec ───
    let mut payload: Vec<u8> = data.get(3..).map_or(Vec::new(), |d| d.to_vec());
    if payload.len() > PAYLOAD_CAP {
        payload.truncate(PAYLOAD_CAP);
    }
    if payload.is_empty() {
        payload = LEVEL0_PAYLOADS[(level >> 3) as usize & 3].to_vec();
    }

    // ── Build the lane's chain archive with the repo's own writer ────────────
    // `add_encoded_file` carries the pre-built folder metadata; the file CRC
    // rides as 0 here (extract() never verifies SubStreams CRCs, and mangled
    // header CRCs are exactly the surface under test — the real writer path
    // emits crc32(content)).
    let mut builder = ArchiveBuilder::new();
    let mut build_ok = true;
    match lane {
        0 => {
            builder.add_copy_file("f", payload.clone());
        }
        1 => {
            builder.add_file(
                "f",
                payload,
                Box::new(Lzma2Coder::with_dict_size(dict_size)),
            );
        }
        2 => {
            builder.add_file("f", payload, Box::new(LzmaCoder::with_dict_size(dict_size)));
        }
        3 | 6 => {
            // Memory-safe pairs whose outer coder is Copy: copy→copy (pure
            // two-coder bond-graph identity) and delta→copy (the filter rides
            // the generic chain walk, no codec between it and the output).
            let inner: Box<dyn Coder> = match lane {
                3 => Box::new(CopyCoder),
                _ => Box::new(DeltaCoder::new(delta_distance)),
            };
            if let Some((folder, packed)) =
                filter_under_compressor(inner.as_ref(), &CopyCoder, &payload)
            {
                builder.add_encoded_file("f", vec![packed], folder, 0);
            } else {
                build_ok = false;
            }
        }
        4 => {
            if let Some((folder, packed)) = chain_under_lzma2(
                &ChainCoder::with_dict_size(PreStage::Delta(delta_distance), dict_size),
                &payload,
            ) {
                builder.add_encoded_file("f", vec![packed], folder, 0);
            } else {
                build_ok = false;
            }
        }
        5 => {
            if let Some((folder, packed)) = filter_under_compressor(
                &DeltaCoder::new(delta_distance),
                &LzmaCoder::with_dict_size(dict_size),
                &payload,
            ) {
                builder.add_encoded_file("f", vec![packed], folder, 0);
            } else {
                build_ok = false;
            }
        }
        7..=13 => {
            let arch = match lane {
                8 => BcjArch::Arm,
                9 => BcjArch::ArmThumb,
                10 => BcjArch::PowerPc,
                11 => BcjArch::Ia64,
                12 => BcjArch::Sparc,
                _ => BcjArch::X86,
            };
            // Lane 13 is the alternate pair x86 under raw lzma (the chain
            // hook's surface is LZMA2-outer only), which keeps the hand-run
            // two-coder build; every other BCJ lane rides the hook surface.
            if lane == 13 {
                if let Some((folder, packed)) = filter_under_compressor(
                    &BcjCoder::new(arch),
                    &LzmaCoder::with_dict_size(dict_size),
                    &payload,
                ) {
                    builder.add_encoded_file("f", vec![packed], folder, 0);
                } else {
                    build_ok = false;
                }
            } else if let Some((folder, packed)) = chain_under_lzma2(
                &ChainCoder::with_dict_size(
                    PreStage::Bcj {
                        arch,
                        start_pos: 0,
                    },
                    dict_size,
                ),
                &payload,
            ) {
                builder.add_encoded_file("f", vec![packed], folder, 0);
            } else {
                build_ok = false;
            }
        }
        14 => {
            builder.add_bcj2_file("f", payload);
        }
        15 => {
            // AES lanes — `shape` bit 5 picks the topology:
            //   0: the bare AES+LZMA2 pair (7zz `-mx<5 -p…`, our writer).
            //   1: AES over the BCJ→LZMA2 chain (7zz `-mx≥5` auto-filter on
            //      winexe-like members — census v19's decoded-gap shape).
            match filter_under_compressor(
                &BcjCoder::new(BcjArch::X86),
                &Lzma2Coder::with_dict_size(dict_size),
                &payload,
            ) {
                Some(chain) if shape & 0x20 != 0 => match aes_over_chain(chain, PASSWORD) {
                    Some((folder, packed)) => {
                        builder.add_encoded_file("f", vec![packed], folder, 0);
                    }
                    None => build_ok = false,
                },
                Some(_) => {
                    builder.add_encrypted_file("f", payload, PASSWORD);
                }
                None => build_ok = false,
            }
        }
        16..=19 => {
            // Codec-breadth singles (DECODE_LEDGER "archive seeds beyond
            // codec-good form"): the four encoder-only codecs decode at the
            // archive level here; `fuzz_codec_streams` owns their codec-API
            // surface. Lanes 20..31 are spare slots and fall through to copy.
            let coder: Box<dyn Coder> = match lane {
                16 => Box::new(PpmdCoder::new()),
                17 => Box::new(Bzip2Coder),
                18 => Box::new(DeflateCoder),
                _ => Box::new(Deflate64Coder),
            };
            builder.add_file("f", payload, coder);
        }
        _ => {
            builder.add_copy_file("f", payload.clone());
        }
    }
    if !build_ok {
        return;
    }
    let mut arc = match builder.build() {
        Ok(bytes) => bytes,
        // Encoder rejects are the writer's own clean behavior, not findings.
        Err(_) => return,
    };

    // ── Mangle the built archive with the fuzz input's patch program ─────────
    if shape >> 3 != 0 {
        // Tail truncation: drop the last ~1/8, ~1/4, or ~1/2 of the bytes.
        let (num, den) = match (shape >> 3) & 0x3 {
            1 => (7, 8),
            2 => (3, 4),
            _ => (1, 2),
        };
        arc.truncate(arc.len().max(32) * num / den);
    }
    let steps = ((shape & 0x07) as usize).min(PATCH_STEP_CAP);
    let ctl = data.get(3..).map_or(&[][..], |d| d);
    if !arc.is_empty() {
        for k in 0..steps {
            if k * 3 + 2 >= ctl.len() {
                break;
            }
            let off = u16::from_le_bytes([ctl[k * 3], ctl[k * 3 + 1]]) as usize;
            let arc_len = arc.len();
            arc[off % arc_len] ^= ctl[k * 3 + 2];
        }
    }

    // ── Parse + extract: clean Err or success; panic/UB is the finding ───────
    if let Ok(archive) = sevenzippy::Archive::parse(&arc) {
        let _ = archive.reader().extract_all();
        // The password pass only re-decodes when the parsed folder set really
        // holds an AES coder (the other 15 lanes would just repeat the work).
        let has_aes_coder = archive.header().main_streams.as_ref().is_some_and(|ms| {
            ms.folders.iter().any(|folder| {
                folder
                    .coders
                    .iter()
                    .any(|c| c.method_id == MethodId::aes_sha256())
            })
        });
        if has_aes_coder {
            let _ = archive.reader().extract_all_with_password(PASSWORD);
        }
    }
    if shape & 0x40 != 0 {
        std::env::remove_var("XZIPPY_PAR_THREADS");
        std::env::remove_var("XZIPPY_PAR_CHUNK");
    }
});
