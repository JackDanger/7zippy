//! LZMA2 coder — raw LZMA2 chunk stream via the `lazippier` sub-crate.
//!
//! 7z's LZMA2 codec (method ID `[0x21]`) stores a raw LZMA2 chunk stream with
//! a 1-byte properties blob encoding the dictionary size:
//!
//! - `b == 40` → `dict_size = 0xFFFF_FFFF`
//! - `b < 40`  → `dict_size = (2 | (b & 1)) << ((b >> 1) + 11)`
//!
//! LZMA2 extends LZMA with multi-chunk streaming and optional uncompressed
//! chunk passthrough, making it suitable for large files and multi-threaded
//! encoding. The `lazippier` sub-crate wraps `lzma-rust2`'s `Lzma2Writer` /
//! `Lzma2Reader` in Phase 1; Phase 2 will replace these with lazippier's
//! own native chunk-orchestration implementation.

use crate::container::MethodId;
use crate::error::{SevenZippyError, SevenZippyResult};
use crate::pipeline::Coder;

/// Default dictionary size for LZMA2 encode: 256 KiB.
///
/// This matches 7zz's default for small files (`7zz a -m0=lzma2`).
/// Use `Lzma2Coder::with_dict_size` to override for larger files.
pub(crate) const DEFAULT_DICT_SIZE: u32 = 262_144; // 256 KiB

/// LZMA2 coder backed by the `lazippier` sub-crate (Phase 1).
pub struct Lzma2Coder {
    /// The 7z properties byte from the archive header.
    /// `None` when constructing for encode (will use `dict_size`).
    props_byte: Option<u8>,
    /// Dictionary size for encoding. Ignored for decode (props_byte used).
    dict_size: u32,
}

impl Lzma2Coder {
    /// Construct an LZMA2 coder with the default dictionary size (256 KiB).
    pub fn new() -> Self {
        Self {
            props_byte: None,
            dict_size: DEFAULT_DICT_SIZE,
        }
    }

    /// Construct an LZMA2 coder for encoding with an explicit dictionary size.
    pub fn with_dict_size(dict_size: u32) -> Self {
        Self {
            props_byte: None,
            dict_size,
        }
    }

    /// The dictionary size this coder encodes with (the chain framer reads
    /// it to size fragments and drive the queue route).
    pub(crate) fn dict_size(&self) -> u32 {
        self.dict_size
    }

    /// Construct an LZMA2 coder from the 7z archive's properties bytes.
    ///
    /// `props_bytes` must be exactly 1 byte.
    pub fn with_props(props_bytes: Vec<u8>) -> SevenZippyResult<Self> {
        if props_bytes.len() != 1 {
            return Err(SevenZippyError::Coder(
                format!(
                    "LZMA2 expects exactly 1 props byte, got {}",
                    props_bytes.len()
                )
                .into(),
            ));
        }
        let b = props_bytes[0];
        if b > 40 {
            return Err(SevenZippyError::Coder(
                format!("LZMA2 props byte {b:#04x} is out of range (max 40)").into(),
            ));
        }
        // Compute dict_size for use in encode (if ever needed)
        let dict_size = if b == 40 {
            u32::MAX
        } else {
            (2u32 | (b as u32 & 1)) << ((b as u32 >> 1) + 11)
        };
        Ok(Self {
            props_byte: Some(b),
            dict_size,
        })
    }
}

impl Default for Lzma2Coder {
    fn default() -> Self {
        Self::new()
    }
}

impl Coder for Lzma2Coder {
    fn decode(&self, packed: &[u8], _unpacked_size: u64) -> SevenZippyResult<Vec<u8>> {
        #[cfg(feature = "lzma2")]
        {
            let props = self.properties();
            lazippier::decode::decode_7z(packed, &props, _unpacked_size)
                .map_err(|e| SevenZippyError::Coder(Box::new(e)))
        }
        #[cfg(not(feature = "lzma2"))]
        {
            Err(SevenZippyError::missing_coder("LZMA2"))
        }
    }

