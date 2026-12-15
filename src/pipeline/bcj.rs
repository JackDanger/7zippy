//! BCJ (Branch/Call/Jump) family filter coders — via `jumpzippy` sub-crate.
//!
//! BCJ filters are pre-conditioners that convert architecture-specific
//! relative branch offsets to absolute addresses, making byte patterns more
//! repetitive and thus improving subsequent compression (typically LZMA).
//!
//! # 7z method IDs
//!
//! | Filter        | Method ID bytes                  |
//! |---------------|----------------------------------|
//! | BCJ x86       | `[0x03, 0x03, 0x01, 0x03]`       |
//! | BCJ PowerPC   | `[0x03, 0x03, 0x02, 0x05]`       |
//! | BCJ IA64      | `[0x03, 0x03, 0x04, 0x01]`       |
//! | BCJ ARM       | `[0x03, 0x03, 0x05, 0x01]`       |
//! | BCJ ARM-Thumb | `[0x03, 0x03, 0x07, 0x01]`       |
//! | BCJ SPARC     | `[0x03, 0x03, 0x08, 0x05]`       |
//! | BCJ AA64      | `[0x0A]` — the short single-byte ID |
//!
//! The AA64 row ships only the short ID: 7zz 23.01 + 25.01 write and read
//! `-m0=arm64` as the single byte 0x0A, while the long form
//! `[0x03, 0x03, 0x0A, 0x01]` refuses `Unsupported Method` on both builds
//! (measured round-24; the probe rows ride /tmp/r24a/p2.py). Unlike the
//! six classic filters, a 4-byte aligned start-offset props record is
//! VALID for AA64 (both builds decode it — a non-zero `pc` shifts the
//! converted rows bit-wise, surfacing as the ADRP/BL address arithmetic's
//! own class); the dispatch band carries the measured law.
//!
//! # Backend
//!
//! Delegates to `jumpzippy::{x86,arm,arm_thumb,ppc,ia64,sparc}::encode`/`decode`.
//! Phase 1 jumpzippy wraps `lzma-rust2`'s BCJ filter module. Phase 2 will
//! replace with native SIMD-optimized implementations in the `jumpzippy` crate.
//!
//! # Properties
//!
//! BCJ filters in 7z carry an optional 4-byte start-position property. When
//! absent (the common case), `start_pos = 0`. When present, bytes 0–3 are a
//! LE u32.
//!
//! # Encoding vs decoding symmetry
//!
//! BCJ is a self-inverse filter: applying it twice returns the original data.

use crate::container::MethodId;
use crate::error::{SevenZippyError, SevenZippyResult};
use crate::pipeline::Coder;

// ── BCJ architecture variants ─────────────────────────────────────────────────

/// Which ISA the BCJ filter targets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BcjArch {
    X86,
    PowerPc,
    Ia64,
    Arm,
    ArmThumb,
    Sparc,
    Arm64,
}

impl BcjArch {
    /// Return the 7z method ID for this BCJ variant.
    pub fn method_id(self) -> MethodId {
        match self {
            BcjArch::X86 => MethodId(vec![0x03, 0x03, 0x01, 0x03]),
            BcjArch::PowerPc => MethodId(vec![0x03, 0x03, 0x02, 0x05]),
            BcjArch::Ia64 => MethodId(vec![0x03, 0x03, 0x04, 0x01]),
            BcjArch::Arm => MethodId(vec![0x03, 0x03, 0x05, 0x01]),
            BcjArch::ArmThumb => MethodId(vec![0x03, 0x03, 0x07, 0x01]),
            BcjArch::Sparc => MethodId(vec![0x03, 0x03, 0x08, 0x05]),
            // The short single-byte ID (the shape 7zz 23.01 + 25.01 write
            // for -m0=arm64; the long form refuses at both builds).
            BcjArch::Arm64 => MethodId(vec![0x0A]),
        }
    }
}

// ── BcjCoder ─────────────────────────────────────────────────────────────────

/// BCJ filter coder backed by `jumpzippy` (Phase 1).
pub struct BcjCoder {
    arch: BcjArch,
    /// Starting byte offset for the filter (LE u32 from the properties blob, or 0).
    start_pos: u32,
}

