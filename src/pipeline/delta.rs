//! Delta filter coder — via `deltazippy` sub-crate.
//!
//! 7z's Delta filter (method ID `[0x03]`) is a simple byte-differencing
//! pre-conditioner. It improves compression of data with regularly-spaced
//! channels (e.g. multi-channel audio or interleaved sample data).
//!
//! # Properties
//!
//! One property byte: `distance - 1` (0 → distance 1, 1 → distance 2, …).
//! A distance of 1 is the most common: each byte is replaced by its difference
//! from the preceding byte.
//!
//! # Backend
//!
//! Delegates to `deltazippy::encode` / `deltazippy::decode`.
//! The implementation is a trivial pure-Rust native impl (no wrapper needed).

use crate::container::MethodId;
use crate::error::{SevenZippyError, SevenZippyResult};
use crate::pipeline::Coder;

/// Maximum byte-distance for the 7z Delta filter, per the 7z specification.
/// Properties are stored as `distance - 1` in one byte (0x00–0xFF), so the
/// maximum representable distance is 256.
const MAX_DISTANCE: usize = 256;

/// Delta filter coder backed by `deltazippy` sub-crate.
#[derive(Debug)]
pub struct DeltaCoder {
    /// Byte difference distance: 1 = subtract/add adjacent bytes.
    /// Stored as-is; `properties()` returns `(distance - 1)` as one byte.
    distance: usize,
}

impl DeltaCoder {
    /// Create a Delta coder with the given byte distance.
    ///
    /// `distance` must be in `1..=MAX_DISTANCE`. Values outside this range are clamped.
    pub fn new(distance: usize) -> Self {
        let distance = distance.clamp(1, MAX_DISTANCE);
        Self { distance }
    }

    /// Create a Delta coder from the properties blob stored in an archive.
    ///
    /// The 7z spec defines Delta filter properties as exactly 1 byte:
    /// `distance - 1`, so 0x00 → distance 1 (byte delta), 0xFF → distance 256.
    ///
    /// An empty blob is accepted and defaults to distance 1 (adjacent-byte
    /// delta), which is by far the most common usage and is the value 7zz
    /// emits when no distance is specified. Returns
    /// [`SevenZippyError::InvalidHeader`] if the blob is present but longer
    /// than 1 byte, as trailing bytes have no defined meaning in the spec.
    pub fn from_props(props: &[u8]) -> SevenZippyResult<Self> {
        match props.len() {
            0 => Ok(Self { distance: 1 }),
            1 => Ok(Self {
                distance: props[0] as usize + 1,
            }),
            n => Err(SevenZippyError::invalid_header(format!(
                "Delta filter properties must be 0 or 1 bytes, got {n}"
            ))),
        }
    }
}

impl Coder for DeltaCoder {
    fn decode(&self, packed: &[u8], _unpacked_size: u64) -> SevenZippyResult<Vec<u8>> {
        Ok(deltazippy::decode(packed, self.distance))
    }

    /// In place: `deltazippy::decode_in_place` rewrites the owned buffer the
    /// bond-graph walk hands over (`eval_coder` — every hop's stream feeds
    /// exactly one coder input there), so a delta hop costs no full-stream
    /// copy on top of the transform itself.
    fn decode_owned(&self, mut buf: Vec<u8>, _unpacked_size: u64) -> SevenZippyResult<Vec<u8>> {
        deltazippy::decode_in_place(&mut buf, self.distance);
        Ok(buf)
    }

    fn encode(&self, unpacked: &[u8]) -> SevenZippyResult<Vec<u8>> {
        Ok(deltazippy::encode(unpacked, self.distance))
    }

    fn method_id(&self) -> MethodId {
        MethodId::delta()
    }

    fn properties(&self) -> Vec<u8> {
        // The 7z spec stores `distance - 1` as a single property byte.
        vec![(self.distance - 1) as u8]
    }
}

impl Default for DeltaCoder {
    fn default() -> Self {
        Self::new(1)
    }
}

