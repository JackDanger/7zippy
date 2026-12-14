//! Coder pipeline dispatch: given a `Folder` and packed bytes, produce unpacked bytes.
//!
//! The `pipeline` module is the bridge between the container parser (`container::`)
//! and the codec implementations (in-tree Copy + sibling crates). `dispatch.rs` is
//! the single place where each codec plugs in.

#[cfg(feature = "aes")]
pub mod aes_folder;
#[cfg(feature = "bcj")]
pub mod bcj;
#[cfg(feature = "bcj2")]
pub mod bcj2_folder;
#[cfg(feature = "bzip2")]
pub mod bzip2;
#[cfg(all(feature = "lzma2", any(feature = "bcj", feature = "delta")))]
pub mod chain;
mod coder_trait;
mod copy;
#[cfg(feature = "deflate")]
pub mod deflate;
#[cfg(feature = "deflate64")]
pub mod deflate64;
#[cfg(feature = "delta")]
pub mod delta;
mod dispatch;
#[cfg(feature = "lzma")]
pub mod lzma;
#[cfg(feature = "lzma2")]
pub mod lzma2;
#[cfg(feature = "ppmd")]
pub mod ppmd;
mod swap;

pub use coder_trait::Coder;
pub use copy::CopyCoder;
pub use dispatch::{coder_for, coder_for_method, dispatch_props_are_foreign};
pub use swap::SwapCoder;

use crate::container::crc::crc32;
use crate::container::{Coder as CoderMeta, Folder, MethodId};
use crate::error::{SevenZippyError, SevenZippyResult};

/// Test-only tap counting folder decodes (see the decode-count tests in
/// src/read.rs). Compiled nowhere outside `cargo test`.
#[cfg(test)]
pub(crate) mod decode_tap {
    use std::cell::Cell;
    use std::sync::atomic::{AtomicUsize, Ordering};
    static FOLDER_DECODES: AtomicUsize = AtomicUsize::new(0);
    // Window exclusivity: tests that assert the tap must not run their
    // reset+assert regions concurrently (cargo's default parallel runner —
    // the x86_64 runner hit the zero-info count race once).
    static WINDOW: std::sync::Mutex<()> = std::sync::Mutex::new(());

    // Counting membership rides the thread: opening a window marks THIS
    // thread, and the batch decode's spawned workers adopt their parent's
    // mark (read.rs::extract_all_parallel worker spawn). A decode whose
    // thread never joined a window (the rest of the suite running in
    // parallel) is a no-op in bump — their decode traffic can never
    // pollute an open window's count, and with no window anywhere the
    // counter stays 0 (nothing asserts it).
    thread_local! {
        static IN_WINDOW: Cell<bool> = const { Cell::new(false) };
    }

    /// True when the calling thread's decodes belong to an open window.
    /// The batch decode survey reads it before spawning workers so they
    /// adopt the same membership (see read.rs's parallel route).
    pub fn in_window() -> bool {
        IN_WINDOW.with(Cell::get)
    }

    /// Batch workers adopt the spawning thread's window state.
    pub fn worker_adopts_parent_in_window(parent_in_window: bool) {
        IN_WINDOW.with(|cell| cell.set(parent_in_window));
    }

    pub fn scoped<T>(f: impl FnOnce() -> T) -> T {
        let _guard = WINDOW
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        FOLDER_DECODES.store(0, Ordering::Relaxed);
        // Nested windows on one thread restore the outer state, not unset
        // (there are no nested callers today; the restore is for safety).
        // The restore has to survive an unwind — a panicking assertion
        // inside the window must not leave this thread counting (or leave
        // the mutex poisoned for the window tests that follow it).
        struct WindowFlagGuard(bool);
        impl Drop for WindowFlagGuard {
            fn drop(&mut self) {
                IN_WINDOW.with(|cell| cell.set(self.0));
            }
        }
        let was = IN_WINDOW.with(Cell::get);
        IN_WINDOW.with(|cell| cell.set(true));
        let _flag_guard = WindowFlagGuard(was);
        let out = f();
        drop(_flag_guard);
        out
    }

