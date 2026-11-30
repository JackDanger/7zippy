//! High-level archive reading: parse a 7z archive, iterate entries, extract bytes.
//!
//! The two main types are:
//! - [`Archive`] — parsed, owned archive (holds a copy of the raw bytes).
//! - [`ArchiveReader`] — extraction handle borrowed from an [`Archive`].
//!
//! # Example
//!
//! ```rust,no_run
//! use sevenzippy::{Archive, ArchiveReader};
//!
//! let bytes = std::fs::read("archive.7z").unwrap();
//! let archive = Archive::parse(&bytes).unwrap();
//! println!("{} file(s)", archive.file_count());
//!
//! let reader = archive.reader();
//! let content = reader.extract(0).unwrap();
//! ```

use crate::container;
use crate::error::{SevenZippyError, SevenZippyResult};
use crate::pipeline;

// ── Archive ───────────────────────────────────────────────────────────────────

/// A parsed, owned 7z archive.
///
/// Holds a copy of the original bytes so that [`ArchiveReader`] can extract
/// files without the caller keeping the original `&[u8]` alive.
pub struct Archive {
    /// Parsed container metadata (includes packed_streams inside).
    header: container::Header,
    /// The owned archive bytes; `packed_data` is a view into them.
    bytes: Vec<u8>,
    /// Where the packed data region sits inside `bytes`.
    packed_offset: usize,
    packed_len: usize,
}

impl Archive {
    /// Parse a `.7z` archive from its raw bytes.
    ///
    /// Allocates an owned copy of the packed data so the input slice can be
    /// dropped after this call returns.
    ///
    /// # Errors
    ///
    /// Propagates all errors from [`container::Archive::parse`].
    pub fn parse(bytes: &[u8]) -> SevenZippyResult<Archive> {
        let c = container::Archive::parse_with_decoder(bytes, Some(&decode_encoded_header_folder))?;
        Ok(Archive {
            header: c.header,
            bytes: c.packed_data.to_vec(),
            packed_offset: 0,
            packed_len: c.packed_data.len(),
        })
    }

    /// Parse a `.7z` archive from an owned byte vector, reusing its
    /// allocation for the packed-data region (the zero-copy path the CLI
    /// and census use).
    ///
    /// # Errors
    ///
    /// Propagates all errors from [`container::Archive::parse`].
    pub fn from_vec(bytes: Vec<u8>) -> SevenZippyResult<Archive> {
        let c =
            container::Archive::parse_with_decoder(&bytes, Some(&decode_encoded_header_folder))?;
        let base = bytes.as_ptr() as usize;
        let packed_ptr = c.packed_data.as_ptr() as usize;
        let packed_len = c.packed_data.len();
        let packed_offset = packed_ptr.checked_sub(base).ok_or_else(|| {
            SevenZippyError::invalid_header("packed data outside the owned buffer")
        })?;
        Ok(Archive {
            header: c.header,
            bytes,
            packed_offset,
            packed_len,
        })
    }

    /// The owned packed-data region as a slice.
    fn packed_bytes(&self) -> &[u8] {
        &self.bytes[self.packed_offset..self.packed_offset + self.packed_len]
    }

    /// The whole packed-data region (all folders' packed streams) for
    /// debuggers, fuzz targets, and samplers; empty when the archive has no
    /// stream region.
    pub fn packed_region(&self) -> Option<&[u8]> {
        (self.packed_len > 0)
            .then_some(&self.bytes[self.packed_offset..self.packed_offset + self.packed_len])
    }

    /// Borrow an [`ArchiveReader`] that can extract file contents.
    pub fn reader(&self) -> ArchiveReader<'_> {
        ArchiveReader { archive: self }
    }

    /// Number of logical files stored in the archive.
    pub fn file_count(&self) -> usize {
        self.header.files.len()
    }

    /// Name of the file at `idx`, or `None` if `idx` is out of range.
    pub fn file_name(&self, idx: usize) -> Option<&str> {
        self.header.files.get(idx).map(|f| f.name.as_str())
    }

    /// Access the parsed container header directly.
    pub fn header(&self) -> &container::Header {
        &self.header
    }
}

// ── ArchiveReader ─────────────────────────────────────────────────────────────

/// Extraction handle borrowed from an [`Archive`].
pub struct ArchiveReader<'a> {
    archive: &'a Archive,
}

