//! Chain coder — a head filter (BCJ lane or Delta) under one LZMA2 coder.
//!
//! 7zz writes these two-coder one-bond folders for `-m0=<filter>
//! -m1=lzma2`: the filter conditions the plaintext first (ARCH branch
//! offsets → absolute addresses, or byte deltas), and LZMA2 compresses the
//! filtered stream. The archive topology is fixed by the format's decode
//! order — coder 0 reads the packed stream and outputs the filtered bytes,
//! coder 1 (the filter) outputs the plaintext; the folder builder
//! ([`encode_chain_folder`]) emits exactly that.
//!
//! # Encode routes
//!
//! The filter+compressor pair rides the same two encode routes the
//! single-coder LZMA2 suite has (xzippy #11/#12, the #58 budget table):
//!
//! - knob off (no `XZIPPY_PAR_THREADS`): per-file serial — the filter runs
//!   once over the file, then one LZMA2 encode call compresses it. The
//!   per-file fan-out (`cmd_add`) keeps driving this when the knob is off;
//!   bytes are the plain serial shape.
//! - knob on (a positive `XZIPPY_PAR_THREADS`): the **fragment framer** —
//!   each file splits at the chunk-parallel knob's fragment size, every
//!   fragment's head-filter pass runs inside the fragment pool (one pass
//!   per fragment, its filter input limited to its own fragment bytes —
//!   the locality the fragment queue wants), and the *filtered fragments*
//!   go through the SAME fragment-queue route
//!   (`encode_7z_with_fragment_queue`) `Lzma2Coder::encode_all` already
//!   drives. Each fragment stream is a self-contained LZMA2 stream
//!   (dict-reset head, one trailing `0x00`); the splice drops each
//!   fragment's `0x00` and appends one `0x00` per file — the assembly
//!   xzippy's own queue performs for one file's fragments.
//!
//! Which head filters can ride the framer:
//!
//! - **BCJ arm/arm-thumb/ppc/ia64/sparc** are stateless per buffer: a
//!   fragment's conversions read only its own bytes (plus the fragment's
//!   file offset as `pc`), so the concatenated fragment filters are
//!   **bit-identical** to one whole-file filter pass — pinned below, with
//!   the fragment size refined down to the lane's instruction alignment
//!   (4 words, 2 for thumb pairs, 16 for ia64 bundles) so a boundary
//!   never splits an instruction.
//! - **Delta(dist)** carries `distance` bytes of state: each fragment's
//!   filter is seeded by filtering `previous_fragment_tail ++ fragment`
//!   and slicing the seeded head off — a linear-filter seed prefix that
//!   reproduces the whole-file pass's own span bit-identically.
//! - **BCJ x86** carries the conversion-table `prev_mask` across the file,
//!   which no per-fragment session can reconstruct from fragment-local
//!   bytes. The framer filters each x86 file in ONE serial pass up front
//!   (bit-identical to the serial route by definition), then the LZMA2
//!   fragments still ride the queue — the chain's wall win rides the
//!   compressor either way.

use std::borrow::Cow;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::container::crc::crc32;
use crate::container::{Bond, Coder as CoderMeta, Folder, MethodId};
use crate::error::{SevenZippyError, SevenZippyResult};
use crate::pipeline::Coder;

#[cfg(feature = "bcj")]
use crate::pipeline::bcj::BcjArch;

// ── head filter (pre-coder) stage ────────────────────────────────────────────

/// The head filter of a chain folder — the pre-coder applied to plaintext
/// bytes before LZMA2 sees them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreStage {
    /// A BCJ filter lane, with the lane's start position (the common `0`).
    #[cfg(feature = "bcj")]
    Bcj { arch: BcjArch, start_pos: u32 },
    /// The Delta filter at a byte distance (`1..=256`).
    #[cfg(feature = "delta")]
    Delta(usize),
}

impl PreStage {
    /// The 7z method ID the folder's filter coder record advertises.
    pub fn method_id(&self) -> MethodId {
        match self {
            #[cfg(feature = "bcj")]
            PreStage::Bcj { arch, .. } => arch.method_id(),
            #[cfg(feature = "delta")]
            PreStage::Delta(_) => MethodId::delta(),
        }
    }

    /// The filter coder record's properties blob.
    pub fn properties(&self) -> Vec<u8> {
        match self {
            #[cfg(feature = "bcj")]
            PreStage::Bcj { start_pos, .. } => {
                // Zero-length props when start_pos is 0, like BcjCoder.
                if *start_pos == 0 {
                    Vec::new()
                } else {
                    start_pos.to_le_bytes().to_vec()
                }
            }
            #[cfg(feature = "delta")]
            PreStage::Delta(distance) => vec![(*distance - 1) as u8],
        }
    }

