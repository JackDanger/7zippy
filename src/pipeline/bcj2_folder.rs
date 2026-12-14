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
use crate::pipeline::Coder;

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

/// Decode a BCJ2 folder resolved through the folder's bond graph, carrying
/// the mixer's partial output on the error face (the round-19 R8 fix: a
/// failing `x` delivers the bytes the mixer produced before it refused —
/// 7zz's failing run leaves the member's file cut at the same length).
/// `packed_streams` carries the folder's pack slices in pack order; the
/// `folder.packed_stream_indices` list assigns them to input slots (the
/// k-th declared slot consumes the k-th pack — the same convention the
/// generic bond-graph walk in [`crate::pipeline`] runs).
///
/// # Errors
///
/// Returns `NotYetImplemented` when the folder is not a BCJ2 topology, and
/// `invalid_header` for graphs the walk cannot resolve honestly; decode
/// errors from the LZMA/LZMA2 branch decoders and the mixer propagate. The
/// second element of the pair holds the partial output on the error face
/// (the mixer bytes the pre-fix `decode_4streams` discarded) — empty on
/// success. `password` decrypts the pack-level 7zAES ciphers 7zz adds at
/// `-mf=BCJ2 -p` (round-20, the pristine AES+BCJ2 lane); `None` is the plain
/// decode (an AES-carrying folder without a password refuses inline).
#[cfg(feature = "bcj2")]
pub fn decode_bcj2_folder_with_prefix(
    folder: &Folder,
    packed_streams: &[&[u8]],
    password: Option<&str>,
) -> (SevenZippyResult<Vec<u8>>, Vec<u8>) {
    if !is_bcj2_lzma_folder(folder) {
        return (
            Err(SevenZippyError::not_yet_implemented(
                "BCJ2 folder with non-LZMA inner coder",
            )),
            Vec::new(),
        );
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
            return (
                Err(SevenZippyError::invalid_header(format!(
                    "bond ({i},{o}) outside folder streams({total_in} in, {total_out} out)"
                ))),
                Vec::new(),
            );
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
        return (
            Err(SevenZippyError::invalid_header(format!(
                "packed_stream_indices has {} entries for {} packed stream(s)",
                psi.len(),
                packed_streams.len()
            ))),
            Vec::new(),
        );
    }
    for (k, &slot) in psi.iter().enumerate() {
        if slot >= total_in {
            return (
                Err(SevenZippyError::invalid_header(format!(
                    "packed stream {k} targets in stream {slot} outside folder ({total_in} in)"
                ))),
                Vec::new(),
            );
        }
        if packed_at.insert(slot, packed_streams[k]).is_some() {
            return (
                Err(SevenZippyError::invalid_header(format!(
                    "packed stream {k} re-targets in stream {slot}"
                ))),
                Vec::new(),
            );
        }
    }

    // The folder's final output: an output no bond consumes.
    let Some(final_out) = (0..total_out).find(|&o| !bonded_out[o]) else {
        return (
            Err(SevenZippyError::invalid_header(
                "folder has no final output structure",
            )),
            Vec::new(),
        );
    };
    let Some(final_coder) = coder_of_out
        .get(final_out)
        .copied()
        .filter(|&c| c != usize::MAX)
    else {
        return (
            Err(SevenZippyError::invalid_header(
                "folder's final output has no producing coder",
            )),
            Vec::new(),
        );
    };
    // The BCJ2 shape contract: the final output must come from a BCJ2 coder
    // (that is what this route exists for; a plain coder's output as the
    // final = the single/chain routes' domain).
    if folder.coders[final_coder].method_id != bcj2_id {
        return (
            Err(SevenZippyError::not_yet_implemented(
                "BCJ2 pack graph with a non-BCJ2 final coder",
            )),
            Vec::new(),
        );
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
        /// The mixer's partial output on the error face (the round-19 R8
        /// fix): bytes decode_4streams used to discard with the error;
        /// `with_prefix` hands them to the extract slice's span fan, which
        /// 7zz delivers as the member's cut-short file.
        partial: std::cell::RefCell<Vec<u8>>,
        /// The first branch-stage refusal on the salvage path (round-22
        /// B3): 7zz streams the branch LZ stages and the mixer in one pass,
        /// so a corrupt pack still delivers partial members before the
        /// Data Error — the first failing LZ stage's error is the face.
        /// `None` keeps the pre-B3 error order.
        stage_err: std::cell::RefCell<Option<SevenZippyError>>,
        /// The password run's key material holder (round-20, the pristine
        /// AES+BCJ2 lane): an AES-carrying BCJ2 folder — 7zz writes four
        /// pack-level 7zAES ciphers at `-mf=BCJ2 -p` — resolves the same
        /// bond graph with the decrypt stages swapped in at each cipher's
        /// coder. `None` keeps the plain decode.
        #[cfg(feature = "aes")]
        password: Option<&'a str>,
    }

    impl<'a> Graph<'a> {
        /// The BCJ2 mixer pass (the round-19 R8 face + the round-22 B3
        /// stage salvage): the mixer's read-to-end leaves every byte it
        /// laid down before a backend refusal in `mixed`; the Graph stashes
        /// the prefix so the route can fan it into the member spans on the
        /// error face (7zz delivers the same prefix — its failing `x` cuts
        /// the member's file at the pre-refusal length). A staged feeder's
        /// refusal wins the error face over the mixer's own (7zz's face =
        /// the failing branch stage's Data Error).
        fn run_mixer(&self, resolved: &[Vec<u8>], out_size: u64) -> Vec<u8> {
            let readers: Vec<std::io::Cursor<&[u8]>> = resolved
                .iter()
                .map(|b| std::io::Cursor::new(b.as_slice()))
                .collect();
            let mut reader = lzma_rust2_26::filter::bcj2::Bcj2Reader::new(readers, out_size);
            let mut mixed = Vec::with_capacity(out_size as usize);
            let read_err = std::io::Read::read_to_end(&mut reader, &mut mixed)
                .err()
                .map(|e| {
                    SevenZippyError::Coder(Box::new(jumpzippier::error::JumpzippierError::backend(
                        e,
                    )))
                });
            // The round-22 N2 class: a clean output cut with an unconsumed
            // sub-stream tail (the last-byte flips at the rc/jump packs) =
            // 7zz's Data Error — the reader's own end flag refuses when the
            // four streams have not exactly ended.
            let mix_err = match read_err {
                Some(e) => Some(e),
                None if mixed.len() as u64 == out_size => reader.finish().err().map(|e| {
                    SevenZippyError::Coder(Box::new(jumpzippier::error::JumpzippierError::backend(
                        e,
                    )))
                }),
                None => None,
            };
            self.partial.borrow_mut().extend_from_slice(&mixed);
            if let Some(e) = mix_err {
                if self.stage_err.borrow().is_none() {
                    *self.stage_err.borrow_mut() = Some(e);
                }
            }
            mixed
        }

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
                // The BCJ2 coder's props blob nominally carries four branch
                // start offsets (`1B` coder props, varints), but the r19
                // mixer sweep measured both 7zz builds refusing EVERY
                // non-empty record at the Unsupported Method class
                // (/tmp/e19/table.out b2_* rows) — so the band's rule is
                // the absent/empty face only, raised in 7zz's class.
                if !c.properties.is_empty() {
                    return Err(SevenZippyError::unsupported_method(c.method_id.0.clone()));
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
                self.run_mixer(&resolved, out_size)
            } else {
                // Every other coder in the graph is single-in/single-out
                // (the shape validator pinned it). The feeder is one slot.
                if c.num_in_streams != 1 || c.num_out_streams != 1 {
                    return Err(SevenZippyError::invalid_header(format!(
                        "multi-stream coder {ci} inside the BCJ2 pack graph"
                    )));
                }
                let input = self.feed(depth, ci, self.coder_in_base[ci])?;
                // The 7zAES cipher head (round-20, the pristine AES+BCJ2
                // lane): with a password the four pack-level ciphers
                // decrypt their pack slices inside the bond graph —
                // 7zz's own face; without one (or without the aes
                // feature) the missing-coder flow is pre-banded
                // upstream (the decode_folder gate).
                #[cfg(feature = "aes")]
                let decoder: Box<dyn Coder> = if crate::pipeline::aes_folder::is_aes_coder(c) {
                    match self.password {
                        Some(pw) => {
                            Box::new(crate::pipeline::aes_folder::AesDecryptCoder::new(c, pw))
                        }
                        None => {
                            return Err(SevenZippyError::encrypted_content(
                                        "archive is AES-encrypted; use extract_with_password() and supply a password",
                                    ));
                        }
                    }
                } else {
                    crate::pipeline::coder_for(c)?
                };
                #[cfg(not(feature = "aes"))]
                let decoder = crate::pipeline::coder_for(c)?;
                // The round-22 B3 stage salvage: 7zz streams the branch LZ
                // stages and the BCJ2 mixer in one pass — a corrupt branch
                // pack delivers the stage's decoded prefix into the mixer
                // (partial members) and the stage's Data Error refuses the
                // run. A whole-buffer refusal here dropped the prefix (the
                // b1c flip band: 816 rows where ours delivered nothing).
                // Only the LZ stages salvage (the other ids' refusals =
                // the r17 unknown-ID / props classes: 7zz delivers none);
                // an AES cipher stage keeps the password-flow face.
                if c.method_id == crate::container::MethodId::lzma2()
                    || c.method_id == crate::container::MethodId::lzma()
                {
                    match decoder.decode(&input, out_size) {
                        Ok(out) => out,
                        Err(e) => {
                            let partial = salvage_stage_prefix(c, &input, out_size);
                            if self.stage_err.borrow().is_none() {
                                *self.stage_err.borrow_mut() = Some(e);
                            }
                            partial
                        }
                    }
                } else {
                    decoder.decode(&input, out_size)?
                }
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
        partial: std::cell::RefCell::new(Vec::new()),
        stage_err: std::cell::RefCell::new(None),
        #[cfg(feature = "aes")]
        password,
    };
    let out = match graph.resolve(0, final_coder) {
        Ok(o) => o,
        Err(e) => {
            let prefix = std::mem::take(&mut *graph.partial.borrow_mut());
            let e = graph.stage_err.borrow_mut().take().unwrap_or(e);
            return (Err(e), prefix);
        }
    };
    if out.len() as u64 != final_size {
        // The short-decode face: the produced (short) stream rides the
        // partial stash and the run refuses — the extract slice fans it
        // and cuts each member's file at the delivered end.
        let prefix = out.clone();
        let e = graph.stage_err.borrow_mut().take().unwrap_or_else(|| {
            SevenZippyError::Coder(
                format!(
                    "corrupt BCJ2 folder stream: decoded output is {} bytes, the folder declares {final_size}",
                    out.len()
                )
                .into(),
            )
        });
        return (Err(e), prefix);
    }
    // The B3 success face: a branch stage refused after delivering the
    // full declared bytes (the rc end-state corruption class) — the
    // members are complete but the run still refuses, like 7zz's
    // Data Error with the file set on disk.
    if let Some(e) = graph.stage_err.borrow_mut().take() {
        return (Err(e), out);
    }
    (Ok(out), Vec::new())
}

/// The branch-stage prefix salvage (round-22 B3): stream the LZ stage's
/// fragments into a buffer, keeping whatever decoded before the mid-stream
/// refusal (7zz's streaming stage does the same into its mixer feed).
#[cfg(feature = "bcj2")]
fn salvage_stage_prefix(c: &crate::container::Coder, input: &[u8], out_size: u64) -> Vec<u8> {
    let mut stage: Vec<u8> = Vec::new();
    {
        let mut sink = |pos: u64, frag: &[u8]| {
            let _ = pos;
            stage.extend_from_slice(frag);
            Ok::<(), SevenZippyError>(())
        };
        if c.method_id == crate::container::MethodId::lzma2() {
            let props = c.properties.first().copied().unwrap_or(0);
            let _ = crate::pipeline::lzma2::decode_lzma2_fragments_metered(
                input, props, out_size, out_size, &mut sink,
            );
        } else if c.method_id == crate::container::MethodId::lzma() {
            let _ = crate::pipeline::lzma::decode_lzma1_fragments(
                input,
                &c.properties,
                out_size,
                &mut sink,
            );
        }
    }
    stage
}

/// The public folder shape: decode a BCJ2 folder to its packed-stream
/// bytes, the pre-round-19 signature (errors only, no partial out).
#[cfg(feature = "bcj2")]
pub fn decode_bcj2_folder(folder: &Folder, packed_streams: &[&[u8]]) -> SevenZippyResult<Vec<u8>> {
    decode_bcj2_folder_with_prefix(folder, packed_streams, None).0
}