impl<'a> ArchiveReader<'a> {
    /// Extract the unpacked bytes for file `idx`.
    ///
    /// For Phase C (Copy-only, one file per folder), `idx` maps directly to
    /// folder `idx`.
    ///
    /// # Errors
    ///
    /// - [`SevenZippyError::InvalidArgument`] if `idx` is out of range.
    /// - [`SevenZippyError::InvalidHeader`] if the archive has no stream metadata.
    /// - Any error from the coder pipeline (truncated data, unsupported coder, …).
    pub fn extract(&self, idx: usize) -> SevenZippyResult<Vec<u8>> {
        let file_count = self.archive.file_count();
        if idx >= file_count {
            return Err(SevenZippyError::invalid_argument(format!(
                "file index {idx} out of range (archive has {file_count} files)"
            )));
        }

        let ms =
            self.archive.header.main_streams.as_ref().ok_or_else(|| {
                SevenZippyError::invalid_header("archive has no main-streams info")
            })?;

        // For Phase C: one folder per file.
        // The folder index equals the file index.
        if idx >= ms.folders.len() {
            return Err(SevenZippyError::invalid_header(format!(
                "file {idx} has no corresponding folder (only {} folders)",
                ms.folders.len()
            )));
        }

        let folder = &ms.folders[idx];

        // Locate the packed bytes for this folder (one slice per packed stream).
        let packed_refs = self.packed_slices_for_folder(folder, ms)?;

        pipeline::decode_folder(folder, &packed_refs)
    }

    /// Extract file `idx` from an AES-encrypted archive using the given password.
    ///
    /// For non-encrypted folders, this is identical to [`extract`](Self::extract).
    /// For AES folders, the password is used to derive the decryption key.
    #[cfg(feature = "aes")]
    pub fn extract_with_password(&self, idx: usize, password: &str) -> SevenZippyResult<Vec<u8>> {
        let file_count = self.archive.file_count();
        if idx >= file_count {
            return Err(SevenZippyError::invalid_argument(format!(
                "file index {idx} out of range (archive has {file_count} files)"
            )));
        }

        let ms =
            self.archive.header.main_streams.as_ref().ok_or_else(|| {
                SevenZippyError::invalid_header("archive has no main-streams info")
            })?;

        if idx >= ms.folders.len() {
            return Err(SevenZippyError::invalid_header(format!(
                "file {idx} has no corresponding folder (only {} folders)",
                ms.folders.len()
            )));
        }

        let folder = &ms.folders[idx];
        let packed_refs = self.packed_slices_for_folder(folder, ms)?;

        pipeline::decode_folder_with_password(folder, &packed_refs, password)
    }

    /// Extract all files, returning `(name, bytes)` pairs.
    ///
    /// Archives store one folder per file, so files are independent decode
    /// jobs; `extract_all_parallel_with_threads` fans the decodes out over a
    /// scoped worker pool and reassembles results in file order.
    pub fn extract_all_parallel_with_threads(
        &self,
        threads: usize,
    ) -> SevenZippyResult<Vec<(String, Vec<u8>)>> {
        let file_count = self.archive.file_count();
        if file_count == 0 {
            return Ok(Vec::new());
        }
        let workers = threads
            .max(1)
            .min(file_count)
            .min(std::thread::available_parallelism().map_or(1, |n| n.get()));

        let per_worker = file_count.div_ceil(workers);
        type SlotResult = Option<(String, Vec<u8>)>;
        let mut slots: Vec<Option<SlotResult>> = (0..file_count).map(|_| None).collect();
        std::thread::scope(|scope| {
            let mut handles = Vec::new();
            for chunk_start in (0..file_count).step_by(per_worker) {
                let chunk_end = (chunk_start + per_worker).min(file_count);
                handles.push(scope.spawn(move || {
                    let mut out = Vec::with_capacity(chunk_end - chunk_start);
                    for idx in chunk_start..chunk_end {
                        let outcome = (|| {
                            let name = self.archive.file_name(idx).unwrap_or("").to_string();
                            let bytes = self.extract(idx)?;
                            Ok((name, bytes))
                        })();
                        out.push((idx, outcome));
                    }
                    out
                }));
            }
            /// Per-thread result chunks: file index, decode outcome.
            type ChunkResults = Vec<(usize, SevenZippyResult<(String, Vec<u8>)>)>;
            let mut joined: Vec<ChunkResults> = Vec::with_capacity(handles.len());
            for handle in handles {
                joined.push(handle.join().unwrap_or_else(|panicked| {
                    panic!("decode thread crashed: {panicked:?}");
                }));
            }
            for chunk in joined {
                for (idx, outcome) in chunk.into_iter() {
                    match outcome {
                        Ok(pair) => slots[idx] = Some(Some(pair)),
                        Err(e) => {
                            // Any decode failure aborts the whole extraction
                            // with the original error.
                            return Err(e);
                        }
                    }
                }
            }
            Ok(())
        })?;

        let mut out = Vec::with_capacity(file_count);
        for slot in slots {
            match slot {
                Some(Some(pair)) => out.push(pair),
                _ => {
                    return Err(SevenZippyError::invalid_argument(
                        "a file was never decoded",
                    ))
                }
            }
        }
        Ok(out)
    }

    // ── Internal helpers ──────────────────────────────────────────────────────