    /// Apply the filter's forward transform with `pc` as the session's
    /// start offset (the fragment offset inside its file, or `0` for a
    /// whole-file pass).
    fn apply_encode(&self, input: &[u8], pc: u64) -> Vec<u8> {
        let _ = pc; // no-op in the length-preserving delta lane
        match self {
            #[cfg(feature = "bcj")]
            PreStage::Bcj { arch, start_pos } => {
                let pc = pc + u64::from(*start_pos);
                match arch {
                    BcjArch::X86 => jumpzippy::x86::encode(input, pc),
                    BcjArch::PowerPc => jumpzippy::ppc::encode(input, pc),
                    BcjArch::Ia64 => jumpzippy::ia64::encode(input, pc),
                    BcjArch::Arm => jumpzippy::arm::encode(input, pc),
                    BcjArch::ArmThumb => jumpzippy::arm_thumb::encode(input, pc),
                    BcjArch::Sparc => jumpzippy::sparc::encode(input, pc),
                    BcjArch::Arm64 => super::arm64::encode(input, pc),
                }
            }
            #[cfg(feature = "delta")]
            PreStage::Delta(distance) => deltazippy::encode(input, *distance),
        }
    }

    /// Apply the filter's inverse transform with `pc` as the session's
    /// start offset.
    fn apply_decode(&self, input: &[u8], pc: u64) -> Vec<u8> {
        let _ = pc; // no-op in the length-preserving delta lane
        match self {
            #[cfg(feature = "bcj")]
            PreStage::Bcj { arch, start_pos } => {
                let pc = pc + u64::from(*start_pos);
                match arch {
                    BcjArch::X86 => jumpzippy::x86::decode(input, pc),
                    BcjArch::PowerPc => jumpzippy::ppc::decode(input, pc),
                    BcjArch::Ia64 => jumpzippy::ia64::decode(input, pc),
                    BcjArch::Arm => jumpzippy::arm::decode(input, pc),
                    BcjArch::ArmThumb => jumpzippy::arm_thumb::decode(input, pc),
                    BcjArch::Sparc => jumpzippy::sparc::decode(input, pc),
                    BcjArch::Arm64 => super::arm64::decode(input, pc),
                }
            }
            #[cfg(feature = "delta")]
            PreStage::Delta(distance) => deltazippy::decode(input, *distance),
        }
    }
}

// ── how the framer applies the head filter ───────────────────────────────────

/// How the framer applies the head filter to queue fragments (see the
/// module docs: stateless per fragment, seeded linear, or state-carrying).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PreFraming {
    /// Stateless per buffer: fragment sessions filter their own bytes at
    /// `pc` = fragment offset, provided the fragment size stays a multiple
    /// of the lane's instruction alignment (the value here).
    StatelessAtOffset(usize),
    /// Delta: fragment filter seeded with the previous fragment's last
    /// `distance` raw bytes, so fragment concatenation stays bit-identical
    /// to the whole-file pass.
    DeltaSeeded(usize),
    /// Filter state carries across the file (x86's `prev_mask`): one serial
    /// whole-file pass before the fragments join the queue.
    SerialPerFile,
}

fn framer_framing(stage: &PreStage) -> PreFraming {
    match stage {
        #[cfg(feature = "bcj")]
        PreStage::Bcj {
            arch: BcjArch::X86, ..
        } => PreFraming::SerialPerFile,
        #[cfg(feature = "bcj")]
        PreStage::Bcj {
            arch: BcjArch::ArmThumb,
            ..
        } => PreFraming::StatelessAtOffset(2),
        #[cfg(feature = "bcj")]
        PreStage::Bcj {
            arch: BcjArch::Ia64,
            ..
        } => PreFraming::StatelessAtOffset(16),
        #[cfg(feature = "bcj")]
        PreStage::Bcj { .. } => PreFraming::StatelessAtOffset(4),
        #[cfg(feature = "delta")]
        PreStage::Delta(distance) => PreFraming::DeltaSeeded(*distance),
    }
}

/// A head filter (BCJ lane or Delta) composed under one LZMA2 coder — the
/// two-coder one-bond chain folder shape 7zz writes for filter chains.
pub struct ChainCoder {
    pre: PreStage,
    lzma2: crate::pipeline::lzma2::Lzma2Coder,
}

impl ChainCoder {
    /// Build a chain coder with the default LZMA2 dictionary size.
    pub fn new(pre: PreStage) -> Self {
        Self::with_dict_size(pre, crate::pipeline::lzma2::DEFAULT_DICT_SIZE)
    }

    /// Build a chain coder with an explicit LZMA2 dictionary size.
    pub fn with_dict_size(pre: PreStage, dict_size: u32) -> Self {
        Self {
            pre,
            lzma2: crate::pipeline::lzma2::Lzma2Coder::with_dict_size(dict_size),
        }
    }

    /// The chain's head-filter stage (the PreStage this coder was built with).
    pub fn stage(&self) -> &PreStage {
        &self.pre
    }

