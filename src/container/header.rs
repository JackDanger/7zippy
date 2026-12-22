//! End-header parsing: the metadata block pointed to by the signature header.
//!
//! The end-header begins with a single `Header` (0x01) or `EncodedHeader`
//! (0x17) tag byte. For Phase C we only support the uncompressed form (0x01);
//! the encoded (compressed) form returns [`SevenZippyError::not_yet_implemented`].
//!
//! Structure (7zFormat.txt §5.3):
//!
//! ```text
//! Header {
//!   MainStreamsInfo (0x04)? {
//!     PackInfo (0x06) { ... }
//!     UnpackInfo (0x07) { ... }
//!     SubStreamsInfo (0x08) { ... }
//!     End (0x00)
//!   }
//!   FilesInfo (0x05) { ... }
//!   End (0x00)
//! }
//! ```

use crate::container::folders::{parse_folder, Folder};
use crate::container::properties::{
    read_bit_vector, read_bytes, read_u32_le, read_u64_le, read_u8, read_uint64, PropertyId,
};
use crate::container::streams::{parse_pack_info, PackedStreams, UnpackedStreams};
use crate::error::{SevenZippyError, SevenZippyResult};

/// Round-47 (R47-B1): the lossless UTF-16LE name-table decode — every scalar
/// keeps its UTF-8 bytes and a LONE surrogate (a high without its low
/// partner, or a low alone) rides its 3-byte form (`\uD800` → ED A0 80, the
/// NTFS-legal byte shape 7zz-on-Linux writes to disk; the whole archive must
/// not refuse because one member carries such a name). Names bind per NUL;
/// the empty names stay empty.
fn decode_utf16_lossless_blocks(units: &[u16]) -> Vec<Vec<u8>> {
    let mut out: Vec<Vec<u8>> = vec![Vec::new()];
    let mut i = 0usize;
    while i < units.len() {
        let u = units[i];
        if u == 0 {
            out.push(Vec::new());
            i += 1;
            continue;
        }
        if (0xD800..=0xDBFF).contains(&u)
            && i + 1 < units.len()
            && (0xDC00..=0xDFFF).contains(&units[i + 1])
        {
            let scalar = 0x10000 + (((u as u32) - 0xD800) << 10) + ((units[i + 1] as u32) - 0xDC00);
            // Round-50 (R50-B1): a VALID surrogate pair decodes to the
            // standard UTF-8 form — push_wtf8_codepoint's 3-byte mask (0xE0)
            // overflows above U+FFFF and U+1F600 landed FF 98 80 while
            // U+10FFFF aliasing to U+FFFF (EF BF BF): the astral names
            // collided with one another and a realistic 𠮷野家.txt
            // OVERWROTE the live truncated-lookalike file at rc 0 (7zz
            // keeps LIVE and lands the astral name beside it — the silent
            // overwrite the re-break banked). A LONE surrogate keeps its
            // 3-byte WTF-8 shape (the round-47 measured faces ride).
            let ch = char::from_u32(scalar).expect("a paired scalar is a Unicode scalar");
            let mut buf = [0u8; 4];
            out.last_mut()
                .unwrap()
                .extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
            i += 2;
        } else if (0xD800..=0xDFFF).contains(&u) {
            push_wtf8_codepoint(u as u32, out.last_mut().unwrap());
            i += 1;
        } else {
            let ch = char::from_u32(u as u32).expect("non-surrogate u16 is a scalar");
            let mut buf = [0u8; 4];
            out.last_mut()
                .unwrap()
                .extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
            i += 1;
        }
    }
    out
}

/// The 3-byte encoding of a scalar in U+0800..=U+FFFF, tolerated for the
/// surrogate range (the WTF-8 face; those scalars have no legitimate UTF-8).
pub(crate) fn push_wtf8_codepoint(cp: u32, out: &mut Vec<u8>) {
    out.push(0xE0 | ((cp >> 12) as u8));
    out.push(0x80 | (((cp >> 6) & 0x3F) as u8));
    out.push(0x80 | ((cp & 0x3F) as u8));
}

