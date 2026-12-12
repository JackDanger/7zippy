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
#[derive(Debug)]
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
    /// Memoized `O(n)` prefix accumulation over `unpack_stream_sizes`
    /// (`starts[slot]` = byte offset of slot inside its folder's output) plus
    /// each folder's first flat slot — the per-call linear scans two hops
    /// down were quadratic over the sub-stream loop when the extract plan
    /// walked a 200k-member solid folder (2.72 s of `t` vs 7zz's 0.11 s).
    /// Hashing/eq semantics are the fields only; the memo is an internal
    /// cache and never compared.
    start_table: std::sync::OnceLock<(Vec<u64>, Vec<usize>)>,
}

/// Manual `Clone`: the prefix-sum memo is an internal cache, not part of
/// the archive's parsed value — a clone starts cold and rebuilds it on
/// first lookup.
impl Clone for UnpackedStreams {
    fn clone(&self) -> Self {
        Self {
            folders: self.folders.clone(),
            num_unpack_streams: self.num_unpack_streams.clone(),
            unpack_stream_sizes: self.unpack_stream_sizes.clone(),
            unpack_stream_crcs: self.unpack_stream_crcs.clone(),
            start_table: std::sync::OnceLock::new(),
        }
    }
}

impl UnpackedStreams {
    /// Constructor for the container module: a cold (memo-unbuilt) table.
    pub(crate) fn new(
        folders: Vec<Folder>,
        num_unpack_streams: Vec<u64>,
        unpack_stream_sizes: Vec<u64>,
        unpack_stream_crcs: Vec<Option<u32>>,
    ) -> Self {
        Self {
            folders,
            num_unpack_streams,
            unpack_stream_sizes,
            unpack_stream_crcs,
            start_table: std::sync::OnceLock::new(),
        }
    }

    /// Total number of sub-streams across all folders.
    pub fn num_total_unpack_streams(&self) -> usize {
        self.num_unpack_streams.iter().map(|&n| n as usize).sum()
    }

    /// The flat slot each folder starts at, plus the prefix-summed sub-stream
    /// offsets (`starts[slot]` = the slot's byte position inside its own
    /// folder's decoded output). Built once on first lookup.
    fn start_table(&self) -> &(Vec<u64>, Vec<usize>) {
        self.start_table.get_or_init(|| {
            let total = self.num_total_unpack_streams();
            let mut starts = Vec::with_capacity(total);
            let mut folder_first = Vec::with_capacity(self.num_unpack_streams.len());
            let mut acc = 0u64;
            let mut base = 0usize;
            for &n in &self.num_unpack_streams {
                folder_first.push(base);
                for _ in 0..n as usize {
                    starts.push(acc);
                    acc += self.unpack_stream_sizes.get(base).copied().unwrap_or(0);
                    base += 1;
                }
            }
            (starts, folder_first)
        })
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
    /// decoded output. Folder lookup is a binary search over the folder
    /// start table and the offset reads the precomputed prefix sums — the
    /// per-call linear scans here were quadratic when the extract plan
    /// walked every sub-stream of a 200k-member solid folder (G7).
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
        let (starts, folder_first) = self.start_table();
        let folder = match folder_first.binary_search(&slot) {
            Ok(fi) => fi,
            Err(ins) => ins - 1,
        };
        Ok((folder, starts[slot] - starts[folder_first[folder]]))
    }

    /// The flat sub-stream slot range of folder `folder_idx`: `(first,
    /// first + count)`. Sub-streams are folder-major and contiguous, so the
    /// range comes straight off the folder-start table (the decode-complete
    /// CRC gate walks a folder's sub-streams this way).
    pub(crate) fn folder_slot_range(&self, folder_idx: usize) -> SevenZippyResult<(usize, usize)> {
        let total_folders = self.num_unpack_streams.len();
        if folder_idx >= total_folders {
            return Err(SevenZippyError::invalid_header(format!(
                "folder index {folder_idx} out of range ({total_folders} folders)"
            )));
        }
        if self.unpack_stream_sizes.is_empty() {
            // No SubStreamsInfo: sub-streams map 1:1 onto folders.
            return Ok((folder_idx, folder_idx + 1));
        }
        let (_, folder_first) = self.start_table();
        let first = folder_first[folder_idx];
        Ok((first, first + self.num_unpack_streams[folder_idx] as usize))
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
