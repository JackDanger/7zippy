//! Method-ID → `Box<dyn Coder>` dispatch.
//!
//! This is the single place where codec sub-crates plug in. Currently the
//! Copy and LZMA coders are wired. All others return
//! `SevenZippyError::MissingCoder` (or `SevenZippyError::UnsupportedMethod`
//! for completely unknown method IDs).

use crate::container::{Coder as CoderMeta, MethodId};
use crate::error::{SevenZippyError, SevenZippyResult};
use crate::pipeline::{Coder, CopyCoder};

/// Return a `Box<dyn Coder>` for the given 7z coder metadata.
///
/// The full `CoderMeta` is taken (not just the `MethodId`) so that coders with
/// codec-specific properties (e.g. LZMA's 5-byte props) can read them.
///
/// # Errors
///
/// - [`SevenZippyError::MissingCoder`] — the codec is known but its feature flag is
///   disabled for this build.
/// - [`SevenZippyError::UnsupportedMethod`] — the method ID is not recognised at all.
///
/// The coder-visible props-shape band (round-18 B2): a props blob whose
/// width the coder cannot accept refuses the method with 7zz's Unsupported
/// Method class at the dispatch entry, BEFORE any decode route runs, so
/// the zero-byte-fold/CRC face cannot surface through the valid-ID door.
/// Measured by `/tmp/e18/props18.py` against 7zz 23.01 + 25.01: the Copy,
/// Deflate, Deflate64, BZip2, BCJ2 and AES family takes no props blob at
/// all; Delta, PPMd and LZMA2 take exactly one byte; LZMA takes exactly
/// the five-byte props+dict record. Semantic violations inside a
/// well-formed blob (the LZMA lc/lp/pb splits, the r14/r15 family; the
/// AES cycle band) keep their own decode-side classes. The BCJ filters'
/// zero-or-four band and the LZMA1 byte-band live in the dispatch arms
/// (round-14/15/17).
pub fn dispatch_props_are_foreign(method_id: &[u8], props: &[u8]) -> bool {
    match method_id {
        [0x00]                                    // Copy
        | [0x04, 0x01, 0x08]                      // Deflate
        | [0x04, 0x01, 0x09]                      // Deflate64
        | [0x04, 0x02, 0x02]                      // BZip2
        | [0x03, 0x03, 0x01, 0x1B]                // BCJ2
            => !props.is_empty(),
        // The one-byte/blob families: an EMPTY blob stays the constructor's
        // own default-distance shape (the pre-band behavior); a NON-empty
        // blob at a foreign width is the measured B2 rejection set.
        [0x03] | [0x21] => {
            !props.is_empty() && props.len() != 1
        } // Delta / LZMA2
        [0x03, 0x04, 0x01] => {
            !props.is_empty() && props.len() != 5
        } // PPMd (order + 4-byte mem, the layer2/4 shapes)
        [0x03, 0x01, 0x01] => {
            !props.is_empty() && props.len() != 5 && props.len() != 13
        } // LZMA (5 = props+dict; 13 = the extended blob, 7zz accepts both)
        _ => false,
    }
}