    fn encode(&self, unpacked: &[u8]) -> SevenZippyResult<Vec<u8>> {
        #[cfg(feature = "lzma2")]
        {
            let (_, compressed) = lazippier::encode::encode_7z(unpacked, self.dict_size)
                .map_err(|e| SevenZippyError::Coder(Box::new(e)))?;
            Ok(compressed)
        }
        #[cfg(not(feature = "lzma2"))]
        {
            Err(SevenZippyError::missing_coder("LZMA2"))
        }
    }

    /// The batched route: xzippy's cross-file fragment queue — the queue
    /// spans the add fan-out's whole file set (the #58 budget-sharing
    /// fan-out keeps few file jobs under it, whose chunk threads serialize
    /// what single-threaded file jobs would have overlapped; census v15's
    /// granularity lesson). Stream bytes stay per-file identical to
    /// [`Coder::encode`]'s route; only the scheduling moves.
    fn encode_all(&self, unpacked: &[&[u8]]) -> Option<SevenZippyResult<Vec<Vec<u8>>>> {
        #[cfg(feature = "lzma2")]
        {
            Some(
                lazippier::encode::encode_7z_with_fragment_queue(unpacked, self.dict_size)
                    .map(|encoded| encoded.into_iter().map(|(_, stream)| stream).collect())
                    .map_err(|e| SevenZippyError::Coder(Box::new(e))),
            )
        }
        #[cfg(not(feature = "lzma2"))]
        {
            let _ = unpacked;
            None
        }
    }

    fn method_id(&self) -> MethodId {
        MethodId::lzma2()
    }

    fn properties(&self) -> Vec<u8> {
        if let Some(b) = self.props_byte {
            return vec![b];
        }
        // Encode: compute the props byte from dict_size.
        let b = lazippier::encode::dict_size_to_props_byte(self.dict_size);
        vec![b]
    }
}

// ── streamed decode into extraction targets (the memory axis's row) ───────────

/// Streamed decode into extraction targets: decode `packed` as a raw LZMA2
/// chunk stream and hand every engine-level chunk boundary's bytes to
/// `fragment` with its folder-output offset, in stream order. The engine
/// (`xzippy::decode::decode_7z_streaming`, the additive branch of the whole
/// production chunk walk) never holds the folder output — its memory stays
/// at window scale (the readable dictionary tail plus one chunk's writes) —
/// where [`Lzma2Coder::decode`] materialises it for the collect routes,
/// which keep their whole-Vec `decode` API. The bytes written are exactly
/// [`Lzma2Coder::decode`]'s: same decode internals, same chunk walk, same
/// accept/reject behaviour and error classes (a decode failure surfaces as
/// a `Coder` error; a target write failure as the engine's io error).
///
/// Returns the total decoded length.
/// The folder-declared output meter (`meter_total`): the chunk-grammar gate
/// refuses a chunk whose declared unpacked output passes the folder's
/// declared stream total (round-22 B4, measured vs both 7zz builds); the
/// bounded per-member caller passes the folder's real total while its walk
/// bound stays the member's byte span. Everything else = the natural walk.
pub(crate) fn decode_lzma2_fragments(
    packed: &[u8],
    props_byte: u8,
    unpack_size: u64,
    fragment: &mut dyn FnMut(u64, &[u8]) -> SevenZippyResult<()>,
) -> SevenZippyResult<usize> {
    decode_lzma2_fragments_metered(packed, props_byte, unpack_size, unpack_size, fragment)
}

