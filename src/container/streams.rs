//! Packed-stream and unpacked-stream accounting.
//!
//! `PackedStreams` describes the byte ranges of compressed data within the
//! archive. `UnpackedStreams` groups those into folders (decompression units)
//! and exposes per-file boundaries via sub-stream information.

use crate::container::folders::Folder;
use crate::container::properties::{
    read_bit_vector, read_u32_le, read_u8, read_uint64, PropertyId,
};
use crate::error::{SevenZippyError, SevenZippyResult};

// ── PackedStreams ─────────────────────────────────────────────────────────────

/// Describes the layout of packed (compressed) data in the archive body.
///
/// Corresponds to the `PackInfo` block (PropertyId 0x06).
#[derive(Clone, Debug)]
pub struct PackedStreams {
    /// Byte offset of the packed data relative to the end of the signature
    /// header (i.e. relative to byte 32 of the file).
    pub pack_pos: u64,
    /// Byte length of each packed stream.
    pub pack_sizes: Vec<u64>,
    /// Optional CRC32 per packed stream (`None` if not stored in the archive).
    pub pack_crcs: Vec<Option<u32>>,
}

/// Parse a `PackInfo` block.
///
/// The cursor must be positioned immediately after the `PackInfo` (0x06) tag
/// byte. Reading continues until the `End` (0x00) tag is consumed.
pub(crate) fn parse_pack_info(input: &mut &[u8]) -> SevenZippyResult<PackedStreams> {
    let pack_pos = read_uint64(input)?;
    let num_pack = read_uint64(input)? as usize;

    let mut pack_sizes = vec![0u64; num_pack];
    let mut pack_crcs: Vec<Option<u32>> = vec![None; num_pack];

    loop {
        let tag_byte = read_u8(input)?;
        match PropertyId::from_u8(tag_byte)? {
            PropertyId::End => break,
            PropertyId::Size => {
                for s in pack_sizes.iter_mut() {
                    *s = read_uint64(input)?;
                }
            }
            PropertyId::Crc => {
                let all_defined = read_u8(input)?;
                let defined: Vec<bool> = if all_defined != 0 {
                    vec![true; num_pack]
                } else {
                    read_bit_vector(input, num_pack)?
                };
                for (i, &def) in defined.iter().enumerate() {
                    if def {
                        pack_crcs[i] = Some(read_u32_le(input)?);
                    }
                }
            }
            other => {
                return Err(SevenZippyError::invalid_header(format!(
                    "unexpected property {other:?} in PackInfo"
                )));
            }
        }
    }

    Ok(PackedStreams {
        pack_pos,
        pack_sizes,
        pack_crcs,
    })
}

// ── UnpackedStreams ───────────────────────────────────────────────────────────

/// The unpacked-stream view: one or more folders, each folder covering one or
/// more sub-streams (files).
///
/// Solid archives pack several files into ONE packed stream: folder *k* holds
/// `num_unpack_streams[k]` sub-streams, and their sizes/CRCs are flattened
/// folder-major into `unpack_stream_sizes` / `unpack_stream_crcs`.
#[derive(Clone, Debug)]
pub struct UnpackedStreams {
    /// All folders in this archive.
    pub folders: Vec<Folder>,
    /// Number of sub-streams (files) per folder.
    pub num_unpack_streams: Vec<u64>,
    /// Sub-stream sizes, one entry per sub-stream, flattened folder-major
    /// across all folders (`unpack_stream_sizes[base(k) + i]` is the `i`-th
    /// sub-stream of folder `k`). The last sub-stream of each folder has its
    /// size inferred from the folder's main output size minus the sum of the
    /// declared ones. Empty when the header carries no SubStreamsInfo::Size
    /// block (one file per folder, sizes live on the folders themselves).
    pub unpack_stream_sizes: Vec<u64>,
    /// CRC32 per sub-stream, flattened folder-major. Empty when the header
    /// carries no SubStreamsInfo::Crc block.
    pub unpack_stream_crcs: Vec<Option<u32>>,
}