pub fn coder_for(coder_meta: &CoderMeta) -> SevenZippyResult<Box<dyn Coder>> {
    let m = coder_meta.method_id.0.as_slice();
    if dispatch_props_are_foreign(m, &coder_meta.properties) {
        return Err(SevenZippyError::unsupported_method(
            coder_meta.method_id.0.clone(),
        ));
    }
    match m {
        // Zero-length method id (coder flag byte 0x00): 7zz reads and decodes
        // this as Copy, so honor it (adversarial parity: 7zz accepts, the
        // dispatch used to say "unsupported method []").
        [] => Ok(Box::new(CopyCoder)),
        [0x00] => Ok(Box::new(CopyCoder)),

        // ── Swap2 / Swap4 byte-order filters ────────────────────────────────
        [0x02, 0x03, 0x02] => Ok(Box::new(crate::pipeline::SwapCoder::new(2))),
        [0x02, 0x03, 0x04] => Ok(Box::new(crate::pipeline::SwapCoder::new(4))),

        // ── LZMA — feature-gated ────────────────────────────────────────────
        [0x03, 0x01, 0x01] => {
            #[cfg(feature = "lzma")]
            {
                use crate::pipeline::lzma::LzmaCoder;
                Ok(Box::new(LzmaCoder::with_props(
                    coder_meta.properties.clone(),
                )))
            }
            #[cfg(not(feature = "lzma"))]
            {
                Err(SevenZippyError::missing_coder("LZMA"))
            }
        }

        // ── Deflate — feature-gated ─────────────────────────────────────────
        [0x04, 0x01, 0x08] => {
            #[cfg(feature = "deflate")]
            {
                use crate::pipeline::deflate::DeflateCoder;
                Ok(Box::new(DeflateCoder))
            }
            #[cfg(not(feature = "deflate"))]
            {
                Err(SevenZippyError::missing_coder("Deflate"))
            }
        }

        // ── Deflate64 — feature-gated (decode-only) ─────────────────────────────
        //    64 KiB sliding-window variant; no good Rust encoder exists.
        [0x04, 0x01, 0x09] => {
            #[cfg(feature = "deflate64")]
            {
                use crate::pipeline::deflate64::Deflate64Coder;
                Ok(Box::new(Deflate64Coder))
            }
            #[cfg(not(feature = "deflate64"))]
            {
                Err(SevenZippyError::missing_coder("Deflate64"))
            }
        }

        // ── BZip2 — feature-gated ───────────────────────────────────────────
        [0x04, 0x02, 0x02] => {
            #[cfg(feature = "bzip2")]
            {
                use crate::pipeline::bzip2::Bzip2Coder;
                Ok(Box::new(Bzip2Coder))
            }
            #[cfg(not(feature = "bzip2"))]
            {
                Err(SevenZippyError::missing_coder("BZip2"))
            }
        }

        // ── Delta filter — feature-gated ────────────────────────────────────
        [0x03] => {
            #[cfg(feature = "delta")]
            {
                use crate::pipeline::delta::DeltaCoder;
                DeltaCoder::from_props(&coder_meta.properties)
                    .map(|c| Box::new(c) as Box<dyn Coder>)
            }
            #[cfg(not(feature = "delta"))]
            {
                Err(SevenZippyError::missing_coder("Delta"))
            }
        }

        // ── PPMd — feature-gated ────────────────────────────────────────────
        [0x03, 0x04, 0x01] => {
            #[cfg(feature = "ppmd")]
            {
                use crate::pipeline::ppmd::PpmdCoder;
                PpmdCoder::from_props(&coder_meta.properties).map(|c| Box::new(c) as Box<dyn Coder>)
            }
            #[cfg(not(feature = "ppmd"))]
            {
                Err(SevenZippyError::missing_coder("PPMd"))
            }
        }

        // ── BCJ family filters — feature-gated ─────────────────────────────
        // The BCJ props band (round-17 K1, measured): 7zz builds its BCJ
        // filters with EMPTY props or a 4-byte start offset —
        // `-m0=bcj:x=<off>` refuses on the WRITER side of both builds,
        // and the a9 rows kept LZMA-family props blobs (5-6+ B) on BCJ
        // IDs which 7zz refuses the method for at decode (`Unsupported
        // Method`). Ours raises that class before the arch builder reads
        // the blob; the 0-or-4 band stays the archive grammar's own law
        // (the offset shape decodes; the shorter/other blobs refuse
        // inside the coder with the shape-named lie class).
        [0x03, 0x03, 0x01, 0x03]
        | [0x03, 0x03, 0x02, 0x05]
        | [0x03, 0x03, 0x04, 0x01]
        | [0x03, 0x03, 0x05, 0x01]
        | [0x03, 0x03, 0x07, 0x01]
        | [0x03, 0x03, 0x08, 0x05]
            if !(coder_meta.properties.is_empty() || coder_meta.properties.len() == 4) =>
        {
            Err(SevenZippyError::unsupported_method(
                coder_meta.method_id.0.clone(),
            ))
        }
        #[cfg(feature = "bcj")]
        [0x03, 0x03, 0x01, 0x03] => {
            use crate::pipeline::bcj::{BcjArch, BcjCoder};
            BcjCoder::from_arch_props(BcjArch::X86, &coder_meta.properties)
                .map(|c| Box::new(c) as Box<dyn Coder>)
        }
        #[cfg(feature = "bcj")]
        [0x03, 0x03, 0x02, 0x05] => {
            use crate::pipeline::bcj::{BcjArch, BcjCoder};
            BcjCoder::from_arch_props(BcjArch::PowerPc, &coder_meta.properties)
                .map(|c| Box::new(c) as Box<dyn Coder>)
        }
        #[cfg(feature = "bcj")]
        [0x03, 0x03, 0x04, 0x01] => {
            use crate::pipeline::bcj::{BcjArch, BcjCoder};
            BcjCoder::from_arch_props(BcjArch::Ia64, &coder_meta.properties)
                .map(|c| Box::new(c) as Box<dyn Coder>)
        }
        #[cfg(feature = "bcj")]
        [0x03, 0x03, 0x05, 0x01] => {
            use crate::pipeline::bcj::{BcjArch, BcjCoder};
            BcjCoder::from_arch_props(BcjArch::Arm, &coder_meta.properties)
                .map(|c| Box::new(c) as Box<dyn Coder>)
        }
        #[cfg(feature = "bcj")]
        [0x03, 0x03, 0x07, 0x01] => {
            use crate::pipeline::bcj::{BcjArch, BcjCoder};
            BcjCoder::from_arch_props(BcjArch::ArmThumb, &coder_meta.properties)
                .map(|c| Box::new(c) as Box<dyn Coder>)
        }
        #[cfg(feature = "bcj")]
        [0x03, 0x03, 0x08, 0x05] => {
            use crate::pipeline::bcj::{BcjArch, BcjCoder};
            BcjCoder::from_arch_props(BcjArch::Sparc, &coder_meta.properties)
                .map(|c| Box::new(c) as Box<dyn Coder>)
        }
        // BCJ2 outside its dedicated route's shapes: the route accepts the
        // bare four-stream folders and BCJ2-over-LZMA2 order configs before
        // `coder_for` is consulted (bcj2 ships enabled; the SHAPE decides).
        // 7zz classes a BCJ2 coder it cannot serve in this position as
        // `Unsupported Method` (round-17 K1: thearme invalid-argument text
        // fell outside the streaming gate's UnsupportedMethod arm, so BCJ2
        // forges rode the zero fold as CRC-FAILED).
        [0x03, 0x03, 0x01, 0x1B] => Err(SevenZippyError::unsupported_method(
            coder_meta.method_id.0.clone(),
        )),
        // The six real BCJ filters dispatch above under `feature = "bcj"`;
        // with the feature off they keep the feature-gate wording family
        // ("recognised but not enabled", the same class every gated codec
        // raises with the feature off). An unknown `03 03 ..` ID is NOT a
        // family member — 7zz classes it `Unsupported Method` at decode
        // (round-17 K1: the prior catch-all returned MissingCoder, whose
        // fall-through let unknown IDs ride the zero fold as corrupt
        // folders — the round-15 H2 symptom on the `03 03`-prefixed
        // shapes).
        #[cfg(not(feature = "bcj"))]
        [0x03, 0x03, 0x01, 0x03]
        | [0x03, 0x03, 0x02, 0x05]
        | [0x03, 0x03, 0x04, 0x01]
        | [0x03, 0x03, 0x05, 0x01]
        | [0x03, 0x03, 0x07, 0x01]
        | [0x03, 0x03, 0x08, 0x05] => Err(SevenZippyError::missing_coder("BCJ family")),
        [0x03, 0x03, ..] => Err(SevenZippyError::unsupported_method(
            coder_meta.method_id.0.clone(),
        )),

        // ── LZMA2 — feature-gated ───────────────────────────────────────────
        [0x21] => {
            #[cfg(feature = "lzma2")]
            {
                use crate::pipeline::lzma2::Lzma2Coder;
                Lzma2Coder::with_props(coder_meta.properties.clone())
                    .map(|c| Box::new(c) as Box<dyn Coder>)
            }
            #[cfg(not(feature = "lzma2"))]
            {
                Err(SevenZippyError::missing_coder("LZMA2"))
            }
        }
        // AES never dispatches as a Box<dyn Coder> from this table: without a
        // password the folder routes are rejected upstream (decode_folder's
        // EncryptedContent), and pipeline::decode_folder_with_password swaps
        // in aes_folder::AesDecryptCoder for AES coders before dispatch.
        [0x06, 0xF1, 0x07, 0x01] => Err(SevenZippyError::missing_coder("AES+SHA-256")),

        _ => Err(SevenZippyError::unsupported_method(
            coder_meta.method_id.0.clone(),
        )),
    }
}