/// [`decode_lzma2_fragments`] with the meter split from the walk bound (the
/// bounded caller's shape: the member end walks, the folder's declared total
/// meters).
pub(crate) fn decode_lzma2_fragments_metered(
    packed: &[u8],
    props_byte: u8,
    unpack_size: u64,
    meter_total: u64,
    fragment: &mut dyn FnMut(u64, &[u8]) -> SevenZippyResult<()>,
) -> SevenZippyResult<usize> {
    struct Fan<'f> {
        fragment: &'f mut dyn FnMut(u64, &[u8]) -> SevenZippyResult<()>,
        pos: u64,
        abort: Option<SevenZippyError>,
    }

    impl std::io::Write for Fan<'_> {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            match (self.fragment)(self.pos, buf) {
                Ok(()) => {
                    self.pos += buf.len() as u64;
                    Ok(buf.len())
                }
                Err(e) => {
                    self.abort = Some(e);
                    Err(std::io::Error::other("extract target write failed"))
                }
            }
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    let mut fan = Fan {
        fragment,
        pos: 0,
        abort: None,
    };
    let res = lazippier::decode::decode_7z_streaming_declared(
        packed,
        &[props_byte],
        unpack_size,
        meter_total.max(unpack_size),
        &mut fan,
    );
    match fan.abort.take() {
        Some(e) => Err(e),
        None => {
            res.map_err(|e| SevenZippyError::Coder(Box::new(e)))?;
            Ok(fan.pos as usize)
        }
    }
}

// ── dict-reset block fan-out (7ZIPPY_BLOCK_DECODE) ────────────────────────────
//
// The batch decode routes fan folder jobs across workers (read.rs), but the
// LZMA2 chunk walk inside a folder is single-threaded: a wide solid folder
// (one 7zz-written block, or any chunked folder) leaves the worker idle on
// the folder's serial tail. LZMA2's dict-reset chunks (`0xE0`/`0x01`) make
// the stream decodable in independent blocks — each block restarts the
// dict, the window position and the probability state from its own chunks
// (the reference decoder's NEW BLOCK, C/Lzma2Dec.c) — so block-granular
// fan-out is byte-identical by construction and by test.

/// One dict-reset block span from an LZMA2 chunk scan.
///
/// Chunk-header layout per `Lzma2Dec::UpdateState`: uncompressed chunk =
/// `<control><2B BE size-1><payload>`; LZMA chunk =
/// `<control><2B BE unpack-1><2B BE pack-1>[props byte iff control & 0x40]`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Lzma2BlockSpan {
    /// [start, end) byte span inside the folder's packed LZMA2 stream.
    pub packed_start: usize,
    pub packed_end: usize,
    /// Output span inside the folder's unpacked stream.
    pub out_start: usize,
    pub out_len: usize,
}

/// Whether the block-granular decode fan-out is engaged.
pub(crate) fn block_decode_enabled() -> bool {
    std::env::var_os("7ZIPPY_BLOCK_DECODE").is_some_and(|v| !v.is_empty())
}