/// Round-47 (R47-B2): 7zz-on-Linux escapes every non-UTF-8 name byte as the
/// character `0xEF00 + byte` and un-escapes the band U+EF80..U+EFFF back to
/// that raw byte UNCONDITIONALLY at extract (measured: U+EFC3 U+EFA9 →
/// C3 A9; U+EFFF → FF). Every filesystem consumer feeds the ESTABLISHED
/// name through this walk — the raw bytes land — while the display keeps
/// the stored form (lossy printing of the escape band's own characters).
pub fn unescape_ef_band(name: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(name.len());
    for (chunk, bad_start, len) in utf8_chunks(name) {
        for ch in std::str::from_utf8(chunk).expect("validated chunk").chars() {
            if (0xEF80u32..=0xEFFF).contains(&(ch as u32)) {
                out.push((ch as u32 - 0xEF00) as u8);
            } else {
                let mut buf = [0u8; 4];
                out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
            }
        }
        for &b in &name[bad_start..bad_start + len] {
            // The invalid run passes through raw (the WTF-8 surrogate bytes
            // and any stray byte) — only whole valid chars un-escape.
            out.push(b);
        }
    }
    out
}

/// Walk `name` as (valid utf8 prefix, invalid run) pairs for the two codecs.
fn utf8_chunks(name: &[u8]) -> Vec<(&[u8], usize, usize)> {
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < name.len() {
        match std::str::from_utf8(&name[i..]) {
            Ok(_) => {
                out.push((&name[i..], name.len(), 0));
                break;
            }
            Err(e) => {
                let good = e.valid_up_to();
                let bad = e.error_len().unwrap_or(name.len() - i - good);
                out.push((&name[i..i + good], i + good, bad));
                i += good + bad;
            }
        }
    }
    out
}

/// Round-47 (R47-B2, the encode inverse): each non-UTF-8 byte rides its
/// escape-band character `0xEF00 + byte`; valid runs keep their characters.
/// Round-49 (R49-B3): a VALID character inside the [EF80..EFFF] fold band
/// re-escapes per byte, or it would collide at extraction with the raw
/// band byte of the same value (measured: U+EFFF's file — bytes EE BF BF —
/// stores as EFEE EFBF EFBF, exactly 7zz's own a-face layout; U+EF01
/// below the band stays the character).
/// Round-49 (R49-B3): the ARCHIVE-store form of a member name. On top of
/// [`escape_non_utf8_name`] it re-escapes the fold band's own characters —
/// their `a`-face stores U+EFFF's file (bytes EE BF BF) as EFEE EFBF EFBF,
/// so the stored name is a byte bijection and never collides with the raw
/// band byte at extract. Only the store face applies this; the argv layer
/// keeps [`escape_non_utf8_name`] (the band fold there would double-escape).
/// Round-50: the row-facing unit shaper — decodes ONE scalar's UTF-16
/// units through `decode_utf16_lossless_blocks` (the private row-facing
/// shaper) so the tests can pin the
/// pair-vs-lone shapes without touching the parser.
pub fn decode_scalar_bytes(units: &[u16]) -> Vec<u8> {
    decode_utf16_lossless_blocks(units)
        .into_iter()
        .next()
        .unwrap_or_default()
}

pub fn escape_name_for_archive(name: &[u8]) -> String {
    let mut s = String::with_capacity(name.len());
    for (chunk, bad_start, len) in utf8_chunks(name) {
        for ch in std::str::from_utf8(chunk).expect("validated chunk").chars() {
            if (0xEF80u32..=0xEFFF).contains(&(ch as u32)) {
                let mut buf = [0u8; 4];
                for byte in ch.encode_utf8(&mut buf).as_bytes() {
                    s.push(char::from_u32(0xEF00u32 + *byte as u32).expect("u+c fits"));
                }
            } else {
                s.push(ch);
            }
        }
        for &b in &name[bad_start..bad_start + len] {
            s.push(char::from_u32(0xEF00u32 + b as u32).expect("u+c fits"));
        }
    }
    s
}

/// The argv layer's byte-lossless text form (the r47/r48 rule: invalid
/// bytes ride the band; valid chars keep running).
pub fn escape_non_utf8_name(name: &[u8]) -> String {
    let mut s = String::with_capacity(name.len());
    for (chunk, bad_start, len) in utf8_chunks(name) {
        s.push_str(std::str::from_utf8(chunk).expect("validated chunk"));
        for &b in &name[bad_start..bad_start + len] {
            s.push(char::from_u32(0xEF00u32 + b as u32).expect("u+c fits"));
        }
    }
    s
}