    pub(crate) fn bump() {
        if IN_WINDOW.with(Cell::get) {
            FOLDER_DECODES.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Count the tap inside an already-open window.
    pub fn count_scoped() -> usize {
        FOLDER_DECODES.load(Ordering::Relaxed)
    }
}

/// Decode one folder's packed bytes through its coder pipeline, producing
/// the final unpacked stream.
///
/// `packed_streams` contains the packed byte slices for this folder, one per
/// unbound input stream (as determined by `folder.packed_stream_indices`).
/// For single-coder folders, exactly one slice is expected. For BCJ2 folders,
/// exactly four slices are expected.
///
/// For AES-encrypted folders, use [`decode_folder_with_password`] instead;
/// this function returns `SevenZippyError::EncryptedContent` for such folders.
pub fn decode_folder(folder: &Folder, packed_streams: &[&[u8]]) -> SevenZippyResult<Vec<u8>> {
    // ── AES-encrypted folder ─────────────────────────────────────────────────
    #[cfg(feature = "aes")]
    if aes_folder::has_aes_coder(folder) {
        // An AES coder's props blob must build a decoder. 7zz classes a
        // forged AES id (an LZMA-family blob rides in) `Unsupported Method`
        // at decode: the blob's props eat past the 7zAes band (numCycles >
        // 24 = their E_NOTIMPL; a short/oversized salt-iv tail refuses the
        // same way), so the folder-level refusal carries that class before
        // anything else (round-17 K1's forged-AES rows). Real AES shapes
        // stay on the EncryptedContent refusal (the no-password standing
        // class; with a password the decrypt stage checks the same band).
        // The arm-table rule (round-19, mirrored with dispatch's
        // props-shape band): a b0 with no salt/iv flags is valid at length
        // exactly 1 (the decrypt face rides — the wrong-password/CRC flow,
        // NOT the Unsupported class); a blob that does not EXACTLY match
        // the b0-declared salt+iv extents, or cycles > 24, is the
        // malformed-record face and refuses at 7zz's Unsupported Method
        // class. The exact match was verified row-for-row in the r19
        // props table (/tmp/e19/table.out, 7zz 23.01 + 25.01).
        for c in folder.coders.iter().filter(|c| aes_folder::is_aes_coder(c)) {
            let blob = &c.properties;
            let Some(b0) = blob.first().copied() else {
                // Absent blob: 7zz rides the password-flow class too.
                continue;
            };
            let salt_flag = (b0 >> 7) & 1 == 1;
            let iv_flag = (b0 >> 6) & 1 == 1;
            let malformed = if !salt_flag && !iv_flag {
                blob.len() != 1
            } else {
                match blob.get(1).copied() {
                    None => true,
                    Some(b1) => {
                        let salt_size = if salt_flag {
                            ((b1 >> 4) & 0x0f) as usize + 1
                        } else {
                            0
                        };
                        let iv_size = if iv_flag { (b1 & 0x0f) as usize + 1 } else { 0 };
                        blob.len() != 2 + salt_size.min(16) + iv_size.min(16)
                            || salt_size > 16
                            || iv_size > 16
                    }
                }
            };
            if malformed {
                return Err(SevenZippyError::unsupported_method(c.method_id.0.clone()));
            }
        }
        return Err(SevenZippyError::encrypted_content(
            "archive is AES-encrypted; use extract_with_password() and supply a password",
        ));
    }

    #[cfg(test)]
    decode_tap::bump();
    // ── BCJ2 multi-coder folder ──────────────────────────────────────────────
    #[cfg(feature = "bcj2")]
    if bcj2_folder::is_bcj2_lzma_folder(folder) {
        return bcj2_folder::decode_bcj2_folder(folder, packed_streams);
    }

    // ── Single-coder folder (all other codecs) ───────────────────────────────
    if folder.coders.len() == 1 && folder.bonds.is_empty() {
        let packed = packed_streams.first().copied().unwrap_or(&[]);
        let coder_meta = &folder.coders[0];
        let coder = coder_for(coder_meta)?;
        let unpack_size = folder
            .unpack_sizes
            .first()
            .copied()
            .unwrap_or(packed.len() as u64);
        return coder.decode(packed, unpack_size);
    }

    // ── Multi-coder chain (e.g. BCJ → LZMA2, Delta → LZMA2) ─────────────────
    decode_chain(folder, packed_streams)
}

/// Decode a multi-coder folder by walking the bond graph from its final
/// output stream.
///
/// A 7z folder is a small dataflow graph: every coder input is either one of
/// the folder's packed streams (an unbound in-stream) or another coder's
/// output, via a bond. We number in/out streams globally in coder order, find
/// the output stream that feeds no bond, and materialize coder outputs from
/// the packed bytes in dependency order.
///
/// The AES-encrypted variant routes through this walk too — see
/// [`decode_chain_with_password`]; [`decode_folder_with_password`] supplies
/// the password. Only single-input single-output coders are supported inside
/// chains; the four-input BCJ2 case is handled by its dedicated path before
/// this runs.
fn decode_chain(folder: &Folder, packed_streams: &[&[u8]]) -> SevenZippyResult<Vec<u8>> {
    decode_chain_with_password(folder, packed_streams, None)
}

/// [`decode_chain`] with an optional archive password. When one is supplied,
/// every AES coder in the graph swaps in [`aes_folder::AesDecryptCoder`] (the
/// password-carrying decrypt stage; [`dispatch::coder_for`] has no AES entry)
/// instead of erroring, so an AES-outer folder decodes as the graph it
/// already is: decrypt, then the folder's inner chain — e.g. the BCJ→LZMA2
/// shape 7zz auto-inserts at `-mx≥5` — rides the same generic walk as an
/// unencrypted chain.
fn decode_chain_with_password(
    folder: &Folder,
    packed_streams: &[&[u8]],
    password: Option<&str>,
) -> SevenZippyResult<Vec<u8>> {
    // The password-carrying decrypt stage only exists with the aes feature;
    // without it no AES folder can reach this walk (decode_folder errors
    // first), so the argument stays unused there.
    #[cfg(not(feature = "aes"))]
    let _ = password;

    // Global in/out stream numbering (coder order).
    let mut out_cursor = 0usize;
    let mut in_cursor = 0usize;
    let mut coder_out_base = Vec::with_capacity(folder.coders.len());
    let mut coder_in_base = Vec::with_capacity(folder.coders.len());
    for c in &folder.coders {
        coder_out_base.push(out_cursor);
        out_cursor += c.num_out_streams as usize;
        coder_in_base.push(in_cursor);
        in_cursor += c.num_in_streams as usize;
    }
    let total_out = out_cursor;
    let total_in = in_cursor;

    if folder.unpack_sizes.len() != total_out {
        return Err(SevenZippyError::invalid_header(format!(
            "folder unpack sizes ({}) do not match coder outputs ({total_out})",
            folder.unpack_sizes.len()
        )));
    }

    // Map every input slot to its source: a bonded output (Some(out)) or a
    // packed stream (None).
    let mut bonded_out = vec![false; total_out];
    let mut in_src: Vec<Option<usize>> = vec![None; total_in];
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

    // Packed streams feed the remaining in slots via packed_stream_indices.
    // Per spec the indices are omitted when the folder has one packed stream,
    // which then implicitly feeds in slot 0.
    let psi: Vec<usize> = if folder.packed_stream_indices.is_empty() {
        if packed_streams.len() != 1 {
            return Err(SevenZippyError::invalid_header(format!(
                "a folder with implicit packed stream indices must have exactly 1 packed stream, got {}",
                packed_streams.len()
            )));
        }
        vec![0]
    } else {
        folder
            .packed_stream_indices
            .iter()
            .map(|&v| v as usize)
            .collect()
    };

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
        packed_at.insert(slot, packed_streams[k]);
    }

    // Every slot that is neither bonded nor fed by a packed stream is broken.
    for (slot, source) in in_src.iter().enumerate() {
        if source.is_none() && !packed_at.contains_key(&slot) {
            return Err(SevenZippyError::invalid_header(format!(
                "in stream {slot} has neither a bond nor a packed stream"
            )));
        }
    }
    let unbound = in_src.iter().filter(|s| s.is_none()).count();
    if unbound != packed_streams.len() {
        return Err(SevenZippyError::invalid_header(format!(
            "{unbound} unbound in stream(s) but {} packed stream(s)",
            packed_streams.len()
        )));
    }

    // Final output = an output slot no bond consumes; sizes are per output.
    let final_out = (0..total_out)
        .find(|&o| !bonded_out[o])
        .ok_or_else(|| SevenZippyError::invalid_header("folder has no final output structure"))?;
    let final_size = folder.unpack_sizes[final_out] as usize;

    // Which coder produces each output slot (outputs are numbered in order).
    let mut coder_of_out = vec![usize::MAX; total_out];
    for (ci, &base) in coder_out_base.iter().enumerate() {
        let count = folder.coders[ci].num_out_streams as usize;
        coder_of_out
            .iter_mut()
            .enumerate()
            .skip(base)
            .take(count)
            .for_each(|(o, slot)| {
                let _ = o;
                *slot = ci;
            });
    }

    // The walk resolves exactly one input slot per coder (the first of its
    // in-streams), so a multi-stream coder inside the graph would decode
    // silently-wrong data: keep the single-in/single-out invariant explicit.
    // BCJ2's four-pack shape is handled by its dedicated route before this
    // runs (a BCJ2 folder strapped under AES lands here and is refused).
    for (ci, c) in folder.coders.iter().enumerate() {
        if c.num_in_streams != 1 || c.num_out_streams != 1 {
            return Err(SevenZippyError::invalid_header(format!(
                "multi-stream coder {ci} inside a general bond-graph chain"
            )));
        }
    }

    // One decode box per coder (props pre-attached, e.g. filter settings);
    // AES coders take the password-carrying decrypt stage when one rides in.
    let boxes: Vec<Box<dyn Coder>> = folder
        .coders
        .iter()
        .map(|meta| {
            #[cfg(feature = "aes")]
            if let Some(pw) = password {
                if aes_folder::is_aes_coder(meta) {
                    return Ok(
                        Box::new(aes_folder::AesDecryptCoder::new(meta, pw)) as Box<dyn Coder>
                    );
                }
            }
            coder_for(meta)
        })
        .collect::<SevenZippyResult<Vec<_>>>()?;

    // Sole-consumer hops (the bond-graph path's every stream feeding exactly
    // one coder input) move their buffer instead of cloning it: the clone was
    // a full-stream copy per hop, measured ~2-3% of a chain lane's decode
    // wall (jumpzippy F50). Multi-consumer graphs keep the clone path — a
    // taken buffer would be gone when the next consumer reads it.
    let mut consumers = vec![0u32; total_out];
    for src in in_src.iter().flatten() {
        consumers[*src] += 1;
    }
    let sole_consumer: Vec<bool> = consumers.iter().map(|&c| c == 1).collect();

    let mut ctx = ChainCtx {
        coder_in_base: &coder_in_base,
        coder_out_base: &coder_out_base,
        coder_of_out: &coder_of_out,
        in_src: &in_src,
        packed_at: &packed_at,
        in_flight: vec![false; folder.coders.len()],
        sole_consumer: &sole_consumer,
    };

    let mut cache: Vec<Option<Vec<u8>>> = vec![None; total_out];
    let final_coder = coder_of_out[final_out];
    eval_coder(final_coder, folder, &boxes, &mut ctx, &mut cache)?;
    let bytes = cache[final_out].take().ok_or_else(|| {
        SevenZippyError::not_yet_implemented("multi-coder folder pipeline (final stream missing)")
    })?;

    if bytes.len() != final_size {
        return Err(SevenZippyError::invalid_header(format!(
            "final stream is {} bytes, header says {final_size}",
            bytes.len()
        )));
    }
    Ok(bytes)
}

/// Carries the bond-graph state across the recursive chain decode.
struct ChainCtx<'a, 'p> {
    coder_in_base: &'a [usize],
    coder_out_base: &'a [usize],
    coder_of_out: &'a [usize],
    in_src: &'a [Option<usize>],
    packed_at: &'a std::collections::HashMap<usize, &'p [u8]>,
    in_flight: Vec<bool>,
    /// `true` per output stream that exactly one bonded input consumes —
    /// take those buffers instead of cloning them.
    sole_consumer: &'a [bool],
}

/// Decode the coder that produces output `coder_idx`, depth-first: its
/// input is either a packed stream or an upstream decoded output.
#[allow(clippy::too_many_arguments)]
fn eval_coder<'a, 'p>(
    coder_idx: usize,
    folder: &'a Folder,
    boxes: &[Box<dyn Coder>],
    ctx: &mut ChainCtx<'a, 'p>,
    cache: &mut [Option<Vec<u8>>],
) -> SevenZippyResult<()> {
    if ctx.in_flight[coder_idx] {
        return Err(SevenZippyError::invalid_header("cycle in coder bond graph"));
    }
    ctx.in_flight[coder_idx] = true;

    let in_slot = ctx.coder_in_base[coder_idx];
    let out_slot = ctx.coder_out_base[coder_idx];
    let expected = folder.unpack_sizes[out_slot];
    let bytes: Vec<u8> = match ctx.in_src[in_slot] {
        // A packed stream rides the container's own slice — the coder's
        // `decode_slice` borrows it, with no owned-Vec hop in between (the
        // folded-in `to_vec` was a full compressed-stream copy per folder;
        // its input size is not the coder's output size, so nothing could
        // reuse the buffer anyway).
        None => boxes[coder_idx].decode_slice(
            ctx.packed_at.get(&in_slot).copied().ok_or_else(|| {
                SevenZippyError::invalid_header(format!("in stream {in_slot} has no packed bytes"))
            })?,
            expected,
        )?,
        Some(dep_out) => {
            if dep_out >= cache.len() {
                return Err(SevenZippyError::invalid_header(format!(
                    "bond targets output stream {dep_out} outside folder"
                )));
            }
            if cache[dep_out].is_none() {
                let dep_coder = ctx.coder_of_out[dep_out];
                eval_coder(dep_coder, folder, boxes, ctx, cache)?;
            }
            // Sole-consumer hops move the buffer; multi-consumer graphs
            // clone (a taken buffer would break the next consumer — and
            // it re-evaluates the producer cleanly if code paths ever
            // change to take on a shared stream).
            let input: Vec<u8> = if ctx.sole_consumer[dep_out] {
                cache[dep_out]
                    .take()
                    .ok_or_else(|| SevenZippyError::invalid_header("unresolved stream"))?
            } else {
                cache[dep_out]
                    .clone()
                    .ok_or_else(|| SevenZippyError::invalid_header("unresolved stream"))?
            };
            // `input` is owned here (taken or cloned above), so in-place coders
            // reuse it as their output.
            boxes[coder_idx].decode_owned(input, expected)?
        }
    };
    if bytes.len() as u64 != expected {
        return Err(SevenZippyError::invalid_header(format!(
            "coder {coder_idx} produced {} bytes, header says {expected}",
            bytes.len()
        )));
    }
    cache[out_slot] = Some(bytes);
    ctx.in_flight[coder_idx] = false;
    Ok(())
}

/// Decode an AES-encrypted folder using the supplied password.
///
/// The AES coder rides the generic bond-graph walk (`decode_chain`) with
/// the decrypt stage swapped in (`aes_folder::AesDecryptCoder`): the
/// decryption output is one of the folder's input streams for the remaining
/// coder graph, so after decrypt the post-AES graph — 7zz's `-mx≥5` chainer
/// wraps a BCJ→LZMA2 chain under AES on winexe-like members, the bare
/// LZMA2 pair elsewhere — decodes like any unencrypted chain.
///
/// For non-AES folders, delegates to [`decode_folder`].
#[cfg(feature = "aes")]
pub fn decode_folder_with_password(
    folder: &Folder,
    packed_streams: &[&[u8]],
    password: &str,
) -> SevenZippyResult<Vec<u8>> {
    if aes_folder::has_aes_coder(folder) {
        #[cfg(test)]
        decode_tap::bump();
        decode_chain_with_password(folder, packed_streams, Some(password))
    } else {
        decode_folder(folder, packed_streams)
    }
}

/// Encode a single byte slice into a single-coder folder using `coder`.
///
/// Returns `(packed_bytes, folder_metadata)`.
pub fn encode_single_coder_folder(
    coder: &dyn Coder,
    unpacked: &[u8],
) -> SevenZippyResult<(Vec<u8>, Folder)> {
    let packed = coder.encode(unpacked)?;
    let folder = Folder {
        coders: vec![CoderMeta {
            method_id: coder.method_id(),
            num_in_streams: 1,
            num_out_streams: 1,
            properties: coder.properties(),
        }],
        bonds: vec![],
        packed_stream_indices: vec![0],
        unpack_sizes: vec![unpacked.len() as u64],
        unpack_crc: Some(crc32(unpacked)),
    };
    Ok((packed, folder))
}

/// Encode several files through the coder's batched route when it has one
/// ([`Coder::encode_all`]): one packed stream + one single-coder folder per
/// input, in input order, byte-identical to [`encode_single_coder_folder`]
/// per file. `None` when the coder has no batched route — the caller's
/// per-file fan-out stays the production path there.
type PackedFolder = (Vec<u8>, Folder);

pub fn encode_single_coder_folders_batched(
    coder: &dyn Coder,
    unpacked: &[&[u8]],
) -> Option<SevenZippyResult<Vec<PackedFolder>>> {
    let batched = coder.encode_all(unpacked)?;
    Some(batched.map(|packed_streams| {
        packed_streams
            .into_iter()
            .zip(unpacked.iter())
            .map(|(packed, content)| {
                let folder = Folder {
                    coders: vec![CoderMeta {
                        method_id: coder.method_id(),
                        num_in_streams: 1,
                        num_out_streams: 1,
                        properties: coder.properties(),
                    }],
                    bonds: vec![],
                    packed_stream_indices: vec![0],
                    unpack_sizes: vec![content.len() as u64],
                    unpack_crc: Some(crc32(content)),
                };
                (packed, folder)
            })
            .collect()
    }))
}

/// Convenience: encode using the in-tree Copy coder.
pub fn encode_copy_folder(unpacked: &[u8]) -> SevenZippyResult<(Vec<u8>, Folder)> {
    encode_single_coder_folder(&CopyCoder, unpacked)
}

/// Return the method ID for the Copy coder.
pub fn copy_method_id() -> MethodId {
    MethodId::copy()
}

/// Encode plaintext into an AES+LZMA2 two-coder folder.
///
/// Pipeline (innermost → outermost):
/// 1. LZMA2 compresses the plaintext.
/// 2. AES-256-CBC encrypts the compressed bytes.
///
/// The returned `Folder` has:
/// - 2 coders: AES (index 0, outer) then LZMA2 (index 1, inner).
/// - 1 bond: `Bond { in_index: 1, out_index: 0 }` — AES output feeds LZMA2 input.
/// - `unpack_sizes`: `[lzma2_compressed_size, plaintext_size]`.
/// - `packed_stream_indices`: `[0]` (implicit single packed stream).
///
/// This matches the folder topology emitted by `7zz` for AES-encrypted archives.
///
/// # Errors
///
/// Returns `NotYetImplemented` if either the `aes` or `lzma2` feature is not enabled.
/// Propagates LZMA2 compression and AES encryption errors.
#[cfg(feature = "aes")]
pub fn encode_aes_lzma2_folder(
    plaintext: &[u8],
    password: &str,
) -> SevenZippyResult<(Vec<u8>, Folder)> {
    #[cfg(feature = "lzma2")]
    {
        use crate::pipeline::lzma2::Lzma2Coder;
        encode_aes_lzma2_folder_with_coder(plaintext, password, &Lzma2Coder::default())
    }
    #[cfg(not(feature = "lzma2"))]
    {
        let _ = (plaintext, password);
        Err(SevenZippyError::not_yet_implemented(
            "AES+LZMA2 encoding requires the lzma2 feature",
        ))
    }
}

/// [`encode_aes_lzma2_folder`] with an explicit LZMA2 coder (dict size
/// choice): same AES-then-LZMA2 folder topology, `encode_aes_folder`'s
/// facts, one caller-picked coder.
#[cfg(feature = "aes")]
pub fn encode_aes_lzma2_folder_with_coder(
    plaintext: &[u8],
    password: &str,
    lzma2: &crate::pipeline::lzma2::Lzma2Coder,
) -> SevenZippyResult<(Vec<u8>, Folder)> {
    #[cfg(feature = "lzma2")]
    {
        use crate::container::Bond;

        let result = aes_folder::encode_aes_folder_with_coder(plaintext, password, lzma2)?;

        let folder = Folder {
            coders: vec![
                // Coder 0: AES (outer — reads the packed stream, outputs compressed bytes)
                CoderMeta {
                    method_id: MethodId::aes_sha256(),
                    num_in_streams: 1,
                    num_out_streams: 1,
                    properties: result.aes_props,
                },
                // Coder 1: LZMA2 (inner — reads AES output, outputs plaintext)
                CoderMeta {
                    method_id: MethodId::lzma2(),
                    num_in_streams: 1,
                    num_out_streams: 1,
                    properties: result.lzma2_props,
                },
            ],
            bonds: vec![Bond {
                // AES output (stream 0) feeds LZMA2 input (stream 1)
                in_index: 1,
                out_index: 0,
            }],
            packed_stream_indices: vec![0],
            unpack_sizes: vec![result.lzma2_compressed_size, result.unpacked_size],
            unpack_crc: Some(crc32(plaintext)),
        };

        Ok((result.ciphertext, folder))
    }
    #[cfg(not(feature = "lzma2"))]
    {
        let _ = (plaintext, password, lzma2);
        Err(SevenZippyError::not_yet_implemented(
            "AES+LZMA2 encoding requires the lzma2 feature",
        ))
    }
}

/// Encode plaintext into a BCJ2+LZMA two-coder folder (4 packed streams).
///
/// Pipeline (encoder side, outermost → innermost):
/// 1. BCJ2 splits the input into 4 sub-streams: `[main, call, jump, rc]`.
/// 2. LZMA compresses the `main` sub-stream.
///
/// The returned `packed_streams` vector has 4 elements in archive order:
///   - `[0]`: LZMA-compressed main stream
///   - `[1]`: CALL offset stream (raw)
///   - `[2]`: JMP offset stream (raw)
///   - `[3]`: range-coder stream (raw)
///
/// The returned `Folder` has:
/// - 2 coders: `LZMA` (index 0) then `BCJ2` (index 1, `num_in=4`).
/// - 1 bond: `Bond { in_index: 1, out_index: 0 }` — LZMA output feeds BCJ2 main input.
/// - `packed_stream_indices`: `[0, 1, 2, 3]` (all 4 are packed).
/// - `unpack_sizes`: `[lzma_main_size, plaintext_size]`.
///
/// This topology matches the folder structure produced by `7zz` for BCJ2-filtered archives.
#[cfg(feature = "bcj2")]
pub fn encode_bcj2_folder(plaintext: &[u8]) -> SevenZippyResult<(Vec<Vec<u8>>, Folder)> {
    use crate::container::Bond;

    // Step 1: BCJ2 split — the SDK-faithful writer pair (lzma-rust2 0.26's
    // Bcj2Writer, the mirror of the 0.26 Bcj2Reader the decode side wraps):
    // branches targeting inside the declared stream convert, the rest keep
    // their bytes plain with the range-coder "0" bit — exactly 7zz's own
    // encoder semantics (Bcj2Enc.c). The old hand-rolled here-only-1-bits
    // encoder (jumpzippier::encode) wrote 4-stream layouts the reference
    // read could not carry for x86-like mixed markers (the round-18 B1
    // class). The writer rides 7zippy's own lockfile line (0.26.1) so the
    // seeded density rows compile against the same semantics in CI; the
    // sibling checkout is a path dep whose committed HEAD stayed pre-bump.
    let outputs: [Vec<u8>; 4] = {
        use lzma_rust2_26::filter::bcj2::{Bcj2Options, Bcj2Writer};
        use std::io::Write as _;
        let outputs: [Vec<u8>; 4] = [Vec::new(), Vec::new(), Vec::new(), Vec::new()];
        let options = Bcj2Options {
            uncompressed_size: Some(plaintext.len() as u64),
            relative_limit: Bcj2Options::RELATIVE_LIMIT_DEFAULT,
        };
        let mut writer =
            Bcj2Writer::new(outputs, &options).expect("Bcj2Writer accepts the four outputs");
        writer
            .write_all(plaintext)
            .expect("in-memory BCJ2 encode cannot fail on io");
        writer
            .finish()
            .expect("finish flushes the range coder into the buffers")
    };
    let [main_raw, call, jump, rc] = outputs;

    // Step 2: LZMA-compress the main stream.
    const DICT_SIZE: u32 = 1 << 20; // 1 MiB — fast in tests
    let (lzma_props, lzma_main) = lazippy::encode::encode_7z(&main_raw, DICT_SIZE)
        .map_err(|e| SevenZippyError::Coder(Box::new(e)))?;

    let main_raw_size = main_raw.len() as u64;
    let plaintext_size = plaintext.len() as u64;

    // The 4 packed streams, in 7z archive order:
    //   packed[0] = LZMA-compressed main
    //   packed[1] = CALL offsets (raw)
    //   packed[2] = JMP offsets  (raw)
    //   packed[3] = range-coder  (raw)
    let packed_streams = vec![lzma_main, call, jump, rc];

    let folder = Folder {
        coders: vec![
            // Coder 0: LZMA (reads packed[0], outputs raw main stream)
            CoderMeta {
                method_id: MethodId::lzma(),
                num_in_streams: 1,
                num_out_streams: 1,
                properties: lzma_props,
            },
            // Coder 1: BCJ2 (4 inputs → 1 output: decoded x86 bytes)
            CoderMeta {
                method_id: MethodId::bcj2(),
                num_in_streams: 4,
                num_out_streams: 1,
                properties: vec![],
            },
        ],
        bonds: vec![Bond {
            // LZMA output (stream 0) feeds BCJ2 input slot 1 (the main slot).
            in_index: 1,
            out_index: 0,
        }],
        // BCJ2 folder packed-stream indices (global in-stream indices of the
        // unbound inputs, in the order they map to packed streams):
        //   PSI[0]=0: LZMA input at global in-stream 0 → packed stream 0 (LZMA main)
        //   PSI[1]=2: BCJ2 CALL input at global in-stream 2 → packed stream 1 (CALL)
        //   PSI[2]=3: BCJ2 JUMP input at global in-stream 3 → packed stream 2 (JUMP)
        //   PSI[3]=4: BCJ2 RC   input at global in-stream 4 → packed stream 3 (RC)
        // Global in-stream 1 (BCJ2 slot 0 = MAIN) is bonded and not listed.
        // The PSI values 0,2,3,4 are global in-stream indices; pack stream i is
        // fed into BCJ2 at global in-stream PSI[i]. The 7z decoder uses these
        // values to route packed streams to coder inputs; 7zz always writes [0,2,3,4].
        packed_stream_indices: vec![0, 2, 3, 4],
        unpack_sizes: vec![main_raw_size, plaintext_size],
        unpack_crc: Some(crc32(plaintext)),
    };

    Ok((packed_streams, folder))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decode_copy_folder_identity() {
        let data = b"hello world";
        let (packed, folder) = encode_copy_folder(data).unwrap();
        let unpacked = decode_folder(&folder, &[packed.as_slice()]).unwrap();
        assert_eq!(unpacked, data);
    }

    #[test]
    fn encode_copy_folder_sets_crc() {
        let data = b"test";
        let (_, folder) = encode_copy_folder(data).unwrap();
        assert!(folder.unpack_crc.is_some());
    }

    #[test]
    fn two_coder_copy_chain_decodes() {
        use crate::container::{Bond, Coder as CoderMeta};
        // packed → coder0 (Copy) → coder1 (Copy) → final output
        let folder = Folder {
            coders: vec![
                CoderMeta {
                    method_id: MethodId::copy(),
                    num_in_streams: 1,
                    num_out_streams: 1,
                    properties: vec![],
                },
                CoderMeta {
                    method_id: MethodId::copy(),
                    num_in_streams: 1,
                    num_out_streams: 1,
                    properties: vec![],
                },
            ],
            bonds: vec![Bond {
                in_index: 1,
                out_index: 0,
            }],
            packed_stream_indices: vec![0],
            unpack_sizes: vec![5, 5],
            unpack_crc: None,
        };
        let result = decode_folder(&folder, &[b"hello" as &[u8]]);
        assert_eq!(result.unwrap(), b"hello");
    }

    #[test]
    fn chained_bond_cycle_is_an_invalid_header() {
        use crate::container::{Bond, Coder as CoderMeta};
        // Two bonds referencing each other's outputs: no final output stream.
        let folder = Folder {
            coders: vec![
                CoderMeta {
                    method_id: MethodId::copy(),
                    num_in_streams: 1,
                    num_out_streams: 1,
                    properties: vec![],
                },
                CoderMeta {
                    method_id: MethodId::copy(),
                    num_in_streams: 1,
                    num_out_streams: 1,
                    properties: vec![],
                },
            ],
            bonds: vec![
                Bond {
                    in_index: 0,
                    out_index: 1,
                },
                Bond {
                    in_index: 1,
                    out_index: 0,
                },
            ],
            packed_stream_indices: vec![],
            unpack_sizes: vec![5, 5],
            unpack_crc: None,
        };
        let result = decode_folder(&folder, &[b"hello" as &[u8]]);
        assert!(matches!(result, Err(SevenZippyError::InvalidHeader(_))));
    }

    /// Verify that `encode_aes_lzma2_folder` produces a folder with the correct
    /// 2-coder + 1-bond topology (AES outer, LZMA2 inner).
    #[cfg(all(feature = "aes", feature = "lzma2"))]
    #[test]
    fn encode_aes_lzma2_folder_bonds_are_correct() {
        use crate::container::{Bond, MethodId};

        let plaintext = b"test payload for multi-coder bond check".repeat(5);
        let (ciphertext, folder) =
            encode_aes_lzma2_folder(&plaintext, "password123").expect("encode failed");

        // Must have 2 coders
        assert_eq!(folder.coders.len(), 2, "expected 2 coders");

        // Coder 0 = AES (outer)
        assert_eq!(folder.coders[0].method_id, MethodId::aes_sha256());
        assert_eq!(folder.coders[0].num_in_streams, 1);
        assert_eq!(folder.coders[0].num_out_streams, 1);
        // AES properties are 18 bytes (NumCyclesPower + ivSize + 16-byte IV)
        assert_eq!(
            folder.coders[0].properties.len(),
            18,
            "AES props must be 18 bytes"
        );

        // Coder 1 = LZMA2 (inner)
        assert_eq!(folder.coders[1].method_id, MethodId::lzma2());
        assert_eq!(folder.coders[1].num_in_streams, 1);
        assert_eq!(folder.coders[1].num_out_streams, 1);
        assert_eq!(
            folder.coders[1].properties.len(),
            1,
            "LZMA2 props must be 1 byte"
        );

        // Must have exactly 1 bond: AES output (0) → LZMA2 input (1)
        assert_eq!(folder.bonds.len(), 1, "expected 1 bond");
        assert_eq!(
            folder.bonds[0],
            Bond {
                in_index: 1,
                out_index: 0
            }
        );

        // Packed stream index is [0] (implicit single stream)
        assert_eq!(folder.packed_stream_indices, vec![0]);

        // unpack_sizes: [lzma2_compressed, plaintext]
        assert_eq!(folder.unpack_sizes.len(), 2);
        assert_eq!(folder.unpack_sizes[1], plaintext.len() as u64);

        // Ciphertext must be non-empty and a multiple of 16 (AES block size)
        assert!(!ciphertext.is_empty());
        assert_eq!(
            ciphertext.len() % 16,
            0,
            "ciphertext must be AES-block-aligned"
        );

        // The folder must round-trip through the existing AES decode path
        use crate::pipeline::aes_folder::decode_aes_folder;
        let decrypted = decode_aes_folder(&folder, &ciphertext, "password123")
            .expect("decode_aes_folder failed");
        assert_eq!(decrypted, plaintext, "round-trip mismatch");
    }
}