/// Potential dict-reset blocks of one LZMA2 stream, or `None` when the
/// stream does not decompose (a caller falls back to the serial decode
/// rather than shipping a partially-scanned plan).
pub(crate) fn scan_lzma2_dict_reset_blocks(
    stream: &[u8],
    unpack_total: usize,
) -> Option<Vec<Lzma2BlockSpan>> {
    // A zero-output stream (just the 0x00 marker) has no blocks to cut.
    if unpack_total == 0 {
        return None;
    }
    let mut blocks = Vec::new();
    let mut i = 0usize;
    let mut open_start: Option<usize> = None;
    let mut out_base = 0usize;
    let mut out_pos = 0usize;
    while i < stream.len() {
        let c = stream[i];
        if c == 0x00 {
            break;
        }
        if c >= 0xE0 || c == 0x01 {
            if let Some(s) = open_start.take() {
                blocks.push(Lzma2BlockSpan {
                    packed_start: s,
                    packed_end: i,
                    out_start: out_base,
                    out_len: out_pos - out_base,
                });
            }
            open_start = Some(i);
            out_base = out_pos;
        }
        if c < 0x80 {
            if i + 2 >= stream.len() {
                return None;
            }
            let size = (((stream[i + 1] as usize) << 8) | stream[i + 2] as usize) + 1;
            if i + 3 + size > stream.len() {
                return None;
            }
            out_pos += size;
            i += 3 + size;
        } else {
            let props_byte_present = c & 0x40 != 0;
            let hdr_len: usize = if props_byte_present { 6 } else { 5 };
            if i + hdr_len > stream.len() {
                return None;
            }
            let unpack = ((((c & 0x1F) as usize) << 16)
                | ((stream[i + 1] as usize) << 8)
                | stream[i + 2] as usize)
                + 1;
            let packed = (((stream[i + 3] as usize) << 8) | stream[i + 4] as usize) + 1;
            if i + hdr_len + packed > stream.len() {
                return None;
            }
            out_pos += unpack;
            i += hdr_len + packed;
        }
    }
    let s = open_start?;
    blocks.push(Lzma2BlockSpan {
        packed_start: s,
        packed_end: i,
        out_start: out_base,
        out_len: unpack_total - out_base,
    });
    if out_pos != unpack_total {
        return None;
    }
    // Guard the arithmetic against absurd spans (usize overflow paths keep
    // the caller's serial fallback).
    for b in &blocks {
        let end = b.out_start.checked_add(b.out_len)?;
        if end > unpack_total {
            return None;
        }
    }
    Some(blocks)
}

/// Decode one dict-reset block span into its own output buffer.
///
/// The caller passes the block's own byte span (a slice that *starts* at
/// the dict-reset control) and the folder-level props byte; the walk is
/// the plain [`lazippier::decode::decode_7z`], terminated by a virtual
/// end marker once the block's declared output is produced. Errors are
/// exactly [`decode`]'s.
///
/// This is `pub(crate)` for the batch decode routes and the byte-identity
/// tests; the library API itself stays unchanged.
pub(crate) fn decode_lzma2_block(
    block_stream: &[u8],
    props_byte: u8,
    out_len: usize,
) -> SevenZippyResult<Vec<u8>> {
    let mut data = Vec::with_capacity(block_stream.len() + 1);
    data.extend_from_slice(block_stream);
    data.push(0x00);
    lazippier::decode::decode_7z(&data, &[props_byte], out_len as u64)
        .map_err(|e| SevenZippyError::Coder(Box::new(e)))
}

// ── Byte-identity tests for the dict-reset block fan-out ─────────────────────

#[cfg(test)]
mod block_identity_tests {
    use super::*;

    /// Concatenate two independently encoded LZMA2 streams (each stripped of
    /// its `0x00` end marker, one shared final marker) — a valid LZMA2 stream
    /// that decomposes into 2 dict-reset blocks. The block route must decode
    /// it byte-identically to the plain single-thread walk.
    fn two_block_stream(dict: u32) -> (Vec<u8>, u8, [usize; 2]) {
        let a: Vec<u8> = (0..200_000u32)
            .map(|i| ((i * 31 + 7) % 251) as u8)
            .collect();
        let b: Vec<u8> = (0..150_000u32)
            .map(|i| ((i * 13 + 101) % 241) as u8)
            .collect();
        let (props_a, stream_a) = lazippier::encode::encode_7z(&a, dict).unwrap();
        let (props_b, stream_b) = lazippier::encode::encode_7z(&b, dict).unwrap();
        assert_eq!(props_a, props_b, "both streams must share the props byte");
        assert_eq!(*stream_a.last().unwrap(), 0, "encoded stream ends 0x00");
        assert_eq!(*stream_b.last().unwrap(), 0, "encoded stream ends 0x00");

        let mut concat = stream_a.clone();
        concat.pop(); // strip A's end marker; B's first chunk follows
        concat.extend_from_slice(&stream_b);
        (concat, props_a[0], [a.len(), b.len()])
    }