// ── FileEntry ─────────────────────────────────────────────────────────────────

/// Metadata for a single file stored in the archive.
#[derive(Clone, Debug, Default)]
pub struct FileEntry {
    /// File name as BYTES (round-47, R47-B1/R47-B2): decoded losslessly from
    /// the UTF-16LE stored in the archive — every scalar keeps its UTF-8
    /// bytes, a lone surrogate rides its 3-byte form (`\uD800` → ED A0 80,
    /// the NTFS-legal shape 7zz-on-Linux writes to disk), and the U+EF80..
    /// U+EFFF escape band stays stored as-is for extraction to un-escape
    /// into raw filesystem bytes. Display sites run lossy; the filesystem
    /// consumers wire the bytes through [`unescape_ef_band`].
    pub name: Vec<u8>,
    /// Uncompressed file size, if recorded.
    pub size: Option<u64>,
    /// CRC32 of the uncompressed data, if recorded.
    pub crc: Option<u32>,
    /// Modification timestamp as a Windows FILETIME
    /// (100-nanosecond ticks since 1601-01-01 00:00:00 UTC).
    pub mtime: Option<u64>,
    /// Whether this entry carries no packed data: either an empty file or a
    /// directory entry. Distinguish via `is_dir`.
    pub is_empty: bool,
    /// Whether this entry represents a directory (an empty-stream item without
    /// the empty-file bit). Only meaningful when `is_empty` is true.
    pub is_dir: bool,
    /// Whether this is an anti-item (used for incremental archive updates).
    pub is_anti: bool,
    /// Windows file attributes, if recorded.
    pub attributes: Option<u32>,
}

// ── Header ────────────────────────────────────────────────────────────────────

/// Parsed end-header — the complete metadata block of a `.7z` archive.
#[derive(Clone, Debug)]
pub struct Header {
    /// Main-stream info: folder layout + packed-stream sizes + sub-stream info.
    pub main_streams: Option<UnpackedStreams>,
    /// Raw packed-stream geometry (duplicates `main_streams.folders` info but
    /// sometimes parsed separately).
    pub packed_streams: Option<PackedStreams>,
    /// One entry per logical file stored in the archive.
    pub files: Vec<FileEntry>,
}

impl Header {
    /// Map each file entry to the flat sub-stream index it is fed by.
    ///
    /// Real folders commonly carry several files ("solid" packing): the
    /// unpacked data of folder *k* is split into `num_unpack_streams[k]`
    /// sub-streams, flattened folder-major into the sub-stream table. File
    /// entries without packed data (directories, empty files, anti-items)
    /// claim no sub-stream; every other entry consumes the next slot in file
    /// order.
    ///
    /// Returns one `Option<usize>` per file entry: `None` for entries with no
    /// stream, `Some(slot)` otherwise. Errors when the header declares fewer
    /// sub-streams than there are files that want one (or vice versa — the
    /// 7z format requires the two counts to match exactly).
    pub fn file_substream_slots(&self) -> SevenZippyResult<Vec<Option<usize>>> {
        let total_streams = self
            .main_streams
            .as_ref()
            .map(|ms| {
                ms.num_unpack_streams
                    .iter()
                    .map(|&n| n as usize)
                    .sum::<usize>()
            })
            .unwrap_or(0);

        let mut slots: Vec<Option<usize>> = Vec::with_capacity(self.files.len());
        let mut next = 0usize;
        for entry in &self.files {
            if entry.is_empty || entry.is_anti {
                slots.push(None);
            } else {
                slots.push(Some(next));
                next += 1;
            }
        }
        if next != total_streams {
            return Err(SevenZippyError::invalid_header(format!(
                "{next} file entries claim packed sub-streams, but the header describes \
                 {total_streams} sub-streams"
            )));
        }
        Ok(slots)
    }
}

// ── Top-level header parser ───────────────────────────────────────────────────

/// Result of the initial header-block parse: either a plain header or the
/// streams-info of an `0x17` encoded header awaiting decode.
pub(crate) enum HeaderSource {
    Plain(Header),
    Encoded(EncodedHeaderStreams),
}