    /// Return the packed-data slices for a folder, one per unbound input stream.
    ///
    /// For a single-coder folder with one packed stream, returns a `Vec` with one
    /// element. For a BCJ2 folder with four packed streams, returns four elements.
    ///
    /// The mapping uses `folder.packed_stream_indices` (absolute packed-stream
    /// indices) to look up sizes from `pack_sizes` and offsets from `pack_pos`.
    fn packed_slices_for_folder(
        &self,
        folder: &container::Folder,
        ms: &container::UnpackedStreams,
    ) -> SevenZippyResult<Vec<&'a [u8]>> {
        // Build the global packed-stream offset table.
        let fallback_sizes: Vec<u64>;
        let (pack_pos, pack_sizes) = if let Some(ps) = self.archive.header.packed_streams.as_ref() {
            (ps.pack_pos as usize, ps.pack_sizes.as_slice())
        } else {
            // Fall back: derive from folder unpack sizes (valid for Copy-only archives).
            // In this case there is exactly one packed stream per folder, and
            // packed_stream_indices is [0].
            fallback_sizes = ms
                .folders
                .iter()
                .map(|f| f.unpack_sizes.first().copied().unwrap_or(0))
                .collect();
            (0usize, fallback_sizes.as_slice())
        };

        // Build cumulative byte offsets into packed_data for each global packed stream.
        // offsets[i] = byte offset within packed_data where stream i starts.
        // pack_pos is the offset of the first stream within packed_data.
        let stream_count = pack_sizes.len();
        let mut stream_starts = Vec::with_capacity(stream_count);
        let mut running = pack_pos;
        for &sz in pack_sizes {
            stream_starts.push(running);
            running += sz as usize;
        }

        let full = self.archive.packed_bytes();
        let mut result = Vec::with_capacity(folder.packed_stream_indices.len());

        // Determine the base stream index for this folder by counting how many
        // packed streams are consumed by all prior folders.
        let base_stream_idx: usize = ms
            .folders
            .iter()
            .take_while(|f| !std::ptr::eq(*f, folder))
            .map(|f| f.packed_stream_indices.len())
            .sum();

        for local_idx in 0..folder.packed_stream_indices.len() {
            let abs_idx = base_stream_idx + local_idx;
            if abs_idx >= stream_count {
                return Err(SevenZippyError::invalid_header(format!(
                    "packed stream index {abs_idx} out of range (only {stream_count} streams)"
                )));
            }
            let data_start = stream_starts[abs_idx];
            let data_end = data_start + pack_sizes[abs_idx] as usize;
            if data_end > full.len() {
                return Err(SevenZippyError::truncated(format!(
                    "packed stream {abs_idx} [{data_start}..{data_end}] out of range \
                     (packed_data len={})",
                    full.len()
                )));
            }
            result.push(&full[data_start..data_end]);
        }

        Ok(result)
    }
}

/// Decode an `0x17 EncodedHeader`'s embedded folder — the callback the
/// container parser invokes through [`Archive::parse`]/[`Archive::from_vec`].
///
/// This is the single production decode route for header streams: the same
/// `pipeline::decode_folder` the file data uses (so LZMA / chains / AES
/// behaviors inside header folders match the corpus behavior).
pub(crate) fn decode_encoded_header_folder(
    folder: &container::Folder,
    packed_refs: &[&[u8]],
) -> SevenZippyResult<Vec<u8>> {
    pipeline::decode_folder(folder, packed_refs)
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture_path(name: &str) -> std::path::PathBuf {
        let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        manifest.join("corpora/fixtures/archives").join(name)
    }

    #[test]
    fn extract_copy_only_fixture() {
        let path = fixture_path("copy_only.7z");
        let bytes = std::fs::read(&path)
            .unwrap_or_else(|e| panic!("could not read {}: {e}", path.display()));
        let archive = Archive::parse(&bytes).unwrap();
        assert_eq!(archive.file_count(), 1);
        assert_eq!(archive.file_name(0), Some("8z-fixture-input.txt"));

        let content = archive.reader().extract(0).unwrap();
        assert_eq!(content, b"Hello, 7z umbrella!");
    }

    #[test]
    fn extract_copy_only_64k_fixture() {
        let path = fixture_path("copy_only_64k.7z");
        let bytes = std::fs::read(&path)
            .unwrap_or_else(|e| panic!("could not read {}: {e}", path.display()));
        let archive = Archive::parse(&bytes).unwrap();
        assert_eq!(archive.file_count(), 1);
        assert_eq!(archive.file_name(0), Some("random_64k.bin"));

        let content = archive.reader().extract(0).unwrap();
        assert_eq!(content.len(), 65536);
    }

    #[test]
    fn out_of_range_index_is_error() {
        let path = fixture_path("copy_only.7z");
        let bytes = std::fs::read(&path).unwrap();
        let archive = Archive::parse(&bytes).unwrap();
        let result = archive.reader().extract(1); // only 1 file (index 0)
        assert!(result.is_err());
    }
}
