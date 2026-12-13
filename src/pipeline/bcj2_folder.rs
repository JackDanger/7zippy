//! BCJ2 multi-coder folder decoder.
//!
//! Two measured layouts ride this route (the round-17 K3 measurement —
//! `7zz a -ms=off -mf=BCJ2` archives of varying member counts and solid
//! settings, 7zz 23.01 + 25.01):
//!
//! ```text
//! 7zz's CLI topology (every `-mf=BCJ2` archive on disk):
//!   coder 0: LZMA  (1 in, 1 out)  — one branch stream
//!   coder 1: LZMA  (1 in, 1 out)  — the other branch stream
//!   coder 2: LZMA2 (1 in, 1 out)  — the main stream
//!   coder 3: BCJ2  (4 in, 1 out)  — reassembles the four streams
//!
//!   bonds: BCJ2's in slots 3/4/5 are fed by coders 2/1/0 (out slots 2/1/0);
//!   BCJ2's in slot 6 = the raw range-coder slice (fed by a pack).
//!
//! our own 2-coder shape (the bcj2_lzma.7z fixture):
//!   coder 0: LZMA  (1 in, 1 out)
//!   coder 1: BCJ2  (4 in, 1 out)
//!   bond: BCJ2's in slot 1 (main) is fed by LZMA's output; the other
//!   three inputs take packs (call, jump, range raw).
//! ```
//!
//! Both graphs resolve BCJ2's four inputs the same way: each in slot is
//! either fed by one single-in/single-out coder (decoded from its own pack)
//! or a packed slice. The four resolved bytes feed the reassembly in BCJ2's
//! slot order — streams[0..3] = main, call, jump, range_coder.
//!
//! Reference: LZMA SDK `CPP/7zip/Archive/7z/7zFolderOutStream.cpp`
//! and `CPP/7zip/Archive/7z/7zDecode.cpp`.

use crate::container::{Folder, MethodId};
use crate::error::{SevenZippyError, SevenZippyResult};

/// Is this a BCJ2 folder the dedicated route can decode?
///
/// Returns `true` when the folder holds exactly one BCJ2 coder
/// (`[0x03,0x03,0x01,0x1B]`, 4 in / 1 out) as the LAST coder — its output is
/// the folder's final output stream — and the pack indices are the four
/// unbound input slices. The bonded feeders are decoded one level deep; a
/// deeper graph refuses inside [`decode_bcj2_folder`].
pub fn is_bcj2_lzma_folder(folder: &Folder) -> bool {
    let bcj2_id = MethodId(vec![0x03, 0x03, 0x01, 0x1B]);
    let mut bcj2_at: Option<usize> = None;
    for (ci, c) in folder.coders.iter().enumerate() {
        if c.method_id == bcj2_id {
            if bcj2_at.is_some() || c.num_in_streams != 4 || c.num_out_streams != 1 {
                return false;
            }
            bcj2_at = Some(ci);
        }
    }
    let Some(ci) = bcj2_at else {
        return false;
    };
    ci + 1 == folder.coders.len() && folder.packed_stream_indices.len() == 4
}