impl BcjCoder {
    /// Create a BCJ coder for the given architecture with `start_pos = 0`.
    pub fn new(arch: BcjArch) -> Self {
        Self { arch, start_pos: 0 }
    }

    /// Create a BCJ coder from the optional property blob stored in a 7z archive.
    ///
    /// The properties are either empty (→ `start_pos = 0`) or 4 bytes (LE u32).
    pub fn from_arch_props(arch: BcjArch, props: &[u8]) -> SevenZippyResult<Self> {
        let start_pos = match props.len() {
            0 => 0,
            4 => u32::from_le_bytes([props[0], props[1], props[2], props[3]]),
            n => {
                return Err(SevenZippyError::Coder(
                    format!("BCJ properties must be 0 or 4 bytes, got {n}").into(),
                ))
            }
        };
        Ok(Self { arch, start_pos })
    }

    /// Apply the BCJ encode transform to `input`, returning filtered bytes.
    fn apply_encode(&self, input: &[u8]) -> Vec<u8> {
        let pc = self.start_pos as u64;
        match self.arch {
            BcjArch::X86 => jumpzippy::x86::encode(input, pc),
            BcjArch::PowerPc => jumpzippy::ppc::encode(input, pc),
            BcjArch::Ia64 => jumpzippy::ia64::encode(input, pc),
            BcjArch::Arm => jumpzippy::arm::encode(input, pc),
            BcjArch::ArmThumb => jumpzippy::arm_thumb::encode(input, pc),
            BcjArch::Sparc => jumpzippy::sparc::encode(input, pc),
            BcjArch::Arm64 => super::arm64::encode(input, pc),
        }
    }

    /// Apply the BCJ decode transform to `packed`, returning original bytes.
    fn apply_decode(&self, packed: &[u8]) -> Vec<u8> {
        let pc = self.start_pos as u64;
        match self.arch {
            BcjArch::X86 => jumpzippy::x86::decode(packed, pc),
            BcjArch::PowerPc => jumpzippy::ppc::decode(packed, pc),
            BcjArch::Ia64 => jumpzippy::ia64::decode(packed, pc),
            BcjArch::Arm => jumpzippy::arm::decode(packed, pc),
            BcjArch::ArmThumb => jumpzippy::arm_thumb::decode(packed, pc),
            BcjArch::Sparc => jumpzippy::sparc::decode(packed, pc),
            BcjArch::Arm64 => super::arm64::decode(packed, pc),
        }
    }
}

impl Coder for BcjCoder {
    fn decode(&self, packed: &[u8], _unpacked_size: u64) -> SevenZippyResult<Vec<u8>> {
        Ok(self.apply_decode(packed))
    }

    /// In place: jumpzippy's `<isa>::decode_in_place` rewrites the owned
    /// buffer, so a BCJ hop costs no full-stream copy.
    fn decode_owned(&self, mut buf: Vec<u8>, _unpacked_size: u64) -> SevenZippyResult<Vec<u8>> {
        let pc = self.start_pos as u64;
        match self.arch {
            BcjArch::X86 => jumpzippy::x86::decode_in_place(&mut buf, pc),
            BcjArch::PowerPc => jumpzippy::ppc::decode_in_place(&mut buf, pc),
            BcjArch::Ia64 => jumpzippy::ia64::decode_in_place(&mut buf, pc),
            BcjArch::Arm => jumpzippy::arm::decode_in_place(&mut buf, pc),
            BcjArch::ArmThumb => jumpzippy::arm_thumb::decode_in_place(&mut buf, pc),
            BcjArch::Sparc => jumpzippy::sparc::decode_in_place(&mut buf, pc),
            BcjArch::Arm64 => super::arm64::decode_in_place(&mut buf, pc),
        }
        Ok(buf)
    }

    fn encode(&self, unpacked: &[u8]) -> SevenZippyResult<Vec<u8>> {
        Ok(self.apply_encode(unpacked))
    }

    fn method_id(&self) -> MethodId {
        self.arch.method_id()
    }

    fn properties(&self) -> Vec<u8> {
        // Omit properties when start_pos is 0 (the common case).
        if self.start_pos == 0 {
            Vec::new()
        } else {
            self.start_pos.to_le_bytes().to_vec()
        }
    }
}

