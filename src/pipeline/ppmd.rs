//! PPMd coder — delegates to the `pippyzippy` sub-crate (Phase 1 wrapper).
//!
//! 7z's PPMd codec (method ID `[0x03, 0x04, 0x01]`) stores a PPMd7
//! (PPMdH) bitstream. The coder properties are 5 bytes:
//! - byte 0: `order` (PPMd model order; typically 6–16)
//! - bytes 1–4: `mem_size` as a little-endian u32 (bytes)
//!
//! The uncompressed size is stored in the archive and must be provided to
//! the decoder to know when to stop reading (PPMd7 has no end-of-stream
//! marker in the 7z variant).

use crate::container::MethodId;
use crate::error::{SevenZippyError, SevenZippyResult};
use crate::pipeline::Coder;

/// Default PPMd7 model order. Matches 7zz's default (`-mo=6`).
const DEFAULT_ORDER: u32 = pippyzippy::DEFAULT_ORDER;

/// Default memory size for encoding (16 MiB — good for typical archive payloads).
const DEFAULT_MEM_SIZE: u32 = pippyzippy::DEFAULT_MEM_SIZE;

/// PPMd coder backed by pippyzippy (ppmd-rust under the hood).
pub struct PpmdCoder {
    /// PPMd7 model order.
    order: u32,
    /// PPMd7 model memory size in bytes.
    mem_size: u32,
}

impl PpmdCoder {
    /// Create a coder for encoding with the default parameters.
    pub fn new() -> Self {
        Self {
            order: DEFAULT_ORDER,
            mem_size: DEFAULT_MEM_SIZE,
        }
    }

    /// Create a coder from the 5-byte properties blob stored in a 7z archive.
    ///
    /// Returns an error if the properties are malformed.
    pub fn from_props(props: &[u8]) -> SevenZippyResult<Self> {
        if props.len() < 5 {
            return Err(SevenZippyError::Coder(
                format!(
                    "PPMd properties too short: expected 5 bytes, got {}",
                    props.len()
                )
                .into(),
            ));
        }
        let order = props[0] as u32;
        let mem_size = u32::from_le_bytes([props[1], props[2], props[3], props[4]]);
        // The value-invalid face (round-20, measured row-for-row on both 7zz
        // builds; /tmp/e19 pm sweep): order 0/1, a memory extent below the
        // 2 KiB model floor, the 0xFFFFFFFF escape value, and the all-zero
        // record refuse at 7zz's Unsupported Method class — the PPMd
        // backend's own "Wrong PPMd parameter" wording rides the rc decode
        // face only.
        // The ceiling face (round-21 N2, measured on both 7zz builds; the
        // e20 n2 rows): order > 64 and mem extents from 0xFFFFFFDC through
        // 0xFFFFFFFE land 7zz's Unsupported — those extents declare a
        // model carve the PPMd engine cannot honor (the MAX value rides
        // the same face); mem 0xFFFFFFDB and below rides the rc decode
        // face (7zz's Data Error at its setup, ours at rc parity).
        if !(2..=64).contains(&order)
            || !(1 << 11..=0xFFFFFFDB).contains(&mem_size)
            || props.iter().all(|&b| b == 0)
        {
            return Err(SevenZippyError::unsupported_method(vec![0x03, 0x04, 0x01]));
        }
        Ok(Self { order, mem_size })
    }
}

impl Default for PpmdCoder {
    fn default() -> Self {
        Self::new()
    }
}

impl Coder for PpmdCoder {
    fn decode(&self, packed: &[u8], unpacked_size: u64) -> SevenZippyResult<Vec<u8>> {
        pippyzippy::decode(packed, unpacked_size, self.order, self.mem_size)
            .map_err(|e| SevenZippyError::Coder(Box::new(e)))
    }

    fn encode(&self, unpacked: &[u8]) -> SevenZippyResult<Vec<u8>> {
        pippyzippy::encode(unpacked, self.order, self.mem_size)
            .map_err(|e| SevenZippyError::Coder(Box::new(e)))
    }

    fn method_id(&self) -> MethodId {
        MethodId::ppmd()
    }

    fn properties(&self) -> Vec<u8> {
        let mut props = Vec::with_capacity(5);
        props.push(self.order as u8);
        props.extend_from_slice(&self.mem_size.to_le_bytes());
        props
    }
}