    /// Encode each file into its own LZMA2-over-filtered stream, riding the
    /// chain's two routes (serial when the knob is off, the fragment framer
    /// when it is engaged) — the chain analog of `Lzma2Coder::encode_all`
    /// without the `Option` (the chain route is fully defined either way).
    pub fn encode_chain_streams(&self, files: &[&[u8]]) -> SevenZippyResult<Vec<Vec<u8>>> {
        let dict_size = self.lzma2.dict_size();
        match par_env_threads() {
            None => self.encode_chain_streams_serial(files, dict_size),
            Some(threads) => self.encode_fragments_parallel(files, threads),
        }
    }

    /// The legacy per-file serial route: the filter once over the file,
    /// then one LZMA2 encode call — the bytes the single-coder LZMA2 route
    /// gives for the filtered file.
    pub(crate) fn encode_chain_streams_serial(
        &self,
        files: &[&[u8]],
        dict_size: u32,
    ) -> SevenZippyResult<Vec<Vec<u8>>> {
        files
            .iter()
            .map(|file| {
                let filtered = self.pre.apply_encode(file, 0);
                let (_, stream) = lazippier::encode::encode_7z(&filtered, dict_size)
                    .map_err(|e| SevenZippyError::Coder(Box::new(e)))?;
                Ok(stream)
            })
            .collect()
    }

    /// The fragment framer (knob engaged): split every file at the
    /// fragment size, run each fragment's head-filter pass inside the
    /// fragment pool, push the filtered fragments through the SAME
    /// fragment-queue route `Lzma2Coder::encode_all` drives, and splice
    /// each file's fragment streams into one LZMA2 stream.
    fn encode_fragments_parallel(
        &self,
        files: &[&[u8]],
        threads: usize,
    ) -> SevenZippyResult<Vec<Vec<u8>>> {
        let dict_size = self.lzma2.dict_size();
        let chunk = chunk_size_for_framer(dict_size, &framer_framing(&self.pre));
        self.encode_fragments_parallel_with(files, threads, chunk)
    }

    /// The framer with the framer inputs explicit (the tests and receipts
    /// drive it without touching the process env).
    pub(crate) fn encode_fragments_parallel_with(
        &self,
        files: &[&[u8]],
        threads: usize,
        chunk: usize,
    ) -> SevenZippyResult<Vec<Vec<u8>>> {
        let dict_size = self.lzma2.dict_size();
        // The bytes the framer's workers read: the file's own bytes (the
        // workers filter their own fragment off them), except the
        // state-carrying x86 lane, whose per-fragment sessions would
        // diverge from the whole-file pass — its whole-file filter pass
        // runs up front and its fragments ride the queue pass-through.
        let serial_whole_file = matches!(framer_framing(&self.pre), PreFraming::SerialPerFile);
        let sources: Vec<Cow<'_, [u8]>> = files
            .iter()
            .map(|file| {
                if serial_whole_file {
                    Cow::Owned(self.pre.apply_encode(file, 0))
                } else {
                    Cow::Borrowed(*file)
                }
            })
            .collect();

        // The whole call's fragment list: file order, then fragment order.
        // Empty files contribute none (their stream is the `0x00` the
        // splice appends).
        let mut file_fragment_counts: Vec<usize> = Vec::with_capacity(files.len());
        let mut jobs: Vec<FragJob<'_>> = Vec::new();
        for source in sources.iter() {
            let mut count = 0usize;
            let mut start = 0usize;
            while start < source.len() {
                let len = (source.len() - start).min(chunk);
                jobs.push(FragJob { source, start, len });
                start += len;
                count += 1;
            }
            file_fragment_counts.push(count);
        }

        // ── Phase A: the fragment pool applies the head filter ───────────
        // One pass per fragment, its filter input limited to its own
        // fragment bytes (plus the lane's seed bytes). Workers cap at the
        // fragment count; arbitrary scheduling cannot perturb the results
        // — reassembly goes by fragment index.
        let total = jobs.len();
        let mut filtered: Vec<Vec<u8>> = Vec::with_capacity(total);
        if total > 0 {
            let workers = threads.max(1).min(total);
            let next = AtomicUsize::new(0);
            let mut claimed: Vec<Vec<(usize, Vec<u8>)>> = Vec::with_capacity(workers);
            let mut crashed: Option<String> = None;
            std::thread::scope(|scope| {
                let mut handles = Vec::with_capacity(workers);
                for _ in 0..workers {
                    handles.push(scope.spawn(|| {
                        let mut done: Vec<(usize, Vec<u8>)> = Vec::new();
                        loop {
                            let index = next.fetch_add(1, Ordering::Relaxed);
                            if index >= total {
                                break;
                            }
                            done.push((index, self.filter_fragment(&jobs[index])));
                        }
                        done
                    }));
                }
                for handle in handles {
                    claimed.push(match handle.join() {
                        Ok(done) => done,
                        Err(panicked) => {
                            if crashed.is_none() {
                                crashed =
                                    Some(format!("fragment-queue worker crashed: {panicked:?}"));
                            }
                            Vec::new()
                        }
                    });
                }
            });
            if let Some(message) = crashed {
                // A crashed worker lost whatever fragments it had claimed,
                // so the batch's streams cannot be completed honestly.
                return Err(SevenZippyError::Coder(
                    format!("chain fragment queue: {message}").into(),
                ));
            }
            let mut finished: Vec<(usize, Vec<u8>)> = Vec::with_capacity(total);
            for done in claimed {
                finished.extend(done);
            }
            finished.sort_unstable_by_key(|(index, _)| *index);
            filtered = finished.into_iter().map(|(_, bytes)| bytes).collect();
        }

        // ── Phase B: the filtered fragments ride the fragment queue ───────
        let filtered_slices: Vec<&[u8]> = filtered.iter().map(|f| f.as_slice()).collect();
        let fragment_streams =
            lazippier::encode::encode_7z_with_fragment_queue(&filtered_slices, dict_size)
                .map_err(|e| SevenZippyError::Coder(Box::new(e)))?
                .into_iter()
                .map(|(_, stream)| stream)
                .collect::<Vec<_>>();

        // ── Phase C: splice each file's fragment streams ──────────────────
        let mut it = fragment_streams.iter();
        let mut streams = Vec::with_capacity(files.len());
        for (_, &count) in files.iter().zip(&file_fragment_counts) {
            let mut stream = Vec::new();
            for _ in 0..count {
                let fragment = it.next().expect("every fragment index produced one stream");
                // Each fragment stream ends in its own `0x00`; the splice
                // drops it and the file appends the one `0x00`.
                stream.extend_from_slice(&fragment[..fragment.len() - 1]);
            }
            stream.push(0x00);
            streams.push(stream);
        }
        Ok(streams)
    }

