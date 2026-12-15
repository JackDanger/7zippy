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
/// only-absent-or-empty band and the LZMA1 byte-band live in the dispatch
/// arms (round-14/15/17), measured per the round-19 sweep.
pub fn dispatch_props_are_foreign(method_id: &[u8], props: &[u8]) -> bool {
    // The measured arm table (the round-19 props sweep, /tmp/e19/table.out,
    // 7zz 23.01 + 25.01 row-for-row; every family x absent/empty/foreign/
    // oversized/undersized/value-invalid):
    //   Copy / Deflate / Deflate64 / BZip2 / Swap2 / Swap4: any NON-empty
    //     blob = foreign (7zz = Unsupported; the empty/absent = both rc=0).
    //   Delta: exactly one byte, ANY value (the byte is the distance;
    //     a foreign distance diverges the decoded bytes at parity — the
    //     CRC class both engines raise together; absent/empty and every
    //     other width = UNSUP).
    //   LZMA2: exactly one byte (7zz = UNSUP for absent/empty and
    //     for any width-1 byte >= 0x29 through 0xff — the measured 0x29
    //     boundary; 0x00..=0x28 decode).
    //   PPMd: exactly the 5-byte rec (absent/empty/other widths = UNSUP),
    //     and the value gate: the order byte > 64 refuses UNSUP (R3).
    //   LZMA: the absent/empty blob = UNSUP; the {1,2,3,4}-byte widths =
    //     UNSUP (undersized); 5+ carries the lc/lp/pb decode (5 = the
    //     canonical record, 13 = the r3-era stored extension, and the
    //     R4 rows: 7zz accepts the 6-12/14-20 trailing-zero extensions as
    //     rc=0 decodes of the fixed props — the rc-parity = the lzma.rs
    //     decoder's own verdict ride, never the UNSUP class).
    //   BCJ: any props RECORD = foreign — both 7zz builds accept only the
    //     absent/empty face (the measured x86 chain: 4-byte offset blobs,
    //     including offset 0, refuse UNSUP row-for-row; the chain's tail
    //     coder carries no props record on 7zz-authored archives).
    //   BCJ2: the absent/empty face ONLY (the mixer record of real 7zz
    //     `-mf=BCJ2` folders carries no props; every forged record — 1/2/4/9
    //     — refuses UNSUP row-for-row; the earlier {0-or-2} leg rode a wrong
    //     table row and diverged ours-CRC/HDR vs 7zz-UNSUP on 01 2b).
    //   AES: the blob MUST parse as the 7zAES record with cycles <= 24
    //     (the parse-band check moved here from decode_folder so the
    //     password-free runs class UNSUP identical to password runs).
    match method_id {
        [0x02, 0x03, 0x02] | [0x02, 0x03, 0x04] // Swap2 / Swap4
        | [0x00]                                 // Copy
        | [0x04, 0x01, 0x08]                     // Deflate
        | [0x04, 0x01, 0x09]                     // Deflate64
        | [0x04, 0x02, 0x02]                     // BZip2
            => !props.is_empty(),
        [0x21] => props.len() != 1 || props[0] >= 0x29,
        // Delta: the byte IS the distance — any width-1 value decodes (a
        // foreign distance rows a CRC divergence at parity, NOT UNSUP;
        // the >=0x29 gate rode the LZMA2 face and mislabeled delta
        // forges, /tmp/e19/dds_*).
        [0x03] => props.len() != 1,
        // PPMd: the width face only — 7zz refuses widths < 5 as Unsupported
        // and accepts EVERY >= 5 record (the round-20 value sweep: len 6/8/13/21
        // ride rc=0/decode faces; the r19 =5-only leg was an over-refusal).
        // The value-invalid orders and mem extents refuse at the coder
        // (7zz's Unsupported class; pppmd.rs).
        [0x03, 0x04, 0x01] => props.len() < 5,

        [0x03, 0x01, 0x01] => props.is_empty() || props.len() < 5,
        [0x03, 0x03, 0x01, 0x03]
        | [0x03, 0x03, 0x02, 0x05]
        | [0x03, 0x03, 0x04, 0x01]
        | [0x03, 0x03, 0x05, 0x01]
        | [0x03, 0x03, 0x07, 0x01]
        | [0x03, 0x03, 0x08, 0x05] => !props.is_empty(),
        // AA64 (ARM64, short id [0x0A]) — the round-24 measured law
        // (/tmp/r24a/p2.py + p3.py, both 7zz builds row-for-row): the
        // absent/empty face decodes, a 4-byte record with an ALIGNED
        // value decodes too (7zz accepts it — a non-zero pc shifts the
        // converted rows, surfacing as the branch-converter's own
        // address arithmetic rather than a refusal), every other shape
        // (1-3/9 bytes, the unaligned 4-byte value) refuses UNSUP.
        [0x0A] => {
            !(props.is_empty()
                || (props.len() == 4
                    && u32::from_le_bytes([props[0], props[1], props[2], props[3]])
                        .is_multiple_of(4)))
        }
        [0x03, 0x03, 0x01, 0x1B] => !props.is_empty(),
        [0x06, 0xF1, 0x07, 0x01] => {
            // The 7zAES record face — the measured law, round-20 (the sonnet
            // sweep 4805 rows, both builds row-for-row; /tmp/e19/aes.py +
            // re-derived on the lane): the salt/iv extent comes from the
            // salt/iv bit arithmetic `salt = ((b0>>7)&1) + (b1>>4)` and
            // `iv = ((b0>>6)&1) + (b1&0x0f)` — the nibbles count EVEN when
            // their surface bit is clear (7zz accepts the b0=0x40 b1=0x10
            // blob at exactly 4 bytes: salt=0+1, iv=1+0). The length must
            // equal 2+salt+iv exactly; a b0 with NO flag bits (b0&0xC0==0)
            // is valid at length exactly 1; the cycles>24 band refuses
            // inside the AesDecryptCoder (round-21 N1: the flag-set extent
            // check runs first, 7zz's measured ordering).
            // Everything that parses derives a wrong key with the
            // password-flow verdict — that face never rides this band.
            let Some(b0) = props.first().copied() else {
                return false; // absent: the password-flow class
            };
            // The no-flag face first (the measured micro): a b0 with NO
            // salt/iv bits is valid at length exactly 1 and ONLY there —
            // longer records refuse even at the exact 2+salt+iv extents
            // (7zz UNSUP) — and the bare record's cycles>24 = 7zz's
            // Unsupported (the bare 0x3f rows).
            if (b0 & 0xC0) == 0 {
                return props.len() != 1;
            }
            let salt = ((b0 >> 7) & 1) as usize + (b1_salt_nibble(props) as usize);
            let iv = ((b0 >> 6) & 1) as usize + (b1_iv_nibble(props) as usize);
            props.len() != 2 + salt + iv
        }
        _ => false,
    }
}