impl UnpackedStreams {
    /// Total number of sub-streams across all folders.
    pub fn num_total_unpack_streams(&self) -> usize {
        self.num_unpack_streams.iter().map(|&n| n as usize).sum()
    }

    /// Byte size of the `slot`-th sub-stream (flat folder-major index).
    ///
    /// When the header carries no sub-stream sizes (one file per folder), the
    /// owning folder's main output size stands in for it.
    pub fn substream_size(&self, slot: usize) -> SevenZippyResult<u64> {
        let total = self.num_total_unpack_streams();
        if slot >= total {
            return Err(SevenZippyError::invalid_header(format!(
                "sub-stream slot {slot} out of range ({total} sub-streams)"
            )));
        }
        if self.unpack_stream_sizes.is_empty() {
            debug_assert_eq!(total, self.folders.len(), "1:1 folders <-> sub-streams");
            return Ok(self.folders[slot].main_output_size().unwrap_or(0));
        }
        self.unpack_stream_sizes.get(slot).copied().ok_or_else(|| {
            SevenZippyError::invalid_header(format!("sub-stream slot {slot} has no recorded size"))
        })
    }

    /// Locate sub-stream `slot`: returns `(folder_index, offset)` where
    /// `offset` is the byte position of the sub-stream inside that folder's
    /// decoded output.
    pub fn folder_offset_for_substream(&self, slot: usize) -> SevenZippyResult<(usize, u64)> {
        let total = self.num_total_unpack_streams();
        if slot >= total {
            return Err(SevenZippyError::invalid_header(format!(
                "sub-stream slot {slot} out of range (total {total} sub-streams)"
            )));
        }
        if self.unpack_stream_sizes.is_empty() {
            // No SubStreamsInfo: sub-streams map 1:1 onto folders.
            return Ok((slot, 0));
        }
        let mut base = 0usize;
        for (fi, &n) in self.num_unpack_streams.iter().enumerate() {
            let n = n as usize;
            if slot < base + n {
                let offset: u64 = self.unpack_stream_sizes[base..slot].iter().sum();
                return Ok((fi, offset));
            }
            base += n;
        }
        Err(SevenZippyError::invalid_header(format!(
            "sub-stream slot {slot} not covered by any folder"
        )))
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_pack_info_simple() {
        // PackInfo for 1 pack stream of size 19, no CRC
        // pack_pos=0 num_pack=1 Size(0x09) 19 End(0x00)
        let bytes: Vec<u8> = vec![
            0x00, // pack_pos = 0
            0x01, // num_pack = 1
            0x09, // Size tag
            0x13, // size[0] = 19
            0x00, // End
        ];
        let mut cursor: &[u8] = &bytes;
        let ps = parse_pack_info(&mut cursor).expect("should parse");
        assert_eq!(ps.pack_pos, 0);
        assert_eq!(ps.pack_sizes, vec![19]);
        assert_eq!(ps.pack_crcs, vec![None]);
    }

    #[test]
    fn parse_pack_info_with_crc() {
        // PackInfo with 1 stream, size 10, CRC 0xDEADBEEF
        let crc_bytes: [u8; 4] = 0xDEAD_BEEF_u32.to_le_bytes();
        let mut bytes: Vec<u8> = vec![
            0x00, // pack_pos = 0
            0x01, // num_pack = 1
            0x09, // Size
            0x0A, // size=10
            0x0A, // Crc tag
            0x01, // all_defined = true
        ];
        bytes.extend_from_slice(&crc_bytes);
        bytes.push(0x00); // End
        let mut cursor: &[u8] = &bytes;
        let ps = parse_pack_info(&mut cursor).expect("should parse");
        assert_eq!(ps.pack_sizes, vec![10]);
        assert_eq!(ps.pack_crcs, vec![Some(0xDEAD_BEEF)]);
    }
}