/// Parse the end-header block.
///
/// The cursor must point at the first byte of the header block (the
/// `Header` / `EncodedHeader` tag byte). The block is the slice that was
/// located and CRC-validated by [`crate::container::Archive::parse`].
/// Parse a plain (uncompressed) header block — errors on `0x17`, which the
/// caller decodes first via [`container::Archive::parse_with_decoder`].
pub(crate) fn parse(input: &[u8]) -> SevenZippyResult<Header> {
    match parse_or_encoded(input)? {
        HeaderSource::Plain(h) => Ok(h),
        #[allow(unreachable_patterns)]
        HeaderSource::Encoded(_) => Err(SevenZippyError::not_yet_implemented("encoded header")),
    }
}

pub(crate) fn parse_or_encoded(input: &[u8]) -> SevenZippyResult<HeaderSource> {
    let mut cursor = input;

    let first_tag = read_u8(&mut cursor)?;
    match first_tag {
        0x01 => {} // plain Header — proceed
        0x17 => {
            // The metadata itself is compressed inside a folder.
            let streams = parse_encoded_header_streams(&mut cursor)?;
            return Ok(HeaderSource::Encoded(streams));
        }
        other => {
            return Err(SevenZippyError::invalid_header(format!(
                "expected Header (0x01) or EncodedHeader (0x17) tag, got {other:#04x}"
            )));
        }
    }

    let mut main_streams: Option<UnpackedStreams> = None;
    let mut packed_streams: Option<PackedStreams> = None;
    let mut files: Vec<FileEntry> = Vec::new();

    loop {
        let tag_byte = read_u8(&mut cursor)?;
        match PropertyId::from_u8(tag_byte)? {
            PropertyId::End => break,
            PropertyId::MainStreamsInfo => {
                let (ps, us) = parse_main_streams_info(&mut cursor)?;
                packed_streams = Some(ps);
                main_streams = Some(us);
            }
            PropertyId::FilesInfo => {
                files = parse_files_info(&mut cursor)?;
            }
            PropertyId::ArchiveProperties => {
                // Skip: just read property blocks until End
                skip_archive_properties(&mut cursor)?;
            }
            other => {
                return Err(SevenZippyError::invalid_header(format!(
                    "unexpected top-level header property {other:?}"
                )));
            }
        }
    }

    Ok(HeaderSource::Plain(Header {
        main_streams,
        packed_streams,
        files,
    }))
}

// ── MainStreamsInfo ───────────────────────────────────────────────────────────

pub(crate) fn parse_main_streams_info(
    input: &mut &[u8],
) -> SevenZippyResult<(PackedStreams, UnpackedStreams)> {
    let mut opt_pack: Option<PackedStreams> = None;
    let mut opt_unpack: Option<UnpackedStreams> = None;

    loop {
        let tag_byte = read_u8(input)?;
        match PropertyId::from_u8(tag_byte)? {
            PropertyId::End => break,
            PropertyId::PackInfo => {
                opt_pack = Some(parse_pack_info(input)?);
            }
            PropertyId::UnpackInfo => {
                opt_unpack = Some(parse_unpack_info(input)?);
            }
            PropertyId::SubStreamsInfo => {
                // Sub-stream info refines the unpack view (multiple files per
                // folder). We parse it into the already-built UnpackedStreams.
                let us = opt_unpack.take().ok_or_else(|| {
                    SevenZippyError::invalid_header("SubStreamsInfo encountered before UnpackInfo")
                })?;
                opt_unpack = Some(parse_sub_streams_info(input, us)?);
            }
            other => {
                return Err(SevenZippyError::invalid_header(format!(
                    "unexpected property {other:?} in MainStreamsInfo"
                )));
            }
        }
    }

    let pack = opt_pack
        .ok_or_else(|| SevenZippyError::invalid_header("MainStreamsInfo missing PackInfo"))?;
    let unpack = opt_unpack
        .ok_or_else(|| SevenZippyError::invalid_header("MainStreamsInfo missing UnpackInfo"))?;

    Ok((pack, unpack))
}

// ── UnpackInfo ────────────────────────────────────────────────────────────────

