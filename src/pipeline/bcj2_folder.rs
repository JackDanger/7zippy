//! BCJ2 folder graph decoder.
//!
//! One BCJ2 coder (`[0x03,0x03,0x01,0x1B]`, 4 in / 1 out) resolves four
//! input streams into the original byte stream. The reference also writes
//! EXOTIC shapes round-18 measured — a DOUBLED BCJ2 (BCJ2 feeding BCJ2, the
//! `7zz a -mf=BCJ2 -m0=BCJ2 -m1=LZMA:d=1m -m2=LZMA:d=1m -m3=LZMA:d=1m`
//! configs, 7 coders / 7 packs) — so the route resolves the folder's bond
//! graph recursively: every BCJ2 coder resolves its four inputs (bonded
//! feeder coders decode their own pack first; the rest take pack slices)
//! and the chain output is BCJ2's slot order [main, call, jump, rc]
//! (= the round-17 K3 slot semantics).
//!
//! Two measured layouts ride the same walk:
//!
//! ```text
//! our 2-coder shape (the bcj2_lzma.7z fixture):
//!   coder 0: LZMA (1 in, 1 out)
//!   coder 1: BCJ2 (4 in, 1 out), its slot fed by LZMA's output
//! 7zz's CLI topology (round-17 K3):
//!   coder 0..2: LZMA/LZMA/LZMA2 (1 in, 1 out)
//!   coder 3: BCJ2 (4 in, 1 out)?
//!   bonds: BCJ2's first 3 inputs fed by the three coder outputs, the
//!   last input = the raw range-coder slice.
//! the doubled-BCJ2 (round-18 B4): like the CLI topology with a second
//! BCJ2 BEHIND the first (BCJ2#1's output = BCJ2#2's main), 7 packs.
//! ```

use crate::container::{Folder, MethodId};
use crate::error::{SevenZippyError, SevenZippyResult};

/// Is this a BCJ2 folder the dedicated graph route can decode?
///
/// Returns `true` when the folder holds at least one BCJ2 coder
/// (`[0x03,0x03,0x01,0x1B]`, 4 in / 1 out) whose output is the folder's
/// final output stream. Every non-BCJ2 coder must be single-in/single-out.
pub fn is_bcj2_lzma_folder(folder: &Folder) -> bool {
    let bcj2_id = MethodId(vec![0x03, 0x03, 0x01, 0x1B]);
    let mut bcj2_count = 0usize;
    for c in folder.coders.iter() {
        if c.method_id == bcj2_id {
            if c.num_in_streams != 4 || c.num_out_streams != 1 {
                return false;
            }
            bcj2_count += 1;
        } else if c.num_in_streams != 1 || c.num_out_streams != 1 {
            return false;
        }
    }
    bcj2_count > 0
}

