//! The `Coder` trait that every codec implements.

use crate::container::MethodId;
use crate::error::SevenZippyResult;

/// A coder converts a packed byte slice into an unpacked byte slice, or vice versa.
///
/// 7z folders are pipelines of coders; the `Coder` trait abstracts each stage.
/// Most coders are 1-in/1-out; complex coders (BCJ2) are wired up via a multi-stream
/// folder with bonds.
pub trait Coder: Send + Sync {
    /// Decode `packed` → unpacked bytes. `unpacked_size` is the spec-declared
    /// output size (for sanity-checking and pre-allocation).
    fn decode(&self, packed: &[u8], unpacked_size: u64) -> SevenZippyResult<Vec<u8>>;

    /// Decode a borrowed packed slice — the container's bytes
    /// (`eval_coder`'s packed-stream input). The default is exactly
    /// [`Coder::decode`]; the walk calls it *without* first copying the
    /// container's slice into an owned `Vec` (`decode_owned`'s shape), a
    /// copy a compressor cannot reuse — its input size is not its output
    /// size. In-place filters fed by a packed stream still take that copy,
    /// now inside [`Coder::decode`].
    fn decode_slice(&self, packed: &[u8], unpacked_size: u64) -> SevenZippyResult<Vec<u8>> {
        self.decode(packed, unpacked_size)
    }

    /// Decode an owned input buffer. Filters that transform in place
    /// (BCJ, Copy) override this to reuse `packed` as the output and skip the
    /// full-stream copy `decode(&[u8]) -> Vec` forces; every other coder
    /// keeps the default, which is exactly `decode`.
    fn decode_owned(&self, packed: Vec<u8>, unpacked_size: u64) -> SevenZippyResult<Vec<u8>> {
        self.decode(&packed, unpacked_size)
    }

    /// Encode `unpacked` → packed bytes. The packed size is whatever the coder
    /// produces; the caller records it as the folder's pack_size.
    fn encode(&self, unpacked: &[u8]) -> SevenZippyResult<Vec<u8>>;

    /// The 7z method ID this coder advertises (returned to the container writer
    /// when building the `Coder` metadata record).
    fn method_id(&self) -> MethodId;

    /// Codec-specific properties byte blob (e.g. LZMA's 5-byte props). Empty for Copy.
    fn properties(&self) -> Vec<u8> {
        Vec::new()
    }

    /// Encode several files through one shared work queue when the codec
    /// has a batched route: one packed stream per input, in input order,
    /// each byte-identical to what [`Coder::encode`] produces for the same
    /// file. `None` (the default) when this coder has no batched route —
    /// the caller's per-file fan-out keeps driving plain `encode`s there.
    ///
    /// A `Some` result owns the whole CPU budget the caller would have
    /// spent on file fan-out (the worker count is the codec's queue's
    /// business — xzippy's chunk-parallel knob), so the caller must not run
    /// fan-out jobs beside this call.
    fn encode_all(&self, _unpacked: &[&[u8]]) -> Option<SevenZippyResult<Vec<Vec<u8>>>> {
        None
    }
}