    #[test]
    fn scan_cuts_two_dict_reset_blocks() {
        let (stream, props, lens) = two_block_stream(1 << 20);
        let total = lens.iter().sum::<usize>();
        let runs = scan_lzma2_dict_reset_blocks(&stream, total).expect("scan succeeds");
        assert_eq!(runs.len(), 2, "the two source streams are the two blocks");
        assert_eq!(runs[0].out_len, lens[0]);
        assert_eq!(runs[1].out_len, lens[1]);
        assert_eq!(runs[0].out_start, 0);
        assert_eq!(runs[1].out_start, lens[0]);
        // spans partition the byte stream exactly
        assert_eq!(runs[0].packed_start, 0);
        assert_eq!(runs[1].packed_start, runs[0].packed_end);
        assert!(runs[1].packed_end < stream.len(), "end marker excluded");

        // plain single-thread decode of the concatenation must reproduce both
        let plain = lazippier::decode::decode_7z(&stream, &[props], total as u64).unwrap();
        assert_eq!(plain.len(), total);

        // and the block route decodes each span byte-identically
        let first = decode_lzma2_block(
            &stream[runs[0].packed_start..runs[0].packed_end],
            props,
            runs[0].out_len,
        )
        .unwrap();
        assert_eq!(first, &plain[..runs[0].out_len]);
        let second = decode_lzma2_block(
            &stream[runs[1].packed_start..runs[1].packed_end],
            props,
            runs[1].out_len,
        )
        .unwrap();
        assert_eq!(second, &plain[runs[0].out_len..]);
    }

    #[test]
    fn scan_declines_truncated_stream() {
        let (stream, _, lens) = two_block_stream(1 << 20);
        let total = lens.iter().sum::<usize>();
        // cut inside the second block's payload: the scan sees a chunk whose
        // declared sizes run past the buffer and returns None, so callers
        // fall back to the plain route instead of trusting a partial frame.
        assert!(scan_lzma2_dict_reset_blocks(&stream[..stream.len() - 100], total).is_none());
    }

    /// An uncompressed-chunk block start (`0x01`, the encoder's escape for
    /// incompressible data) also cuts blocks; the block route honours it.
    #[test]
    fn scan_supports_uncompressed_block_start() {
        let data: Vec<u8> = (0..1200u32).map(|i| (i % 251) as u8).collect();
        // control 0x01 (dict reset), big-endian size-1, payload, end marker
        let mut stream = vec![0x01];
        stream.extend((data.len() as u16 - 1).to_be_bytes());
        stream.extend_from_slice(&data);
        let tail: Vec<u8> = (0..800u32).map(|i| ((i * 7) % 199) as u8).collect();
        let (props, tail_stream) = lzma_rust2_tail(&tail);
        let stream = {
            let mut s = stream;
            s.extend_from_slice(&tail_stream[..tail_stream.len() - 1]);
            s.push(0x00);
            s
        };
        let total = data.len() + tail.len();
        let runs = scan_lzma2_dict_reset_blocks(&stream, total).expect("scan succeeds");
        assert_eq!(runs.len(), 2);
        assert_eq!(runs[0].out_len, data.len());
        assert_eq!(runs[1].out_len, tail.len());

        let plain = lazippier::decode::decode_7z(&stream, &props, total as u64).unwrap();
        let via_blocks: Vec<u8> = runs
            .iter()
            .map(|r| {
                decode_lzma2_block(&stream[r.packed_start..r.packed_end], props[0], r.out_len)
                    .unwrap()
            })
            .collect::<Vec<Vec<u8>>>()
            .concat();
        assert_eq!(via_blocks, plain);
    }

    /// Encode `input` through lazippier at a 64 KiB dict (fixture encoder).
    fn lzma_rust2_tail(input: &[u8]) -> (Vec<u8>, Vec<u8>) {
        lazippier::encode::encode_7z(input, 1 << 16).unwrap()
    }
}