    /// One fragment's head-filter pass (phase A's job body): the filter
    /// over the fragment's own bytes, seeded or offset as the lane needs —
    /// or the pass-through of the already-filtered x86 source bytes.
    fn filter_fragment(&self, job: &FragJob<'_>) -> Vec<u8> {
        match framer_framing(&self.pre) {
            PreFraming::StatelessAtOffset(_) => self.pre.apply_encode(
                &job.source[job.start..job.start + job.len],
                job.start as u64,
            ),
            #[cfg(feature = "delta")]
            PreFraming::DeltaSeeded(distance) => {
                let fragment = &job.source[job.start..job.start + job.len];
                // Seed with the file's own raw bytes ahead of the fragment
                // so the fragment session reproduces the whole-file pass's
                // span bit-identically: filter tail++fragment and slice the
                // seeded head off. (Fragment granule starts are ≥ the 64
                // KiB chunk floor, far past every legal distance.)
                let seed_len = if job.start >= distance { distance } else { 0 };
                let seeded_len = seed_len + fragment.len();
                let mut seeded = Vec::with_capacity(seeded_len);
                seeded.extend_from_slice(&job.source[job.start - seed_len..job.start]);
                seeded.extend_from_slice(fragment);
                let filtered = deltazippy::encode(&seeded, distance);
                filtered[seed_len..].to_vec()
            }
            // The seeded lane only arises for a Delta head stage; its
            // variant is cfg'd out with the `delta` feature.
            #[cfg(not(feature = "delta"))]
            PreFraming::DeltaSeeded(_) => {
                unreachable!("chain framer: Delta head without the delta feature")
            }
            PreFraming::SerialPerFile => {
                // The whole-file pass already ran; the fragment bytes are
                // the filtered source's own span.
                job.source[job.start..job.start + job.len].to_vec()
            }
        }
    }
}

/// One queue fragment: its source bytes and the fragment's byte offset
/// inside that file (the filter session's `pc` and the delta seed's read
/// window).
struct FragJob<'a> {
    source: &'a [u8],
    start: usize,
    len: usize,
}

// ── the Coder trait surface ──────────────────────────────────────────────────

impl Coder for ChainCoder {
    /// Decode one folder's packed stream: LZMA2 unwraps the filtered
    /// stream, then the head filter inverts it. BCJ/Delta filters are
    /// length-preserving, so the LZMA2 stage's output size is the folder's
    /// own unpacked size.
    ///
    /// The delta head transforms LZMA2's own output buffer in place
    /// (`deltazippy::decode_in_place`) — the whole-file hop carries no
    /// full-stream copy beyond the LZMA2 stage's one allocation.
    fn decode(&self, packed: &[u8], unpacked_size: u64) -> SevenZippyResult<Vec<u8>> {
        let filtered = self.lzma2.decode(packed, unpacked_size)?;
        #[cfg(feature = "delta")]
        if let PreStage::Delta(distance) = self.pre {
            let mut filtered = filtered;
            deltazippy::decode_in_place(&mut filtered, distance);
            return Ok(filtered);
        }
        Ok(self.pre.apply_decode(&filtered, 0))
    }