fn parse_unpack_info(input: &mut &[u8]) -> SevenZippyResult<UnpackedStreams> {
    // Expect Folder (0x0B) tag
    let tag = read_u8(input)?;
    if tag != PropertyId::Folder as u8 {
        return Err(SevenZippyError::invalid_header(format!(
            "expected Folder (0x0B) in UnpackInfo, got {tag:#04x}"
        )));
    }

    let num_folders = read_uint64(input)? as usize;
    let external = read_u8(input)?;

    let mut folders: Vec<Folder> = Vec::with_capacity(num_folders);
    if external == 0 {
        for _ in 0..num_folders {
            folders.push(parse_folder(input)?);
        }
    } else {
        // External folder data (rarely used) — not supported in Phase C
        let _data_stream_index = read_uint64(input)?;
        return Err(SevenZippyError::not_yet_implemented(
            "external folder data in UnpackInfo",
        ));
    }

    // Now read sibling properties until End
    loop {
        let tag_byte = read_u8(input)?;
        match PropertyId::from_u8(tag_byte)? {
            PropertyId::End => break,
            PropertyId::CodersUnpackSize => {
                // One UINT64 per coder output stream, per folder.
                for folder in folders.iter_mut() {
                    let num_out: usize = folder
                        .coders
                        .iter()
                        .map(|c| c.num_out_streams as usize)
                        .sum();
                    folder.unpack_sizes = Vec::with_capacity(num_out);
                    for _ in 0..num_out {
                        folder.unpack_sizes.push(read_uint64(input)?);
                    }
                }
            }
            PropertyId::Crc => {
                // Folder-level CRCs (one per folder)
                let all_defined = read_u8(input)?;
                let defined: Vec<bool> = if all_defined != 0 {
                    vec![true; num_folders]
                } else {
                    read_bit_vector(input, num_folders)?
                };
                for (i, &def) in defined.iter().enumerate() {
                    if def {
                        folders[i].unpack_crc = Some(read_u32_le(input)?);
                    }
                }
            }
            other => {
                return Err(SevenZippyError::invalid_header(format!(
                    "unexpected property {other:?} in UnpackInfo"
                )));
            }
        }
    }

    Ok(UnpackedStreams::new(
        folders,
        vec![1; num_folders],
        Vec::new(),
        Vec::new(),
    ))
}

// ── SubStreamsInfo ────────────────────────────────────────────────────────────