/// Return a `Box<dyn Coder>` for the given 7z method ID with empty properties.
///
/// Convenience wrapper for callers that only have a `MethodId` (e.g. tests).
pub fn coder_for_method(method_id: &MethodId) -> SevenZippyResult<Box<dyn Coder>> {
    let meta = CoderMeta {
        method_id: method_id.clone(),
        num_in_streams: 1,
        num_out_streams: 1,
        properties: Vec::new(),
    };
    coder_for(&meta)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copy_coder_dispatches() {
        let coder = coder_for_method(&MethodId::copy()).unwrap();
        let data = b"test data";
        let encoded = coder.encode(data).unwrap();
        let decoded = coder.decode(&encoded, data.len() as u64).unwrap();
        assert_eq!(decoded, data);
    }

    #[cfg(not(feature = "lzma2"))]
    #[test]
    fn lzma2_is_missing_without_feature() {
        let result = coder_for_method(&MethodId::lzma2());
        assert!(matches!(result, Err(SevenZippyError::MissingCoder { .. })));
    }

    #[test]
    fn unknown_method_is_unsupported() {
        let unknown = MethodId(vec![0xDE, 0xAD, 0xBE, 0xEF]);
        let result = coder_for_method(&unknown);
        assert!(matches!(
            result,
            Err(SevenZippyError::UnsupportedMethod { .. })
        ));
    }

    #[cfg(feature = "lzma")]
    #[test]
    fn lzma_coder_dispatches() {
        // Standard LZMA props: props_byte=0x5D, dict_size=1MiB
        let props = vec![0x5D, 0x00, 0x00, 0x10, 0x00];
        let meta = CoderMeta {
            method_id: MethodId::lzma(),
            num_in_streams: 1,
            num_out_streams: 1,
            properties: props,
        };
        let coder = coder_for(&meta).unwrap();
        let input = b"hello LZMA world";
        let encoded = coder.encode(input).unwrap();
        let decoded = coder.decode(&encoded, input.len() as u64).unwrap();
        assert_eq!(decoded, input);
    }
}