// ── Unit tests ────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    /// BCJ filters are self-inverse: encode(encode(x)) == x.
    fn self_inverse_round_trip(arch: BcjArch, data: &[u8]) {
        let coder = BcjCoder::new(arch);
        // Encode is the forward transform; decode is the inverse.
        // So decode(encode(x)) must equal x.
        let encoded = coder.encode(data).unwrap();
        let decoded = coder.decode(&encoded, data.len() as u64).unwrap();
        assert_eq!(decoded, data, "BCJ {arch:?} round-trip failed");
    }

    #[test]
    fn x86_round_trip() {
        let data: Vec<u8> = (0u8..=255).cycle().take(1024).collect();
        self_inverse_round_trip(BcjArch::X86, &data);
    }

    #[test]
    fn arm_round_trip() {
        let data: Vec<u8> = (0u8..=255).cycle().take(1024).collect();
        self_inverse_round_trip(BcjArch::Arm, &data);
    }

    #[test]
    fn arm_thumb_round_trip() {
        let data: Vec<u8> = (0u8..=255).cycle().take(1024).collect();
        self_inverse_round_trip(BcjArch::ArmThumb, &data);
    }

    #[test]
    fn ppc_round_trip() {
        let data: Vec<u8> = (0u8..=255).cycle().take(1024).collect();
        self_inverse_round_trip(BcjArch::PowerPc, &data);
    }

    #[test]
    fn ia64_round_trip() {
        let data: Vec<u8> = (0u8..=255).cycle().take(1024).collect();
        self_inverse_round_trip(BcjArch::Ia64, &data);
    }

    #[test]
    fn sparc_round_trip() {
        let data: Vec<u8> = (0u8..=255).cycle().take(1024).collect();
        self_inverse_round_trip(BcjArch::Sparc, &data);
    }

    /// The production hop (`eval_coder` -> `decode_owned`) must be
    /// byte-identical to `decode` for every arch, start offset and length.
    #[test]
    fn decode_owned_matches_decode() {
        let data: Vec<u8> = (0u32..70_000)
            .map(|i| match i % 7 {
                0 => 0xE8,
                3 => 0xEB,
                5 => 0xF0 | (i as u8 & 0x0F),
                _ => (i.wrapping_mul(2_654_435_761) >> 13) as u8,
            })
            .collect();
        for arch in [
            BcjArch::X86,
            BcjArch::Arm,
            BcjArch::ArmThumb,
            BcjArch::PowerPc,
            BcjArch::Ia64,
            BcjArch::Sparc,
        ] {
            for props in [&[][..], &0x1000u32.to_le_bytes()[..]] {
                let coder = BcjCoder::from_arch_props(arch, props).unwrap();
                for n in [0usize, 1, 5, 63, 64, 67, 4097, data.len()] {
                    let d = &data[..n];
                    let want = coder.decode(d, n as u64).unwrap();
                    let got = coder.decode_owned(d.to_vec(), n as u64).unwrap();
                    assert_eq!(got, want, "{arch:?} props={props:?} n={n}");
                }
            }
        }
    }

    #[test]
    fn empty_input_round_trip() {
        for arch in [
            BcjArch::X86,
            BcjArch::Arm,
            BcjArch::ArmThumb,
            BcjArch::PowerPc,
            BcjArch::Ia64,
            BcjArch::Sparc,
        ] {
            self_inverse_round_trip(arch, &[]);
        }
    }

    #[test]
    fn from_arch_props_empty() {
        let coder = BcjCoder::from_arch_props(BcjArch::X86, &[]).unwrap();
        assert_eq!(coder.start_pos, 0);
        assert_eq!(coder.properties(), Vec::<u8>::new());
    }

    #[test]
    fn from_arch_props_four_bytes() {
        let coder = BcjCoder::from_arch_props(BcjArch::X86, &[0x00, 0x10, 0x00, 0x00]).unwrap();
        assert_eq!(coder.start_pos, 0x1000);
        assert_eq!(coder.properties(), vec![0x00, 0x10, 0x00, 0x00]);
    }

    #[test]
    fn from_arch_props_invalid_length_is_error() {
        let result = BcjCoder::from_arch_props(BcjArch::X86, &[0x01, 0x02]);
        assert!(result.is_err());
    }
}
