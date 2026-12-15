//! Deflate coder — raw DEFLATE (no gzip/zlib header) via `gzippy` 1.1.
//!
//! 7z's Deflate codec (method ID `[0x04, 0x01, 0x08]`) stores a raw DEFLATE
//! bitstream with no wrapper headers. The `gzippy` crate's
//! `deflate_encode`/`deflate_decode` functions operate on exactly this format.
//!
//! Compression level 12 is used for encoding. The census's deflate lane pins
//! 7zz at its own strongest honest raw-deflate spec (`-m0=deflate -mx=9`);
//! the matched pair measured there (2026-12-12 audit, 29 census members,
//! 7zz 23.01/25.01 byte-identical at the pin) reads ratio 1.001 with encode
//! 0.18x — 7-Zip's deflate ladder valley-saturates by `-mx=5` (its outputs
//! for `-mx=5..9` sit within 0.1% of each other) while gzippy's level ladder
//! keeps moving: level 9 leaves us +3.4% bigger at the pin, level 10 crosses
//! parity, 12 lands the 1.001/0.18 row. `gzippy` itself is untouched (the
//! standing steer); this is the wrapper's mapping only.

use crate::container::MethodId;
use crate::error::{SevenZippyError, SevenZippyResult};
use crate::pipeline::Coder;

/// Compression level used for Deflate encode: 12 (gzippy's strongest
/// raw-DEFLATE pin; see the module doc for the measured matched-settings
/// pair against 7zz's own strongest at `-mx=9`).
const DEFLATE_LEVEL: u8 = 12;

/// Raw-DEFLATE coder backed by gzippy 0.7.
pub struct DeflateCoder;

impl Coder for DeflateCoder {
    fn decode(&self, packed: &[u8], unpacked_size: u64) -> SevenZippyResult<Vec<u8>> {
        #[cfg(feature = "deflate")]
        {
            // The folder metadata carries the member's declared size: decode
            // straight into an exactly-sized buffer (gzippy 1.1's additive
            // API) instead of the growing 4x→2x ladder a high-ratio stream
            // was paying (round-2 audit: 7 restarts, ~1.6x peak on 64 MB).
            // An impossible/zero declaration falls back to the old path,
            // which enforces the caller's length contract afterward.
            //
            // The declared arm rides the deliver-then-error surface (round
            // 24, the last-byte file-set foot): on a corrupted stream end
            // the model's produced prefix still lands (7zz's rc=2 face —
            // both builds deliver the produced bytes then refuse), and the
            // folder CRC gate turns the end-state inconsistency into the
            // nonzero rc. The measured triangle (7zippy PR #183's
            // last-byte report + the round-24 24-position row):
            // 10/24 rows held rc=1 + empty output where both 7zz builds
            // delivered the member; this surface closes that file-set gap.
            let declared = usize::try_from(unpacked_size).ok();
            match declared {
                Some(n) if 0 < n && n <= (1 << 31) => gzippy::decompress_raw_declared(packed, n)
                    .map_err(|e| SevenZippyError::Coder(Box::new(e))),
                _ => {
                    gzippy::deflate_decode(packed).map_err(|e| SevenZippyError::Coder(Box::new(e)))
                }
            }
        }
        #[cfg(not(feature = "deflate"))]
        {
            let _ = unpacked_size;
            Err(SevenZippyError::missing_coder("Deflate"))
        }
    }

    fn encode(&self, unpacked: &[u8]) -> SevenZippyResult<Vec<u8>> {
        #[cfg(feature = "deflate")]
        {
            gzippy::deflate_encode(unpacked, DEFLATE_LEVEL)
                .map_err(|e| SevenZippyError::Coder(Box::new(e)))
        }
        #[cfg(not(feature = "deflate"))]
        {
            Err(SevenZippyError::missing_coder("Deflate"))
        }
    }

    fn method_id(&self) -> MethodId {
        MethodId::deflate()
    }

    fn properties(&self) -> Vec<u8> {
        // Deflate has no codec-specific properties in 7z.
        Vec::new()
    }
}

/// The deliver-then-error pairing for the flat-folder salvage (round-24,
/// the last-byte file-set foot): the model's produced prefix plus the
/// end-state failure. 7zz's rc=2 face lands the produced bytes, then the
/// run refuses — this hands the salvage route the same pair (the plan's
/// fan delivers, the caller keeps rc nonzero). Measured: 10/24 last-byte
/// triangle rows held rc=1-empty where both 7zz builds delivered the
/// member; the strict [`DeflateCoder::decode`]-path surface above is the
/// whole-folder route's first call and this helper is the salvage face.
#[cfg(feature = "deflate")]
pub(crate) fn decode_deflate_outcome(
    packed: &[u8],
    unpacked_size: u64,
) -> (Vec<u8>, Option<SevenZippyError>) {
    let declared = usize::try_from(unpacked_size).ok();
    if let Some(n) = declared.filter(|n| 0 < *n && *n <= (1 << 31)) {
        let outcome = gzippy::decompress_raw_declared_outcome(packed, n);
        let failure = outcome.failed.map(|e| SevenZippyError::Coder(Box::new(e)));
        return (outcome.bytes, failure);
    }
    (
        Vec::new(),
        Some(SevenZippyError::Coder(Box::new(std::io::Error::other(
            "declared deflate size invalid",
        )))),
    )
}