    /// Encode one file — the chain's serial route when the knob is off,
    /// the fragment framer's single-file pass when it is engaged (both
    /// entries call the one framer, so the batched route stays
    /// byte-identical per file under the same environment).
    fn encode(&self, unpacked: &[u8]) -> SevenZippyResult<Vec<u8>> {
        let mut streams = self.encode_chain_streams(&[unpacked])?;
        Ok(streams.remove(0))
    }

    fn method_id(&self) -> MethodId {
        // The chain's folder record pair comes from encode_chain_folder /
        // encode_chain_folders_batched; the composed trait surface answers
        // with the outer (LZMA2) coder, like the AES folder builder does.
        self.lzma2.method_id()
    }

    fn properties(&self) -> Vec<u8> {
        self.lzma2.properties()
    }

    /// The chain's batched route: one packed stream + one two-coder folder
    /// per input, in input order, via [`encode_chain_folders_batched`]. A
    /// `Some` result owns the whole CPU budget the caller would have spent
    /// on file fan-out (the framer's pool counts its own threads), the
    /// same contract `Lzma2Coder::encode_all` carries.
    fn encode_all(&self, unpacked: &[&[u8]]) -> Option<SevenZippyResult<Vec<Vec<u8>>>> {
        Some(self.encode_chain_streams(unpacked))
    }
}

/// The chunk-parallel thread knob's raw parse — the chain framer's own
/// entry point reads it like xzippy's router does: trimmed, `>= 1`;
/// unset/empty/junk leaves the serial route. (`1` = the sequential shape
/// of the same split.)
fn par_env_threads() -> Option<usize> {
    let text = std::env::var(lazippier::encode::PAR_ENV_THREADS).ok()?;
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    let threads: usize = text.parse().ok()?;
    (threads >= 1).then_some(threads)
}

/// The fragment size the chain framer splits files at: the
/// `XZIPPY_PAR_CHUNK` knob when set (clamped up to its 64 KiB floor,
/// shared with xzippy), else xzippy's own default for the dict — refined
/// down to the head lane's instruction alignment so a boundary never
/// splits an instruction.
fn chunk_size_for_framer(dict_size: u32, framing: &PreFraming) -> usize {
    let base = std::env::var(lazippier::encode::PAR_ENV_CHUNK)
        .ok()
        .as_deref()
        .and_then(|value| value.trim().parse::<usize>().ok())
        .map(|chunk| chunk.max(lazippier::encode::CHUNK_SIZE_MIN))
        .unwrap_or_else(|| lazippier::encode::default_chunk_size(dict_size));
    match framing {
        PreFraming::StatelessAtOffset(align) => base - (base % align),
        _ => base,
    }
}

// ── the chain folder builders ────────────────────────────────────────────────

/// One encoded chain file, ready for [`crate::ArchiveBuilder::add_encoded_file`].
type ChainPackedFolder = (Vec<u8>, Folder);

/// The two-coder one-bond chain folder topology: coder 0 = LZMA2 (outer,
/// reads the packed stream), coder 1 = the head filter (inner, bonded to
/// the LZMA2 output). `unpack_sizes` carries both coder outputs — the
/// filtered size and the plaintext size; BCJ/Delta filters are
/// length-preserving, so both are the plaintext's size.
fn chain_folder_meta(chain: &ChainCoder, unpacked_size: usize) -> Folder {
    Folder {
        coders: vec![
            CoderMeta {
                method_id: chain.lzma2.method_id(),
                num_in_streams: 1,
                num_out_streams: 1,
                properties: chain.lzma2.properties(),
            },
            CoderMeta {
                method_id: chain.pre.method_id(),
                num_in_streams: 1,
                num_out_streams: 1,
                properties: chain.pre.properties(),
            },
        ],
        bonds: vec![Bond {
            in_index: 1,
            out_index: 0,
        }],
        packed_stream_indices: vec![0],
        unpack_sizes: vec![unpacked_size as u64, unpacked_size as u64],
        unpack_crc: None,
    }
}

/// Encode one file into the two-coder one-bond chain folder (LZMA2 outer,
/// head filter inner) — the topology 7zz emits for `-m0=<filter>
/// -m1=lzma2:<dict>`.
///
/// Returns `(packed_bytes, folder)` with the folder's unpack CRC set.
///
/// # Errors
///
/// Propagates the head filter's and LZMA2's encode errors.
pub fn encode_chain_folder(
    chain: &ChainCoder,
    unpacked: &[u8],
) -> SevenZippyResult<ChainPackedFolder> {
    let packed = chain.encode(unpacked)?;
    let mut folder = chain_folder_meta(chain, unpacked.len());
    folder.unpack_crc = Some(crc32(unpacked));
    Ok((packed, folder))
}