/// The salt extent nibble of the 7zAES record: the high nibble of b1 counts
/// unconditionally per the measured bit arithmetic (0 when b1 is absent).
fn b1_salt_nibble(props: &[u8]) -> u8 {
    props.get(1).copied().unwrap_or(0) >> 4
}

/// The iv extent nibble of the 7zAES record: the low nibble of b1 counts
/// unconditionally per the measured bit arithmetic (0 when b1 is absent).
fn b1_iv_nibble(props: &[u8]) -> u8 {
    props.get(1).copied().unwrap_or(0) & 0x0f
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
        // The BCJ props band (round-19, measured on both 7zz builds before
        // dispatch — /tmp/e19/table.py, the chain's tail-coder sweep):
        // 7zz accepts ONLY the absent/empty face for a BCJ filter — real
        // 7zz-authored BCJ chains carry no props record, and EVERY forged
        // record, including a well-formed 4-byte offset blob, refuses
        // `Unsupported Method` row-for-row on 7zz 23.01 + 25.01. That band
        // is enforced head-of-house in `dispatch_props_are_foreign` (all
        // r17 a9 rows keep landing there: LZMA-family blobs on BCJ IDs are
        // foreign-width records, same UNSUP class).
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
        // ── AA64 (ARM64) — the short-id shape ───────────────────────────────
        // The props band above carried the measured law (absent/empty +
        // aligned 4-byte records); from_arch_props parses the record the
        // Band admitted.
        #[cfg(feature = "bcj")]
        [0x0A] => {
            use crate::pipeline::bcj::{BcjArch, BcjCoder};
            BcjCoder::from_arch_props(BcjArch::Arm64, &coder_meta.properties)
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
        | [0x03, 0x03, 0x08, 0x05]
        | [0x0A] => Err(SevenZippyError::missing_coder("BCJ family")),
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

#[cfg(test)]
mod bandprobe {
    use super::*;
    #[test]
    fn bcj_arm_probe() {
        assert!(
            !dispatch_props_are_foreign(&[0x03, 0x03, 0x05, 0x01], &[]),
            "the BCJ arm must accept the empty blob"
        );
    }

    // The AA64 props band (round-24 measured: /tmp/r24a/p2.py + p3.py,
    // both 7zz builds row-for-row).
    #[test]
    fn aa64_props_band() {
        // absent/empty: decode face
        assert!(!dispatch_props_are_foreign(&[0x0A], &[]));
        // 4-byte record, aligned value: 7zz accepts (pc != 0 shifts the
        // converter — the branch arithmetic's own class, no refusal).
        assert!(!dispatch_props_are_foreign(&[0x0A], &8u32.to_le_bytes()));
        // unaligned 4-byte value: 7zz UNSUP
        assert!(dispatch_props_are_foreign(&[0x0A], &1u32.to_le_bytes()));
        // 1-byte and 9-byte records: 7zz UNSUP
        assert!(dispatch_props_are_foreign(&[0x0A], &[0x7f]));
        assert!(dispatch_props_are_foreign(&[0x0A], &[0u8; 9]));
    }

    // The long form [0x03, 0x03, 0x0A, 0x01] is NOT the AA64 band's id:
    // both 7zz builds refuse it Unsupported (measured longform row), and
    // ours refuses it at coder_for's catch-all — asserted in the
    // unknown_method_is_unsupported shape with the long bytes here.
    #[test]
    fn aa64_long_form_refuses() {
        let result = coder_for_method(&MethodId(vec![0x03, 0x03, 0x0A, 0x01]));
        assert!(matches!(
            result,
            Err(SevenZippyError::UnsupportedMethod { .. })
        ));
    }

    #[cfg(feature = "bcj")]
    #[test]
    fn aa64_dispatches_short_id() {
        let coder = coder_for_method(&MethodId(vec![0x0A])).expect("AA64 must dispatch");
        let src = [0x9400_0100u32.to_le_bytes(), 0x9000_0018u32.to_le_bytes()].concat();
        let dec = coder.decode(&src, src.len() as u64).unwrap();
        let enc = coder.encode(&dec).unwrap();
        assert_eq!(
            enc, src,
            "AA64 decode/encode must be self-inverse on this payload"
        );
        assert_eq!(coder.method_id(), MethodId(vec![0x0A]));
    }
}