fn parse_sub_streams_info(
    input: &mut &[u8],
    mut us: UnpackedStreams,
) -> SevenZippyResult<UnpackedStreams> {
    let num_folders = us.folders.len();
    // Defaults: 1 sub-stream per folder
    us.num_unpack_streams = vec![1; num_folders];

    loop {
        let tag_byte = read_u8(input)?;
        match PropertyId::from_u8(tag_byte)? {
            PropertyId::End => break,
            PropertyId::NumUnpackStream => {
                for n in us.num_unpack_streams.iter_mut() {
                    *n = read_uint64(input)?;
                }
            }
            PropertyId::Size => {
                // Sizes for sub-streams that are not the last in their folder
                // (the last one's size is inferred: folder main output size
                // minus the sum of the declared ones).
                us.unpack_stream_sizes.clear();
                for (fi, &n_sub) in us.num_unpack_streams.iter().enumerate() {
                    let n_sub = n_sub as usize;
                    let folder_total = us.folders[fi].main_output_size().ok_or_else(|| {
                        SevenZippyError::invalid_header(format!(
                            "folder {fi} has no unpack size for sub-stream accounting"
                        ))
                    })?;
                    let mut declared: u64 = 0;
                    for si in 0..n_sub {
                        if si + 1 < n_sub {
                            let s = read_uint64(input)?;
                            declared += s;
                            us.unpack_stream_sizes.push(s);
                        } else if folder_total >= declared {
                            us.unpack_stream_sizes.push(folder_total - declared);
                        } else {
                            return Err(SevenZippyError::invalid_header(format!(
                                "folder {fi}: declared sub-stream sizes total {declared} \
                                 exceed the folder unpack size {folder_total}"
                            )));
                        }
                    }
                }
            }
            PropertyId::Crc => {
                // Sub-stream digests. The format stores a digest only for
                // streams the folder itself does NOT carry a digest for: a
                // folder with a defined folder-level CRC and exactly one
                // sub-stream contributes nothing (7zIn.cpp's numDigests rule
                // — the sub-stream digest IS the folder CRC, verified via
                // `Folder::unpack_crc` at the decode-complete CRC gate).
                // Counting `total_sub` digests instead rejected spec-valid
                // archives (folder CRC on some folders, digests for others)
                // and misaligned every digest after the skipped slot.
                let mut digest_slots: Vec<usize> = Vec::new();
                let mut base = 0usize;
                for (fi, &n_sub) in us.num_unpack_streams.iter().enumerate() {
                    let n_sub = n_sub as usize;
                    if n_sub != 1 || us.folders[fi].unpack_crc.is_none() {
                        digest_slots.extend(base..base + n_sub);
                    }
                    base += n_sub;
                }
                let all_defined = read_u8(input)?;
                let defined: Vec<bool> = if all_defined != 0 {
                    vec![true; digest_slots.len()]
                } else {
                    read_bit_vector(input, digest_slots.len())?
                };
                us.unpack_stream_crcs = vec![None; base];
                for (i, &def) in defined.iter().enumerate() {
                    if def {
                        us.unpack_stream_crcs[digest_slots[i]] = Some(read_u32_le(input)?);
                    }
                }
            }
            other => {
                return Err(SevenZippyError::invalid_header(format!(
                    "unexpected property {other:?} in SubStreamsInfo"
                )));
            }
        }
    }

    // kNumUnpackStream with a count > 1 requires the Size property so the
    // sub-stream boundaries are known; without it the pieces can't be split.
    let multi_without_sizes = us
        .num_unpack_streams
        .iter()
        .any(|&n| n > 1 && us.unpack_stream_sizes.is_empty());
    if multi_without_sizes {
        return Err(SevenZippyError::invalid_header(
            "SubStreamsInfo declares multiple unpack streams in a folder but carries no Size \
             property",
        ));
    }

    // The digest-skip rule's other half (the re-break #3's S8 alignment,
    // measured per class): a folder's kCRC stands in for its ONE sub-stream
    // when a SubStreamsInfo block exists and no stored digest covers the
    // slot — 7zz consults the folder CRC exactly there and nowhere else
    // (multi-stream folders' kCRC is decorative; a header with no
    // SubStreamsInfo at all verifies nothing). After this, every route
    // reads `unpack_stream_crcs` the same way; nothing verifies
    // `Folder::unpack_crc` directly.
    let mut base = 0usize;
    let total_slots: usize = us.num_unpack_streams.iter().map(|&n| n as usize).sum();
    if us.unpack_stream_crcs.is_empty() {
        us.unpack_stream_crcs = vec![None; total_slots];
    }
    for (fi, folder) in us.folders.iter().enumerate() {
        if us.num_unpack_streams[fi] == 1
            && us.unpack_stream_crcs.get(base).copied().flatten().is_none()
        {
            us.unpack_stream_crcs[base] = folder.unpack_crc;
        }
        base += us.num_unpack_streams[fi] as usize;
    }

    Ok(us)
}

// ── FilesInfo ─────────────────────────────────────────────────────────────────