/// Encode several files through the chain's batched route
/// ([`Coder::encode_all`]): one packed stream + one two-coder chain folder
/// per input, in input order, byte-identical to [`encode_chain_folder`] per
/// file — both entries call the chain's one framer. Returns `Some` always
/// (the chain route is defined for the knob-off serial leg too), so the
/// caller's budget bookkeeping treats it like `Lzma2Coder`'s batched route.
pub fn encode_chain_folders_batched(
    chain: &ChainCoder,
    unpacked: &[&[u8]],
) -> Option<SevenZippyResult<Vec<ChainPackedFolder>>> {
    Some(
        chain
            .encode_all(unpacked)
            .expect("the chain route is defined for every entry")
            .map(|packed_streams| {
                packed_streams
                    .into_iter()
                    .zip(unpacked.iter())
                    .map(|(packed, content)| {
                        let mut folder = chain_folder_meta(chain, content.len());
                        folder.unpack_crc = Some(crc32(content));
                        (packed, folder)
                    })
                    .collect()
            }),
    )
}

/// Encode several files through the chain's fragment framer with an
/// explicit thread count and fragment size — the knob-independent form of
/// [`encode_chain_folders_batched`] (the tests and A/B receipts drive the
/// framer without touching process env). `threads = 1` is the sequential
/// shape of the same split.
///
/// Byte contract: the streams equal
/// [`encode_chain_folders_batched`]'s when both see the same
/// `XZIPPY_PAR_THREADS` / `XZIPPY_PAR_CHUNK` environment.
pub fn encode_chain_folders_batched_with(
    chain: &ChainCoder,
    unpacked: &[&[u8]],
    threads: usize,
    chunk: usize,
) -> SevenZippyResult<Vec<ChainPackedFolder>> {
    let packed_streams = chain.encode_fragments_parallel_with(unpacked, threads, chunk)?;
    Ok(packed_streams
        .into_iter()
        .zip(unpacked.iter())
        .map(|(packed, content)| {
            let mut folder = chain_folder_meta(chain, content.len());
            folder.unpack_crc = Some(crc32(content));
            (packed, folder)
        })
        .collect())
}