// ── Unit tests ────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_round_trip_distance_1() {
        let coder = DeltaCoder::new(1);
        let input = b"Hello, Delta filter!";
        let encoded = coder.encode(input).unwrap();
        let decoded = coder.decode(&encoded, input.len() as u64).unwrap();
        assert_eq!(decoded, input);
    }

    #[test]
    fn identity_round_trip_distance_4() {
        let coder = DeltaCoder::new(4);
        let input: Vec<u8> = (0u8..=255).cycle().take(1024).collect();
        let encoded = coder.encode(&input).unwrap();
        let decoded = coder.decode(&encoded, input.len() as u64).unwrap();
        assert_eq!(decoded, input);
    }

    #[test]
    fn encode_known_values_distance_1() {
        let coder = DeltaCoder::new(1);
        // Input: [1, 3, 6, 10, 15, 21] → differences: [1, 2, 3, 4, 5, 6]
        let input = [1u8, 3, 6, 10, 15, 21];
        let encoded = coder.encode(&input).unwrap();
        assert_eq!(encoded, vec![1, 2, 3, 4, 5, 6]);
    }

    #[test]
    fn decode_known_values_distance_1() {
        let coder = DeltaCoder::new(1);
        // Packed: [1, 2, 3, 4, 5, 6] → cumulative sums: [1, 3, 6, 10, 15, 21]
        let packed = [1u8, 2, 3, 4, 5, 6];
        let decoded = coder.decode(&packed, packed.len() as u64).unwrap();
        assert_eq!(decoded, vec![1, 3, 6, 10, 15, 21]);
    }

    #[test]
    fn wrap_around_is_modulo_256() {
        let coder = DeltaCoder::new(1);
        // 5 - 250 = -245 → wraps to 11 (mod 256)
        let input = [250u8, 5];
        let encoded = coder.encode(&input).unwrap();
        assert_eq!(encoded[0], 250); // first byte unchanged (prev=0)
        assert_eq!(encoded[1], 5u8.wrapping_sub(250)); // = 11
        let decoded = coder.decode(&encoded, input.len() as u64).unwrap();
        assert_eq!(decoded, input.to_vec());
    }

    #[test]
    fn from_props_distance_1() {
        let coder = DeltaCoder::from_props(&[0x00]).unwrap();
        assert_eq!(coder.distance, 1);
        assert_eq!(coder.properties(), vec![0x00]);
    }

    #[test]
    fn from_props_distance_3() {
        let coder = DeltaCoder::from_props(&[0x02]).unwrap();
        assert_eq!(coder.distance, 3);
        assert_eq!(coder.properties(), vec![0x02]);
    }

    #[test]
    fn from_props_empty_blob_defaults_to_distance_1() {
        // Empty properties blob is valid — 7zz omits props when distance == 1.
        let coder = DeltaCoder::from_props(&[]).unwrap();
        assert_eq!(coder.distance, 1);
    }

    #[test]
    fn from_props_rejects_multi_byte_blob() {
        let err = DeltaCoder::from_props(&[0x01, 0x02]).unwrap_err();
        assert!(
            err.to_string().contains("2"),
            "expected actual length in error, got: {err}"
        );
    }

    #[test]
    fn new_clamps_to_max_distance() {
        let coder = DeltaCoder::new(1000);
        assert_eq!(coder.distance, MAX_DISTANCE);
    }

    /// The production hop (`eval_coder` -> `decode_owned`) must be
    /// byte-identical to `decode` for every distance and length — the walk's
    /// borrowed-input route (`Coder::decode_slice`, default `decode`) and the
    /// owned route share this function as their parity anchor.
    #[test]
    fn decode_owned_matches_decode() {
        let data: Vec<u8> = (0u32..70_000)
            .map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8)
            .collect();
        for d in [1usize, 2, 3, 4, 8, 15, 16, 17, 100, 255, 256, 1000] {
            let coder = DeltaCoder::new(d);
            for n in [0usize, 1, 3, 4, 5, 63, 64, 65, 4097, data.len()] {
                let src = &data[..n];
                let want = coder.decode(src, n as u64).unwrap();
                let got = coder.decode_owned(src.to_vec(), n as u64).unwrap();
                assert_eq!(got, want, "delta d={d} n={n}");
            }
        }
    }

    #[test]
    fn empty_input_round_trips() {
        let coder = DeltaCoder::new(1);
        let encoded = coder.encode(&[]).unwrap();
        assert!(encoded.is_empty());
        let decoded = coder.decode(&[], 0).unwrap();
        assert!(decoded.is_empty());
    }

    #[test]
    fn large_random_round_trip() {
        let coder = DeltaCoder::new(2);
        let input: Vec<u8> = (0u16..=65535)
            .map(|x| (x.wrapping_mul(7).wrapping_add(13)) as u8)
            .collect();
        let encoded = coder.encode(&input).unwrap();
        let decoded = coder.decode(&encoded, input.len() as u64).unwrap();
        assert_eq!(decoded, input);
    }
}