fn parse_files_info(input: &mut &[u8]) -> SevenZippyResult<Vec<FileEntry>> {
    let num_files = read_uint64(input)? as usize;
    let mut entries: Vec<FileEntry> = (0..num_files).map(|_| FileEntry::default()).collect();
    // The EmptyFile bit vector runs over the empty-stream entries (i.e. the
    // entries with `is_empty`), in index order. Encoders write EmptyStream
    // first (properties are stored in increasing ID order), so the count is
    // known here; the bits are resolved against `is_empty` after the loop.
    let mut empty_file_bits: Option<Vec<bool>> = None;

    loop {
        let prop_id = read_u8(input)?;
        if prop_id == 0x00 {
            break;
        }

        // Forward-compat: an unknown property is skipped via the size field
        // (7zz does the same; the property arms below cover only known IDs).
        let prop = PropertyId::from_u8(prop_id).ok();
        // Each property block has a size field (number of bytes that follow).
        let prop_size = read_uint64(input)? as usize;
        // We read the property data into a fixed-size sub-slice so that parsing
        // bugs in one property can't corrupt later ones.
        let prop_data = read_bytes(input, prop_size)?;
        let mut cur: &[u8] = prop_data;

        let Some(prop) = prop else { continue };

        match prop {
            PropertyId::Name => {
                // Format per spec:
                //   BYTE External
                //   if External != 0: UINT64 DataIndex (not supported)
                //   []
                //   for(Files): wchar_t Name[len]; wchar_t 0;
                //   []
                let external = read_u8(&mut cur)?;
                if external != 0 {
                    return Err(SevenZippyError::not_yet_implemented(
                        "external name data in FilesInfo",
                    ));
                }
                // Remaining bytes are UTF-16LE null-terminated names
                let name_data = cur; // all remaining bytes
                if !name_data.len().is_multiple_of(2) {
                    return Err(SevenZippyError::invalid_header(
                        "Name property byte count is not even (not valid UTF-16LE)",
                    ));
                }
                // Round-47 (R47-B1): the decode is LOSSLESS — one lone UTF-16
                // surrogate in any name must not refuse the whole archive
                // (7zz 23/25 accept; the surrogate rides its 3-byte form the
                // way NTFS stores the name — the measured x/e faces land
                // `a\xED\xA0\x80b`). The names stay BYTE strings because the
                // escaped band faces (R47-B2) decode to raw non-UTF-8 bytes.
                let u16s: Vec<u16> = name_data
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|c| u16::from_le_bytes(*c))
                    .collect();
                let decoded = decode_utf16_lossless_blocks(&u16s);
                // K3 (7zz 23/25 row-for-row): names bind by index, and an
                // empty stored name stays empty — the filter used to drop
                // empty entries here, which moved the null-segregated names
                // of every later member onto the wrong files (mn.7z: the
                // zero-name member and the real name both landed on the
                // members that followed). Callers own the empty-name faces:
                // the extraction alias maps "" to the archive basename, and
                // the list shows the aliased name.
                for (i, name) in decoded.iter().take(num_files).enumerate() {
                    entries[i].name = name.clone();
                }
            }

            PropertyId::EmptyStream => {
                let bv = read_bit_vector(&mut cur, num_files)?;
                for (i, &flag) in bv.iter().enumerate() {
                    entries[i].is_empty = flag;
                }
            }

            PropertyId::EmptyFile => {
                // One bit per empty-stream entry (entries with `is_empty`), in
                // index order: bit set = empty *file* (zero bytes); bit clear =
                // directory entry.
                let num_empty = entries.iter().filter(|e| e.is_empty).count();
                let bv = read_bit_vector(&mut cur, num_empty)?;
                let _ = cur; // any remaining bytes are padding
                empty_file_bits = Some(bv);
            }

            PropertyId::Anti => {
                let bv = read_bit_vector(&mut cur, num_files)?;
                for (i, &flag) in bv.iter().enumerate() {
                    entries[i].is_anti = flag;
                }
            }

            PropertyId::MTime => {
                // Format per spec:
                //   BYTE AllAreDefined
                //   if AllAreDefined == 0: for(NumFiles) BIT TimeDefined
                //   BYTE External
                //   if External != 0: UINT64 DataIndex
                //   []
                //   for(Defined) REAL_UINT64 Time
                //   []
                let all_defined = read_u8(&mut cur)?;
                let defined: Vec<bool> = if all_defined != 0 {
                    vec![true; num_files]
                } else {
                    read_bit_vector(&mut cur, num_files)?
                };
                let external = read_u8(&mut cur)?;
                if external != 0 {
                    return Err(SevenZippyError::not_yet_implemented(
                        "external MTime data in FilesInfo",
                    ));
                }
                for (i, &def) in defined.iter().enumerate() {
                    if def {
                        entries[i].mtime = Some(read_u64_le(&mut cur)?);
                    }
                }
            }

            PropertyId::CTime | PropertyId::ATime => {
                // Same layout as MTime; discard values (not exposed in Phase C).
                let all_defined = read_u8(&mut cur)?;
                let defined: Vec<bool> = if all_defined != 0 {
                    vec![true; num_files]
                } else {
                    read_bit_vector(&mut cur, num_files)?
                };
                let external = read_u8(&mut cur)?;
                if external != 0 {
                    return Err(SevenZippyError::not_yet_implemented(
                        "external CTime/ATime data in FilesInfo",
                    ));
                }
                for &def in &defined {
                    if def {
                        let _ts = read_u64_le(&mut cur)?; // discard
                    }
                }
            }

            PropertyId::Attributes => {
                // Format per spec:
                //   BYTE AllAreDefined
                //   if AllAreDefined == 0: for(NumFiles) BIT AttributesAreDefined
                //   BYTE External
                //   if External != 0: UINT64 DataIndex
                //   []
                //   for(Defined) UINT32 Attributes
                //   []
                let all_defined = read_u8(&mut cur)?;
                let defined: Vec<bool> = if all_defined != 0 {
                    vec![true; num_files]
                } else {
                    read_bit_vector(&mut cur, num_files)?
                };
                let external = read_u8(&mut cur)?;
                if external != 0 {
                    return Err(SevenZippyError::not_yet_implemented(
                        "external Attributes data in FilesInfo",
                    ));
                }
                for (i, &def) in defined.iter().enumerate() {
                    if def {
                        entries[i].attributes = Some(read_u32_le(&mut cur)?);
                    }
                }
            }

            PropertyId::Dummy | PropertyId::StartPos | PropertyId::Comment => {
                // Skip: Dummy is a padding property; StartPos is for sparse files
                // (not needed for Phase C); Comment is informational.
                let _ = cur;
            }

            other => {
                // Forward-compatible: skip unrecognised property using the size field.
                let _ = cur;
                let _ = other;
            }
        }
    }

    // Resolve directory vs empty-file for the empty-stream entries: a set bit
    // in the EmptyFile vector marks a zero-byte *file*; a clear bit marks a
    // directory entry. Without an EmptyFile property every empty-stream entry
    // defaults to a directory (the 7z convention 7zz itself follows).
    let mut k = 0usize;
    for e in &mut entries {
        if e.is_empty {
            e.is_dir = match &empty_file_bits {
                Some(bv) => k >= bv.len() || !bv[k],
                None => true,
            };
            k += 1;
        }
    }

    Ok(entries)
}