/// Decode a BCJ2 folder resolved through the folder's own bond graph.
///
/// `packed_streams` carries the folder's pack slices in pack order; the
/// `folder.packed_stream_indices` list assigns them to input slots (the
/// k-th declared slot consumes the k-th pack — the same convention the
/// generic bond-graph walk in [`crate::pipeline`] runs).
///
/// # Errors
///
/// Returns `NotYetImplemented` when the folder is not a BCJ2 topology, and
/// `invalid_header` for graphs the walk cannot resolve honestly; decode
/// errors from the LZMA/LZMA2 branch decoders and jumpzippier propagate.
#[cfg(feature = "bcj2")]
pub fn decode_bcj2_folder(folder: &Folder, packed_streams: &[&[u8]]) -> SevenZippyResult<Vec<u8>> {
    if !is_bcj2_lzma_folder(folder) {
        return Err(SevenZippyError::not_yet_implemented(
            "BCJ2 folder with non-LZMA inner coder",
        ));
    }
    if packed_streams.len() != 4 {
        return Err(SevenZippyError::invalid_argument(format!(
            "BCJ2 folder needs 4 packed streams, got {}",
            packed_streams.len()
        )));
    }
    // The BCJ2 coder record's properties blob carries the four branch
    // start offsets the 7z format allows (`1B` coder props, varints).
    // jumpzippier has no offset surface, so an empty blob (what every 7zz
    // CLI archive and our own writer emit, pinned by the bcj2_lzma.7z
    // fixture test) is the only shape this reader can decode honestly: a
    // non-empty tail is a clean, shape-named rejection — never silently
    // decoded wrong bytes.
    let bcj2_idx = folder
        .coders
        .iter()
        .position(|c| c.method_id == MethodId(vec![0x03, 0x03, 0x01, 0x1B]))
        .expect("is_bcj2_lzma_folder found the BCJ2 coder");
    let bcj2_props = &folder.coders[bcj2_idx].properties;
    if !bcj2_props.is_empty() {
        return Err(SevenZippyError::Coder(
            format!(
                "BCJ2 coder with non-empty properties blob ({} bytes of branch start offsets, unsupported)",
                bcj2_props.len()
            )
            .into(),
        ));
    }

    // Global in/out stream numbering (coder order), the same numbering the
    // bond-graph walk in `crate::pipeline` uses; each output slot knows the
    // coder that produces it.
    let mut coder_out_base = Vec::with_capacity(folder.coders.len());
    let mut coder_in_base = Vec::with_capacity(folder.coders.len());
    let mut out_cursor = 0usize;
    let mut in_cursor = 0usize;
    for c in &folder.coders {
        coder_out_base.push(out_cursor);
        coder_in_base.push(in_cursor);
        out_cursor += c.num_out_streams as usize;
        in_cursor += c.num_in_streams as usize;
    }
    let total_in = in_cursor;
    let total_out = out_cursor;

    let mut coder_of_out = vec![usize::MAX; total_out];
    for (ci, &base) in coder_out_base.iter().enumerate() {
        let count = folder.coders[ci].num_out_streams as usize;
        for slot in &mut coder_of_out[base..base + count] {
            *slot = ci;
        }
    }

    let mut in_src: Vec<Option<usize>> = vec![None; total_in];
    let mut bonded_out = vec![false; total_out];
    for b in &folder.bonds {
        let i = b.in_index as usize;
        let o = b.out_index as usize;
        if i >= total_in || o >= total_out {
            return Err(SevenZippyError::invalid_header(format!(
                "bond ({i},{o}) outside folder streams({total_in} in, {total_out} out)"
            )));
        }
        in_src[i] = Some(o);
        bonded_out[o] = true;
    }

    // Pack assignment: the k-th declared slot consumes the k-th pack.
    let psi: Vec<usize> = folder
        .packed_stream_indices
        .iter()
        .map(|&v| v as usize)
        .collect();
    let mut packed_at: std::collections::HashMap<usize, &[u8]> =
        std::collections::HashMap::with_capacity(psi.len());
    if psi.len() != packed_streams.len() {
        return Err(SevenZippyError::invalid_header(format!(
            "packed_stream_indices has {} entries for {} packed stream(s)",
            psi.len(),
            packed_streams.len()
        )));
    }
    for (k, &slot) in psi.iter().enumerate() {
        if slot >= total_in {
            return Err(SevenZippyError::invalid_header(format!(
                "packed stream {k} targets in stream {slot} outside folder ({total_in} in)"
            )));
        }
        if packed_at.insert(slot, packed_streams[k]).is_some() {
            return Err(SevenZippyError::invalid_header(format!(
                "packed stream {k} re-targets in stream {slot}"
            )));
        }
    }

    let bcj2_out_slot = coder_out_base[bcj2_idx];
    if bonded_out.get(bcj2_out_slot).copied().unwrap_or(true) {
        return Err(SevenZippyError::invalid_header(
            "BCJ2 coder's output is bonded away from the folder's final output",
        ));
    }
    let bcj2_unpack_size = folder.unpack_sizes[bcj2_out_slot];
    let bcj2_in_base = coder_in_base[bcj2_idx];

    // Resolve BCJ2's four input bytes: a bonded feeder (one single-in/out
    // coder decoding its own pack) or a packed slice.
    let mut decoded_streams: Vec<Vec<u8>> = Vec::with_capacity(4);
    for k in 0..4usize {
        let slot = bcj2_in_base + k;
        if slot >= total_in {
            return Err(SevenZippyError::invalid_header(format!(
                "BCJ2 input slot {slot} outside folder streams ({total_in} in)"
            )));
        }
        if let Some(out_slot) = in_src[slot] {
            let feeder = coder_of_out[out_slot];
            if feeder == usize::MAX || feeder == bcj2_idx {
                return Err(SevenZippyError::invalid_header(format!(
                    "BCJ2 input {k}: output slot {out_slot} has no feeder coder"
                )));
            }
            if folder.coders[feeder].num_in_streams != 1
                || folder.coders[feeder].num_out_streams != 1
            {
                return Err(SevenZippyError::invalid_header(format!(
                    "BCJ2 input {k}: feeder coder {feeder} is not single-in/single-out"
                )));
            }
            let feeder_pack = packed_at
                .get(&coder_in_base[feeder])
                .copied()
                .ok_or_else(|| {
                    SevenZippyError::invalid_header(format!(
                        "BCJ2 input {k}: feeder coder {feeder} has no packed input"
                    ))
                })?;
            decoded_streams.push(
                crate::pipeline::coder_for(&folder.coders[feeder])?
                    .decode(feeder_pack, folder.unpack_sizes[coder_out_base[feeder]])?,
            );
        } else {
            let slice = *packed_at.get(&slot).ok_or_else(|| {
                SevenZippyError::invalid_header(format!(
                    "BCJ2 input slot {slot} has neither a bond nor a packed stream"
                ))
            })?;
            decoded_streams.push(slice.to_vec());
        }
    }

    let _main = &decoded_streams[0];
    let _call = &decoded_streams[1];
    let _jump = &decoded_streams[2];
    let _ = &decoded_streams[3];
    jumpzippier::decode::decode_4streams(
        [
            decoded_streams[0].as_slice(),
            decoded_streams[1].as_slice(),
            decoded_streams[2].as_slice(),
            decoded_streams[3].as_slice(),
        ],
        bcj2_unpack_size,
    )
    .map_err(|e| SevenZippyError::Coder(Box::new(e)))
}