// ── tests ────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::decode_folder;

    #[cfg(feature = "bcj")]
    use crate::pipeline::bcj::BcjArch;

    /// Deterministic payload generator (no external PRNG dep): an LCG.
    fn pseudo_bytes(seed: u64, len: usize) -> Vec<u8> {
        let mut state = seed | 1;
        (0..len)
            .map(|i| {
                if i < len {
                    state = state
                        .wrapping_mul(6364136223846793005)
                        .wrapping_add(1442695040888963407);
                    (state >> 33) as u8
                } else {
                    0
                }
            })
            .collect()
    }

    /// A 4-byte-aligned pseudo-ARM instruction stream: every few words are
    /// BL candidates (top byte 0xEB/0xEA) so the ARM filter has clientele.
    #[cfg(feature = "bcj")]
    fn arm_payload(len: usize) -> Vec<u8> {
        let mut raw = pseudo_bytes(0x5EED, len);
        raw.as_chunks_mut::<4>()
            .0
            .iter_mut()
            .enumerate()
            .for_each(|(w, word)| {
                if w % 3 == 0 {
                    word[3] = if w % 6 == 0 { 0xEB } else { 0xEA };
                }
            });
        raw
    }

    #[cfg(feature = "delta")]
    fn stage_delta(distance: usize) -> PreStage {
        PreStage::Delta(distance)
    }

    #[cfg(feature = "bcj")]
    fn stage_arm() -> PreStage {
        PreStage::Bcj {
            arch: BcjArch::Arm,
            start_pos: 0,
        }
    }

    #[cfg(feature = "bcj")]
    fn stage_x86() -> PreStage {
        PreStage::Bcj {
            arch: BcjArch::X86,
            start_pos: 0,
        }
    }

    // ── PIN: bcj-prefiltered fragment equality vs a single-pass route ────

    /// The ARM lane filters fragment-per-fragment (each session at the
    /// fragment's file offset) into the exact bytes a single whole-file
    /// filter pass produces — the fragment equality the parallel framer
    /// rides, blurred to the same chunk boundaries.
    #[cfg(feature = "bcj")]
    #[test]
    fn bcj_prefiltered_fragment_equality_vs_single_pass() {
        let data = arm_payload(772);
        let single_pass = stage_arm().apply_encode(&data, 0);
        for chunk in [256usize, 4, 512] {
            let mut blurred = Vec::new();
            let mut start = 0usize;
            while start < data.len() {
                let end = (start + chunk).min(data.len());
                blurred.extend(stage_arm().apply_encode(&data[start..end], start as u64));
                start = end;
            }
            assert_eq!(
                blurred, single_pass,
                "ARM fragment sessions diverge from the single pass at chunk {chunk}"
            );
        }
    }

    // ── PIN: filter-byte-identical verification per fragment boundary ────

    /// Delta at distance 3 (which does NOT divide the chunk): every
    /// fragment's seeded filter bytes equal the whole-file pass's own span
    /// at that boundary — the seed carries the distance bytes of state the
    /// whole pass would have had.
    #[cfg(feature = "delta")]
    #[test]
    fn filter_byte_identity_per_fragment_boundary() {
        let data = pseudo_bytes(7, 1073);
        let distance = 3usize;
        let chunk = 256usize; // 3 does not divide 256
        let single_pass = stage_delta(distance).apply_encode(&data, 0);

        let mut start = 0usize;
        let mut spliced = Vec::with_capacity(single_pass.len());
        while start < data.len() {
            let end = (start + chunk).min(data.len());
            let seed_len = if start >= distance { distance } else { 0 };
            let mut seeded = Vec::with_capacity(seed_len + (end - start));
            seeded.extend_from_slice(&data[start - seed_len..start]);
            seeded.extend_from_slice(&data[start..end]);
            let filtered = deltazippy::encode(&seeded, distance);
            let filtered = &filtered[seed_len..];
            assert_eq!(
                filtered,
                &single_pass[start..end],
                "delta fragment at boundary {start} diverges from the single pass"
            );
            spliced.extend_from_slice(filtered);
            start = end;
        }
        assert_eq!(spliced, single_pass);
    }

    /// The ARM lane holds the same per-boundary byte identity (4-byte
    /// instruction alignment; no state crosses a 4-aligned boundary).
    #[cfg(feature = "bcj")]
    #[test]
    fn arm_filter_byte_identity_per_fragment_boundary() {
        let data = arm_payload(772);
        let chunk = 256usize;
        let single_pass = stage_arm().apply_encode(&data, 0);
        let mut start = 0usize;
        while start < data.len() {
            let end = (start + chunk).min(data.len());
            assert_eq!(
                stage_arm().apply_encode(&data[start..end], start as u64),
                &single_pass[start..end],
                "ARM fragment at boundary {start} diverges from the single pass"
            );
            start = end;
        }
    }

    // ── framer behavior ─────────────────────────────────────────────────

    /// Files at or under one fragment: the framer's streams (1 or 3
    /// workers) are byte-identical to the serial route's — the batched
    /// route's byte-identity contract at single-fragment granularity.
    #[test]
    fn framer_matches_serial_route_for_single_fragment_files() {
        let contents: Vec<Vec<u8>> = vec![
            b"tiny arm-ish file e8 e8 e9 90 90 90".to_vec(),
            pseudo_bytes(3, 1000),
            Vec::new(), // an empty file rides too (a bare 0x00 stream)
        ];
        let slices: Vec<&[u8]> = contents.iter().map(|c| c.as_slice()).collect();

        let x86_chain = ChainCoder::with_dict_size(stage_x86(), 1 << 16);
        let serial_x86 = x86_chain
            .encode_chain_streams_serial(&slices, 1 << 16)
            .unwrap();
        let framed_x86_1 = x86_chain.encode_fragments_parallel(&slices, 1).unwrap();
        let framed_x86_3 = x86_chain.encode_fragments_parallel(&slices, 3).unwrap();
        assert_eq!(framed_x86_1, serial_x86);
        assert_eq!(framed_x86_3, framed_x86_1);

        #[cfg(feature = "delta")]
        {
            let delta_chain = ChainCoder::with_dict_size(stage_delta(1), 1 << 16);
            let serial = delta_chain
                .encode_chain_streams_serial(&slices, 1 << 16)
                .unwrap();
            let framed_1 = delta_chain.encode_fragments_parallel(&slices, 1).unwrap();
            assert_eq!(framed_1, serial);
        }

        #[cfg(feature = "bcj")]
        {
            let arm_chain = ChainCoder::with_dict_size(stage_arm(), 1 << 16);
            let serial = arm_chain
                .encode_chain_streams_serial(&slices, 1 << 16)
                .unwrap();
            let framed_1 = arm_chain.encode_fragments_parallel(&slices, 1).unwrap();
            assert_eq!(framed_1, serial);
        }
    }

    /// BCJ x86 carries conversion state across the file, so its framer
    /// pre-filters each file in one serial pass — the framer's streams stay
    /// bit-identical to the serial route's at EVERY file shape, including
    /// multi-fragment ones (unlike the stateless lanes, whose multi-
    /// fragment streams legitimately carry more dict-reset chunk heads).
    #[test]
    fn x86_framer_stream_is_bit_identical_to_the_serial_route() {
        let files: Vec<Vec<u8>> = (0..3u64)
            .map(|k| {
                let mut data = pseudo_bytes(41 + k, 90_000);
                // sprinkle CALL/JMP-heavy stretches the x86 mask cares about
                for (w, ten_bytes) in data.as_chunks_mut::<10>().0.iter_mut().enumerate() {
                    ten_bytes[5 * (w % 2)] = if k % 2 == 0 { 0xE8 } else { 0xE9 };
                }
                data
            })
            .collect();
        let slices: Vec<&[u8]> = files.iter().map(|f| f.as_slice()).collect();

        let chain = ChainCoder::with_dict_size(stage_x86(), 1 << 16);
        let serial = chain.encode_chain_streams_serial(&slices, 1 << 16).unwrap();
        let framed = chain.encode_fragments_parallel(&slices, 2).unwrap();
        assert_eq!(framed, serial);
        assert!(framed.iter().all(|s| s.ends_with(&[0x00])));
    }

    /// Multi-fragment framer output decodes back to the original files:
    /// the spliced LZMA2 stream walks as one sequence (each splice edge is
    /// a dict-reset chunk head), then the head filter inverts whole-stream.
    #[test]
    fn multi_fragment_framer_output_round_trips_through_the_folder_decode() {
        let files: Vec<Vec<u8>> = vec![arm_payload(50_000), pseudo_bytes(11, 60_000)];
        let slices: Vec<&[u8]> = files.iter().map(|f| f.as_slice()).collect();
        // 16 KiB chunk → 5 fragments over the arm file, 4 over the delta
        // file, both lanes in ONE queue call at thread count 3.
        let chunk = 16 << 10;

        let arm = encode_chain_folders_batched_with(
            &ChainCoder::with_dict_size(stage_arm(), 1 << 16),
            &slices[..1],
            3,
            chunk,
        )
        .unwrap();
        let decoded = decode_folder(&arm[0].1, &[arm[0].0.as_slice()]).unwrap();
        assert_eq!(decoded, files[0]);

        #[cfg(feature = "delta")]
        {
            let delta = encode_chain_folders_batched_with(
                &ChainCoder::with_dict_size(stage_delta(5), 1 << 16),
                &slices[1..2],
                3,
                chunk,
            )
            .unwrap();
            let decoded = decode_folder(&delta[0].1, &[delta[0].0.as_slice()]).unwrap();
            assert_eq!(decoded, files[1]);
        }
    }

    /// The batched route and the single-file route agree byte-for-byte per
    /// file, and the chain folder metadata carries the two-coder one-bond
    /// topology with both coder outputs as unpack sizes.
    #[test]
    fn batched_route_matches_encode_per_file_and_carries_the_chain_topology() {
        let files: Vec<Vec<u8>> = vec![
            arm_payload(2000),
            b"second file pinned to the same queue".to_vec(),
        ];
        let slices: Vec<&[u8]> = files.iter().map(|f| f.as_slice()).collect();
        let chain = ChainCoder::with_dict_size(stage_arm(), 1 << 16);

        let batched = encode_chain_folders_batched_with(&chain, &slices, 2, 8 << 10).unwrap();
        for (idx, (packed, folder)) in batched.iter().enumerate() {
            let (single_packed, single_folder) =
                // The single-file route rides the same framer: one file's
                // own call with the same framer inputs.
                encode_chain_folder(&chain, &files[idx]).unwrap();
            assert_eq!(*packed, single_packed, "file {idx}: batched != encode");
            assert_eq!(folder.coders.len(), 2);
            assert_eq!(folder.bonds.len(), 1);
            assert_eq!(
                folder.bonds[0],
                Bond {
                    in_index: 1,
                    out_index: 0
                }
            );
            assert_eq!(
                folder.unpack_sizes,
                vec![files[idx].len() as u64, files[idx].len() as u64]
            );
            assert_eq!(single_folder.unpack_crc, folder.unpack_crc);
        }

        // The whole batch decodes back through the parse → extract route.
        let mut builder = crate::ArchiveBuilder::new();
        for (idx, (packed, folder)) in batched.iter().enumerate() {
            builder.add_encoded_file(
                format!("file-{idx}.bin"),
                vec![packed.clone()],
                folder.clone(),
                crate::container::crc::crc32(&files[idx]),
            );
        }
        let bytes = builder.build().unwrap();
        let parsed = crate::Archive::parse(&bytes).unwrap();
        for (idx, expected) in files.iter().enumerate() {
            assert_eq!(parsed.reader().extract(idx).unwrap(), *expected);
        }
    }

    /// The composed trait surface: `encode_all` is always `Some` (the chain
    /// route is defined for the knob-off serial leg too) and its streams
    /// match single-coder `encode` per file.
    #[test]
    fn chain_encode_all_is_some_and_matches_encode_per_file() {
        let files: Vec<Vec<u8>> = vec![arm_payload(1500), pseudo_bytes(23, 900)];
        let slices: Vec<&[u8]> = files.iter().map(|f| f.as_slice()).collect();
        let chain = ChainCoder::with_dict_size(stage_arm(), 1 << 16);

        let streams = chain
            .encode_all(&slices)
            .expect("the chain route is always Some")
            .unwrap();
        for (idx, stream) in streams.iter().enumerate() {
            assert_eq!(stream, &chain.encode(&files[idx]).unwrap());
        }
        assert_eq!(chain.method_id(), MethodId::lzma2());
    }
}