// ── ArchiveProperties ────────────────────────────────────────────────────────

fn skip_archive_properties(input: &mut &[u8]) -> SevenZippyResult<()> {
    loop {
        let prop = read_u8(input)?;
        if prop == PropertyId::End as u8 {
            break;
        }
        let size = read_uint64(input)? as usize;
        let _ = read_bytes(input, size)?;
    }
    Ok(())
}

// ── EncodedHeader (0x17) support ─────────────────────────────────────────────

/// The streams-info of an `0x17 EncodedHeader`: the folder that decodes the
/// real header bytes plus the packed-stream geometry feeding it.
///
/// The 7z spec places PackInfo + UnpackInfo (no FilesInfo) inside the
/// encoded header; offsets in `pack_pos` are relative to byte 32 of the
/// archive, the same convention as the archive's own pack info.
pub(crate) struct EncodedHeaderStreams {
    /// The single folder (usually one coder, e.g. LZMA) that decodes the
    /// real header.
    pub folder: Folder,
    /// `PackedStreams` for the header's coder input streams.
    pub packed_streams: PackedStreams,
}

/// Parse the `0x17` block once the caller has consumed the 0x17 tag byte:
/// `0x17 MainStreamsInfo End`.
///
/// Note on the trailing `End`: 7zz's `ReadAndDecodePackedStreams` stops at the
/// MainStreamsInfo `End` — that single `End` closes the whole `0x17` block, so
/// readers must not demand a second one. When the encoder *did* emit a trailing
/// `End` (one byte remains in the block), we consume it; an empty remainder is
/// fine.
///
/// # Errors
/// Returns [`SevenZippyError::InvalidHeader`] when the block is malformed
/// or has more than one folder / no packed streams.
pub(crate) fn parse_encoded_header_streams(
    input: &mut &[u8],
) -> SevenZippyResult<EncodedHeaderStreams> {
    let (packed_streams, us) = parse_main_streams_info(input)?;

    // Trailing End tag (optional — see doc above). When present it must be 0x00.
    if !input.is_empty() {
        let end_tag = read_u8(input)?;
        match PropertyId::from_u8(end_tag)? {
            PropertyId::End => {}
            other => {
                return Err(SevenZippyError::invalid_header(format!(
                    "encoded header has trailing tag {other:?}"
                )));
            }
        }
    }

    if us.folders.len() != 1 {
        return Err(SevenZippyError::invalid_header(format!(
            "encoded header must have exactly 1 folder, got {}",
            us.folders.len()
        )));
    }
    let folder = &us.folders[0];
    Ok(EncodedHeaderStreams {
        folder: folder.clone(),
        packed_streams,
    })
}