/// Decode a BCJ2 folder resolved through the folder's bond graph.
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
    let bcj2_id = MethodId(vec![0x03, 0x03, 0x01, 0x1B]);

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

    // The folder's final output: an output no bond consumes.
    let Some(final_out) = (0..total_out).find(|&o| !bonded_out[o]) else {
        return Err(SevenZippyError::invalid_header(
            "folder has no final output structure",
        ));
    };
    let Some(final_coder) = coder_of_out
        .get(final_out)
        .copied()
        .filter(|&c| c != usize::MAX)
    else {
        return Err(SevenZippyError::invalid_header(
            "folder's final output has no producing coder",
        ));
    };
    // The BCJ2 shape contract: the final output must come from a BCJ2 coder
    // (that is what this route exists for; a plain coder's output as the
    // final = the single/chain routes' domain).
    if folder.coders[final_coder].method_id != bcj2_id {
        return Err(SevenZippyError::not_yet_implemented(
            "BCJ2 pack graph with a non-BCJ2 final coder",
        ));
    }

    // The recursive root: every input slot resolves to a bonded feeder's
    // output (decoding that coder first, cache-memoized) or a packed slice.
    // The 7z folder graphs are tiny (a handful of coders); a depth cap
    // refuses pathological graphs cheaply.
    struct Graph<'a> {
        folder: &'a Folder,
        bcj2_id: MethodId,
        coder_of_out: &'a [usize],
        coder_out_base: &'a [usize],
        coder_in_base: &'a [usize],
        in_src: &'a [Option<usize>],
        packed_at: &'a std::collections::HashMap<usize, &'a [u8]>,
        cache: Vec<Option<Vec<u8>>>,
        depth_cap: usize,
    }

    impl<'a> Graph<'a> {
        #[allow(clippy::too_many_arguments)]
        fn resolve(&mut self, depth: usize, ci: usize) -> SevenZippyResult<Vec<u8>> {
            if depth > self.depth_cap {
                return Err(SevenZippyError::invalid_header(
                    "BCJ2 pack graph nests deeper than the walk resolves",
                ));
            }
            if let Some(hit) = &self.cache[ci] {
                return Ok(hit.clone());
            }
            let c = &self.folder.coders[ci];
            let out_size = *self
                .folder
                .unpack_sizes
                .get(self.coder_out_base[ci])
                .unwrap_or(&0);
            let out = if c.num_in_streams == 4
                && c.num_out_streams == 1
                && c.method_id == self.bcj2_id
            {
                // The BCJ2 coder's props blob carries the four branch start
                // offsets the 7z format allows (`1B` coder props, varints).
                // jumpzippier has no offset surface, so an empty blob (what
                // every 7zz CLI archive and our own writer emit, pinned by
                // the bcj2_lzma.7z fixture test) is the only shape this
                // reader can decode honestly: a non-empty tail is a clean,
                // shape-named rejection — never silently decoded wrong bytes.
                if !c.properties.is_empty() {
                    return Err(SevenZippyError::Coder(
                        format!(
                            "BCJ2 coder with non-empty properties blob ({} bytes of branch start offsets, unsupported)",
                            c.properties.len()
                        )
                        .into(),
                    ));
                }
                let in_base = self.coder_in_base[ci];
                let feeds = [0usize, 1, 2, 3].map(|k| {
                    let slot = in_base + k;
                    self.feed(depth, ci, slot)
                });
                let mut resolved: Vec<Vec<u8>> = Vec::with_capacity(4);
                for f in feeds {
                    resolved.push(f?);
                }
                jumpzippier::decode::decode_4streams(
                    [
                        resolved[0].as_slice(),
                        resolved[1].as_slice(),
                        resolved[2].as_slice(),
                        resolved[3].as_slice(),
                    ],
                    out_size,
                )
                .map_err(|e| SevenZippyError::Coder(Box::new(e)))?
            } else {
                // Every other coder in the graph is single-in/single-out
                // (the shape validator pinned it). The feeder is one slot.
                if c.num_in_streams != 1 || c.num_out_streams != 1 {
                    return Err(SevenZippyError::invalid_header(format!(
                        "multi-stream coder {ci} inside the BCJ2 pack graph"
                    )));
                }
                let input = self.feed(depth, ci, self.coder_in_base[ci])?;
                crate::pipeline::coder_for(c)?.decode(&input, out_size)?
            };
            self.cache[ci] = Some(out.clone());
            Ok(out)
        }

        fn feed(&mut self, depth: usize, ci: usize, slot: usize) -> SevenZippyResult<Vec<u8>> {
            if slot >= self.in_src.len() {
                return Err(SevenZippyError::invalid_header(format!(
                    "BCJ2 input slot {slot} outside folder streams"
                )));
            }
            match self.in_src[slot] {
                Some(out_slot) => {
                    let feeder = self.coder_of_out[out_slot];
                    if feeder == usize::MAX {
                        return Err(SevenZippyError::invalid_header(format!(
                            "coder {ci}'s input slot {slot} names output {out_slot} with no producing coder"
                        )));
                    }
                    self.resolve(depth + 1, feeder)
                }
                None => {
                    let slice = *self.packed_at.get(&slot).ok_or_else(|| {
                        SevenZippyError::invalid_header(format!(
                            "in stream {slot} has neither a bond nor a packed stream"
                        ))
                    })?;
                    Ok(slice.to_vec())
                }
            }
        }
    }

    let final_size = *folder
        .unpack_sizes
        .get(coder_out_base[final_coder])
        .unwrap_or(&0);
    let mut graph = Graph {
        folder,
        bcj2_id: bcj2_id.clone(),
        coder_of_out: &coder_of_out,
        coder_out_base: &coder_out_base,
        coder_in_base: &coder_in_base,
        in_src: &in_src,
        packed_at: &packed_at,
        cache: vec![None; folder.coders.len()],
        depth_cap: 16,
    };
    let out = graph.resolve(0, final_coder)?;
    if out.len() as u64 != final_size {
        return Err(SevenZippyError::Coder(
            format!(
                "corrupt BCJ2 folder stream: decoded output is {} bytes, the folder declares {final_size}",
                out.len()
            )
            .into(),
        ));
    }
    Ok(out)
}
