//! BZip2 coder — delegates to the `bzippy2` sub-crate (Phase 1 wrapper).
//!
//! 7z's BZip2 codec (method ID `[0x04, 0x02, 0x02]`) stores a standard BZip2
//! bitstream. No codec-specific properties blob is needed.

use crate::container::MethodId;
use crate::error::{SevenZippyError, SevenZippyResult};
use crate::pipeline::Coder;

/// BZip2 coder backed by bzippy2 (bzip2 crate under the hood).
pub struct Bzip2Coder;

impl Coder for Bzip2Coder {
    fn decode(&self, packed: &[u8], _unpacked_size: u64) -> SevenZippyResult<Vec<u8>> {
        bzippy2::decode(packed).map_err(|e| SevenZippyError::Coder(Box::new(e)))
    }

    fn encode(&self, unpacked: &[u8]) -> SevenZippyResult<Vec<u8>> {
        // Use compression level 6 (good balance of speed/ratio, matches 7zz default).
        bzippy2::encode(unpacked, 6).map_err(|e| SevenZippyError::Coder(Box::new(e)))
    }

    fn method_id(&self) -> MethodId {
        MethodId::bzip2()
    }

    fn properties(&self) -> Vec<u8> {
        // BZip2 has no codec-specific properties in 7z.
        Vec::new()
    }
}

/// Streamed decode into extraction targets: decode `packed` and hand every
/// engine-level decoded block to `fragment` with its folder-output offset,
/// in stream order. The engine never holds the folder output (memory stays
/// at block-window scale — the whole-Vec route materialises it for the
/// collect routes, which keep their `decode` API), and the bytes written
/// are exactly [`Bzip2Coder::decode`]'s: same decode internals, same
/// accept/reject behaviour and error classes (a decode failure surfaces as
/// a `Coder` error; a target write failure as the target's own error).
///
/// Returns the total decoded length.
pub(crate) fn decode_fragments(
    packed: &[u8],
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
    let res = bzippy2::decode_streaming(packed, &mut fan);
    match fan.abort.take() {
        Some(e) => Err(e),
        None => {
            res.map_err(|e| SevenZippyError::Coder(Box::new(e)))?;
            Ok(fan.pos as usize)
        }
    }
}
