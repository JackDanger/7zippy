//! LZMA coder — delegates to the `lazippy` sub-crate (Phase 1 wrapper).
//!
//! The 7z LZMA coder properties are 5 bytes:
//!   [props_byte(1)] [dict_size_le32(4)]
//!
//! These are stored in the `Coder.properties` field of the archive metadata and
//! must be written back when building archives.

use crate::container::MethodId;
use crate::error::{SevenZippyError, SevenZippyResult};
use crate::pipeline::Coder;

/// Default dictionary size for encoding (1 MiB — small enough to be fast in tests).
const DEFAULT_DICT_SIZE: u32 = 1 << 20;

/// LZMA coder backed by lazippy (lzma-rust2 under the hood).
pub struct LzmaCoder {
    /// The 5-byte properties blob: [props_byte(1)] [dict_size_le32(4)].
    /// Supplied when decoding (read from archive); computed when encoding.
    props: Option<Vec<u8>>,
    /// Dictionary size used when encoding.
    dict_size: u32,
}

impl LzmaCoder {
    /// Create a coder for encoding with the default properties.
    pub fn new() -> Self {
        Self::with_dict_size(DEFAULT_DICT_SIZE)
    }

    /// Create a coder for encoding with an explicit dictionary size.
    pub fn with_dict_size(dict_size: u32) -> Self {
        Self {
            props: None,
            dict_size,
        }
    }

    /// Create a coder for decoding, supplying the stored 5-byte properties.
    pub fn with_props(props: Vec<u8>) -> Self {
        Self {
            props: Some(props),
            dict_size: DEFAULT_DICT_SIZE,
        }
    }
}

impl Default for LzmaCoder {
    fn default() -> Self {
        Self::new()
    }
}

impl Coder for LzmaCoder {
    fn decode(&self, packed: &[u8], unpacked_size: u64) -> SevenZippyResult<Vec<u8>> {
        // The round-10 C2 fix routes the flat LZMA1 decode through the
        // streamed walk: the streamed entry enforces the stream's own end
        // rule (7zz's finish check) which the whole-slice API accepted the
        // late-tail corruption with rc=0. The fragments fold back into one
        // buffer — the flat routes' whole-Vec shape is intact; only the
        // strictness moves to the walk that enforces it.
        let props = self.props.as_deref().unwrap_or(&[]);
        let mut sink: Vec<u8> = Vec::with_capacity(unpacked_size.min(1 << 28) as usize);
        decode_lzma1_fragments(
            packed,
            props,
            unpacked_size,
            &mut |_pos: u64, frag: &[u8]| {
                sink.extend_from_slice(frag);
                Ok(())
            },
        )?;
        Ok(sink)
    }

    fn encode(&self, unpacked: &[u8]) -> SevenZippyResult<Vec<u8>> {
        let (_props_blob, compressed) =
            lazippy::encode::encode_7z(unpacked, self.dict_size).map_err(SevenZippyError::from)?;
        Ok(compressed)
    }

    fn method_id(&self) -> MethodId {
        MethodId::lzma()
    }

    fn properties(&self) -> Vec<u8> {
        // When we have stored props (decode path) return them unchanged.
        if let Some(p) = &self.props {
            return p.clone();
        }
        // Encoding path: generate default 5-byte props blob.
        // Standard LZMA defaults: lc=3, lp=0, pb=2
        // props_byte = (pb*5 + lp)*9 + lc = (2*5)*9 + 3 = 93 = 0x5D
        const PROPS_BYTE: u8 = (2 * 5) * 9 + 3; // lc=3, lp=0, pb=2
        let mut props = Vec::with_capacity(5);
        props.push(PROPS_BYTE);
        props.extend_from_slice(&self.dict_size.to_le_bytes());
        props
    }
}

/// ── The streamed LZMA1 fragment walk (the round-10 C3 salvage) ────────────
///
/// The LZMA1 coder's props-refusal gate (the round-15 H2 + the round-16
/// streamed-route completion): 7zz's own LZMA1 decoder raises
/// `SZ_ERROR_UNSUPPORTED` on an unrepresentable props byte (>= 225) and
/// the CLI prints the `Unsupported Method : <name>` class on `x`/`t`.
/// Ours raises the same error family HERE, at the error construction
/// site, before the decode path — the CLI's refusal-only branch carries
/// it on both verbs and the CRC-FAILED tail never appears on these rows.
pub(crate) fn refuse_unsupported_lzma1_props(props: &[u8]) -> SevenZippyResult<()> {
    if let Some(b) = props.first() {
        if u32::from(*b) > (4 * 5 + 4) * 9 + 8 {
            return Err(SevenZippyError::unsupported_method(MethodId::lzma().0));
        }
    }
    Ok(())
}

/// The 7z LZMA coder's decode entry on the whole-folder routes materialises
/// the folder in full (lzma-rust2's own whole-slice API). A failing-solid
/// LZMA1 folder under it delivers nothing where the banked failing-run
/// shapes land 7zz's prefix files. The streamed walk reuses the streamed
/// LZMA2 machinery's shape: one fragment per dictionary-window chunk, fanned
/// into the member targets as the walk decodes — the corrupt run stops at
/// the same strict tail the round-9 guards fire at, with 7zz's delivered
/// bytes already in the member targets, and the flat/collect routes keep
/// their whole-Vec `decode` API.
pub(crate) fn decode_lzma1_fragments(
    packed: &[u8],
    props: &[u8],
    unpack_size: u64,
    fragment: &mut dyn FnMut(u64, &[u8]) -> SevenZippyResult<()>,
) -> SevenZippyResult<usize> {
    refuse_unsupported_lzma1_props(props)?;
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
    let props_byte = props.first().copied().unwrap_or(0);
    // The LZMA1 dict-size normalization (round-15 H1): the raw field goes
    // through lazippier's `lzma1_window_size` verbatim — the reference
    // clamp (the 4096 floor; `0` = the Data Error refusal) lives there so
    // both the flat and the streamed walks share the semantics.
    let raw_dict = props
        .get(1..5)
        .map(|d| u32::from_le_bytes([d[0], d[1], d[2], d[3]]))
        .unwrap_or(0);
    let dict_len = lazippier::decode::lzma1_window_size(raw_dict)
        .map_err(|e| SevenZippyError::Coder(Box::new(e)))?;
    let res = lazippier::decode::decode_lzma1_streaming(
        packed,
        props_byte,
        dict_len,
        unpack_size,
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
