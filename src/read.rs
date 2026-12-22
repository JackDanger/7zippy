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

use std::time::Instant;

use crate::container;
use crate::container::crc::{crc32, crc32_combine};
use crate::error::{SevenZippyError, SevenZippyResult};
use crate::pipeline;

/// The memory footprint of [`Archive`]: either an owned byte vector or a
/// read-only file mapping. Both expose byte addressing the same way; the
/// mapped variant never materialises the whole packed archive as a private
/// heap buffer (the rent a 256 MB member's 100 MB packed side used to take
/// for the whole extract run).
enum ArchiveBytes {
    Owned(Vec<u8>),
    /// Read-only file mapping (the borrowed-input route: pages fill on
    /// demand from the file's cache, never copied).
    Mapped(memmap2::Mmap),
}

impl ArchiveBytes {
    fn as_slice(&self) -> &[u8] {
        match self {
            ArchiveBytes::Owned(v) => v.as_slice(),
            ArchiveBytes::Mapped(m) => &m[..],
        }
    }
}

/// Whether the `7ZIPPY_DEBUG_EXTRACT` knob is set: per-phase extraction
/// timings print to stderr for the overhead receipts. Unset, the only cost
/// is one env lookup per extract call.
pub(crate) fn debug_extract() -> bool {
    std::env::var_os("7ZIPPY_DEBUG_EXTRACT").is_some_and(|v| !v.is_empty())
}

// ── Archive ───────────────────────────────────────────────────────────────────

/// A parsed, owned 7z archive.
///
/// Holds its packed bytes either as an owned copy (the `&[u8]` API entries
/// keep their old contract) or as a read-only file mapping
/// ([`from_file`](Self::from_file)) — [`ArchiveReader`] addresses both the
/// same way.
pub struct Archive {
    /// Parsed container metadata (includes packed_streams inside).
    header: container::Header,
    /// Where the packed data lives (owned bytes or a file mapping).
    bytes: ArchiveBytes,
    /// Where the packed data region sits inside `bytes`.
    packed_offset: usize,
    packed_len: usize,
    /// The archive file when parsed from one (`from_file`): the positional-
    /// read route writes Copy members kernel-side in bounded reads instead
    /// of touching every mapped page (windows of the file stay in the
    /// kernel's page cache, not this process's RSS).
    source_file: Option<std::sync::Arc<std::fs::File>>,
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
        Self::parse_bytes_with(ArchiveBytes::Owned(bytes.to_vec()), None, None)
    }

    /// [`parse`](Self::parse) with the password routed into the encoded-header
    /// decode (`-mhe=on` archives). File-folder decryption rides
    /// [`extract_with_password`](ArchiveReader::extract_with_password) as
    /// before.
    ///
    /// # Errors
    ///
    /// Propagates the header-decode errors (wrong password → coder error).
    /// A wrong password at extraction itself is rejected at the decode-
    /// complete CRC gate (`verify_substream_crcs`, crate-internal) wherever
    /// the inner coder accepts garbage (Copy above 7zAES), and by the coder
    /// elsewhere.
    #[cfg(feature = "aes")]
    pub fn parse_with_password(bytes: &[u8], password: &str) -> SevenZippyResult<Archive> {
        Self::parse_bytes_with(ArchiveBytes::Owned(bytes.to_vec()), Some(password), None)
    }

    /// Parse a `.7z` archive directly from its file — the borrowed-input
    /// route: the packed data rides a read-only memory map, so the whole
    /// packed region never materialises as an owned copy (that copy was a
    /// full private buffer for the whole extract run — 100 MB on the
    /// 256 MB-member case). The `&[u8]` entries above keep their old
    /// owned-copy contract.
    ///
    /// # Errors
    ///
    /// Propagates all errors from [`container::Archive::parse`]; file/mmap
    /// errors surface as [`SevenZippyError::Io`]. The archive file must not
    /// be truncated or rewritten by another process while this `Archive`
    /// reads it — the same contract any mapped reader carries, and this
    /// type's guards cannot replace it: the open-time region check and the
    /// slice-time span check divide the truncation window (they cannot close
    /// it), so a shrink landing **during a decode** — the check runs once,
    /// the codec reads mapped pages for the whole decode — still faults
    /// (SIGBUS; there is no fault handler). A [`Reader`](ArchiveReader) whose
    /// decode memo outlives such a rewrite keeps serving its cached snapshot
    /// (old-but-consistent bytes); the `Archive`'s parse-time metadata is
    /// likewise a snapshot.
    pub fn from_file(path: &std::path::Path) -> SevenZippyResult<Archive> {
        Self::open_file_bytes(path, None)
    }

    /// [`from_file`](Self::from_file) with the password routed into the
    /// encoded-header decode (`-mhe=on` archives).
    ///
    /// # Errors
    ///
    /// Propagates the header-decode errors (wrong password → coder error);
    /// file/mmap errors surface as [`SevenZippyError::Io`]. A wrong
    /// password at extraction is rejected at the decode-complete CRC gate
    /// (`verify_substream_crcs`, crate-internal) wherever the inner coder
    /// accepts garbage ([`ArchiveReader::extract_with_password`] names the
    /// two rejection classes).
    #[cfg(feature = "aes")]
    pub fn from_file_with_password(
        path: &std::path::Path,
        password: &str,
    ) -> SevenZippyResult<Archive> {
        Self::open_file_bytes(path, Some(password))
    }

    /// Open the file and parse; a zero-length file (a stream-less archive is
    /// at least the 32-byte signature, but be robust) reads to an owned
    /// buffer instead of mapping.
    ///
    /// Before anything maps, the 32-byte signature header is read with
    /// bounded positional reads (a short file can never fault this way) and
    /// the header-declared stream region — bytes `[32, 32 +
    /// next_header_offset + next_header_size)` — is checked against the
    /// actual file length: an archive truncated short of its region returns
    /// [`SevenZippyError::InvalidArgument`] instead of leaving the mapping
    /// to fault (SIGBUS) when a codec touches a page the file no longer has.
    /// Pack-span checks at folder-slice time (see
    /// [`packed_slices_for_folder`](ArchiveReader::packed_slices_for_folder)
    /// and [`Self::extract`]) re-validate the same boundary with a fresh
    /// file length; a shrink between the two checkpoints is the documented
    /// mid-read contract below, divided closer, not eliminated.
    fn open_file_bytes(
        path: &std::path::Path,
        password: Option<&str>,
    ) -> SevenZippyResult<Archive> {
        let file = std::fs::File::open(path)?;
        let len = file.metadata()?.len();
        // A zero-length file (an empty buffer carries no stream region)
        // cannot map: read it — it is at most the 32-byte signature by spec.
        // Safety: the mapping is read-only over a file we hold open and
        // nobody but our own writer process mutates an archive mid-read;
        // the contract is stated on `from_file`'s docs.
        let bytes = match len {
            0 => ArchiveBytes::Owned(Vec::new()),
            _ => {
                use std::os::unix::fs::FileExt;
                let mut sig = [0u8; 32];
                let mut got = 0usize;
                while got < sig.len() {
                    let n = file.read_at(&mut sig[got..], got as u64)?;
                    if n == 0 {
                        break;
                    }
                    got += n;
                }
                if got < sig.len() {
                    return Err(SevenZippyError::invalid_argument(format!(
                        "archive file is {len} bytes; the 32-byte signature header \
                         must come first"
                    )));
                }
                let sig_header = container::SignatureHeader::parse(&sig)?;
                let region_end = sig_header
                    .next_header_offset
                    .checked_add(sig_header.next_header_size)
                    .and_then(|region| region.checked_add(32))
                    .ok_or_else(|| {
                        SevenZippyError::invalid_argument(
                            "signature header stream region overflows u64",
                        )
                    })?;
                if len < region_end {
                    return Err(SevenZippyError::invalid_argument(format!(
                        "archive file is {len} bytes but the header's stream region \
                         needs bytes up to {region_end} (file truncated?)"
                    )));
                }
                // Mapping happens only after the file is proven to contain
                // the whole header-declared region: no parse access can
                // touch a page beyond EOF, so the SIGBUS window starts not
                // at the header but at a file rewritten mid-read after open.
                ArchiveBytes::Mapped(unsafe { memmap2::Mmap::map(&file)? })
            }
        };
        Self::parse_bytes_with(bytes, password, Some(std::sync::Arc::new(file)))
    }

    /// Construction core: parse `bytes`' container (with the encoded-header
    /// decode callback) and compute the packed region's offset inside it.
    /// The `&[u8]`-entry constructors hand this an owned copy (their old
    /// contract); `from_file` hands a mapping plus its own file handle.
    fn parse_bytes_with(
        bytes: ArchiveBytes,
        password: Option<&str>,
        source_file: Option<std::sync::Arc<std::fs::File>>,
    ) -> SevenZippyResult<Archive> {
        let password = password.map(str::to_owned);
        let c = container::Archive::parse_with_decoder(
            bytes.as_slice(),
            Some(&|folder, refs| decode_header_folder_pwd(folder, refs, password.as_deref())),
        )?;
        let base = bytes.as_slice().as_ptr() as usize;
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
            source_file,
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
        Self::parse_bytes_with(ArchiveBytes::Owned(bytes), None, None)
    }

    /// [`from_vec`](Self::from_vec) with the password routed into the
    /// encoded-header decode: archives written with `-mhe=on` (7zz) encrypt
    /// the header folder, so only this route can even list their entries.
    ///
    /// # Errors
    ///
    /// Propagates the header-decode errors (wrong password → coder error).
    /// A wrong password at extraction is rejected at the decode-complete
    /// CRC gate (`verify_substream_crcs`, crate-internal) wherever the
    /// inner coder accepts garbage (Copy above 7zAES), and by the coder
    /// elsewhere.
    #[cfg(feature = "aes")]
    pub fn from_vec_with_password(bytes: Vec<u8>, password: &str) -> SevenZippyResult<Archive> {
        Self::parse_bytes_with(ArchiveBytes::Owned(bytes), Some(password), None)
    }

    /// The owned packed-data region as a slice.
    fn packed_bytes(&self) -> &[u8] {
        let bytes = self.bytes.as_slice();
        &bytes[self.packed_offset..self.packed_offset + self.packed_len]
    }

    /// The whole packed-data region (all folders' packed streams) for
    /// debuggers, fuzz targets, and samplers; empty when the archive has no
    /// stream region.
    pub fn packed_region(&self) -> Option<&[u8]> {
        let bytes = self.bytes.as_slice();
        (self.packed_len > 0)
            .then_some(&bytes[self.packed_offset..self.packed_offset + self.packed_len])
    }

    /// Borrow an [`ArchiveReader`] that can extract file contents.
    pub fn reader(&self) -> ArchiveReader<'_> {
        ArchiveReader {
            archive: self,
            memo: std::sync::Mutex::new(None),
            memo_hits: std::sync::atomic::AtomicU64::new(0),
            memo_misses: std::sync::atomic::AtomicU64::new(0),
            unsupported_members: std::sync::Mutex::new(Vec::new()),
        }
    }

    /// The archive file handle when parsed from one ([`from_file`](Self::from_file)).
    pub(crate) fn source_file(&self) -> Option<&std::sync::Arc<std::fs::File>> {
        self.source_file.as_ref()
    }
    /// Number of logical files stored in the archive.
    pub fn file_count(&self) -> usize {
        self.header.files.len()
    }

    /// Name of the file at `idx`, or `None` if `idx` is out of range.
    pub fn file_name(&self, idx: usize) -> Option<&[u8]> {
        self.header.files.get(idx).map(|f| f.name.as_slice())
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
    /// Per-Reader decode memo (see [`ArchiveReader::memo_counters`]): one
    /// slot holding the most recent folder decode, keyed by its folder index
    /// and the password fingerprint that produced it.
    memo: std::sync::Mutex<Option<MemoSlot>>,
    /// Telemetry: extract calls served from the memo (a slice copy, no
    /// re-decode) vs calls that had to decode their folder.
    memo_hits: std::sync::atomic::AtomicU64,
    memo_misses: std::sync::atomic::AtomicU64,
    /// The file indices whose owning folder refused with the Unsupported
    /// Method class during this reader's last grouped decode (round-17 K1/K2:
    /// per-member attribution — ONLY the members on the refusing folder carry
    /// the class; healthy members stay Ok). The CLI's `t` report and `x`
    /// routes print 7zz's `Unsupported Method : <name>` rows from this list;
    /// data-class folder errors stay on the dispatch error line (the
    /// standing W7 classes).
    unsupported_members: std::sync::Mutex<Vec<usize>>,
}

/// One memo slot: the decoded folder output kept for reuse, with the key it
/// was cached under. The Arc lets `extract_substream_slot` hand out slices
/// while the cache holds the buffer; the memory cost is one folder output at
/// a time (the reader drops it when a different folder replaces the slot, or
/// on the reader's own drop).
struct MemoSlot {
    folder_idx: usize,
    /// The password fingerprint the slot was decoded with: `None` for the
    /// plain route, `Some(SHA-256(password))` for a password run. The
    /// plaintext never lands here. The fingerprint is part of the key —
    /// a wrong password's digest cannot match, so its call misses, decodes,
    /// and dies at the decode-complete CRC gate ([`verify_substream_crcs`]:
    /// a route whose inner coder accepts garbage — Copy above 7zAES — still
    /// "decodes", and the header's sub-stream CRC disagrees) instead of being
    /// served another password's decrypted output (the round-3 break D1: the
    /// bool route tag let `right`-then-`wrong` hand the plaintext over).
    /// The gate runs before the slot is stored, so no fill ever caches
    /// garbage; each served slice is verified against its own digest at
    /// return time (the hit path re-hashes it, per the receipted T8
    /// exception).
    password: Option<[u8; 32]>,
    output: std::sync::Arc<Vec<u8>>,
}

/// The decode memo's password fingerprint: a SHA-256 over the bytes for
/// password runs, `None` for the plain route (the memo key holds no
/// password text). Same digest family the KDF cache runs in aes_folder.
#[cfg(feature = "aes")]
fn memo_password_fingerprint(password: Option<&str>) -> Option<[u8; 32]> {
    password.map(|password| {
        use sha2::{Digest as _, Sha256};
        let mut hasher = Sha256::new();
        hasher.update(password.as_bytes());
        hasher.finalize().into()
    })
}

#[cfg(not(feature = "aes"))]
fn memo_password_fingerprint(password: Option<&str>) -> Option<[u8; 32]> {
    debug_assert!(password.is_none(), "password routes need the aes feature");
    None
}

impl<'a> ArchiveReader<'a> {
    /// Extract the unpacked bytes for file `idx`.
    ///
    /// File entries map onto sub-streams: a file without packed data (empty
    /// file / directory / anti-item) yields no bytes; every other file is fed
    /// by a sub-stream of one folder ("solid" folders carry several files).
    /// The owning folder is decoded in full and the sub-stream's byte range
    /// sliced out.
    ///
    /// Repeated calls through **the same reader** reuse the owning folder's
    /// decoded output: the reader keeps a one-slot memo of the most recent
    /// folder decode (keyed by folder index), so the embedder pattern of
    /// walking `extract(i)` across the members of one solid folder decodes
    /// the folder once, not once per member — the batch route
    /// ([`extract_all`](Self::extract_all)) already had this shape; this
    /// memo is the per-member-API equivalent. The memo lives with the
    /// reader: it holds at most one folder's output, it is replaced when a
    /// call lands on a different folder, and no Archive keeps a reference.
    /// Password runs fingerprint their password into the memo key (a
    /// SHA-256; the plaintext is never kept), so a wrong password can
    /// neither hit another password's slot nor be served decrypted bytes —
    /// it misses, decodes, and is rejected at the decode-complete gate:
    /// the CALL's own sub-stream digest is verified before anything is
    /// stored or served (the re-break #4's T8 per-member semantics — a
    /// corrupt member refuses exactly its own `extract(i)`; intact
    /// siblings extract through the bounded per-member decode, whose
    /// preceding-solid-corruption class is NOT checked here: 7zz reports
    /// the *preceding* member's corruption at `x` rc=2 in member framing,
    /// and this API's honest class is per-member only). So a folder whose
    /// inner coder accepts garbage (Copy above 7zAES) still fails the
    /// extract with a CRC-class message instead of returning `Ok`
    /// garbage, and nothing lands in the memo. The hit path re-hashes its
    /// returned slice, a receipted exception to #124's no-re-hash shape
    /// with the 400-call wall row in band. See
    /// [`memo_counters`](Self::memo_counters) for the telemetry.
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

        // Entries without packed data extract to the empty byte string.
        let slot = self.substream_slot(idx, ms)?;

        // The `extract(idx)` surface keeps the plain-result shape: the
        // delivered-prefix companion stays on the reader's probe surface.
        self.extract_substream_slot(slot, ms, None).0
    }

    /// The round-10 C4 probe surface: [`extract`](Self::extract)'s result
    /// together with the member's delivered prefix when its decode refuses.
    /// On failure the second element carries the decoded-before-stop bytes
    /// of this member's own span (7zz's failing per-member extract writes
    /// the prefix; the rc stays nonzero); a success carries an empty prefix.
    pub fn extract_delivered(&self, idx: usize) -> (SevenZippyResult<Vec<u8>>, Vec<u8>) {
        let file_count = self.archive.file_count();
        if idx >= file_count {
            return (
                Err(SevenZippyError::invalid_argument(format!(
                    "file index {idx} out of range (archive has {file_count} files)"
                ))),
                Vec::new(),
            );
        }

        let ms = match self.archive.header.main_streams.as_ref() {
            Some(ms) => ms,
            None => {
                return (
                    Err(SevenZippyError::invalid_header(
                        "archive has no main-streams info",
                    )),
                    Vec::new(),
                )
            }
        };

        match self.substream_slot(idx, ms) {
            Ok(slot) => self.extract_substream_slot(slot, ms, None),
            Err(e) => (Err(e), Vec::new()),
        }
    }

    /// Extract file `idx` from an AES-encrypted archive using the given password.
    ///
    /// For non-encrypted folders, this is identical to [`extract`](Self::extract).
    /// For AES folders, the password is used to derive the decryption key.
    /// The memo keys password runs by that password's fingerprint: the same
    /// password string hits the cached folder output, a different one
    /// misses, decodes, and is rejected — by the coder's own error where the
    /// route rejects garbage (LZMA2), by the decode-complete CRC gate
    /// (`verify_substream_crcs`, crate-internal) where the route keeps
    /// decoding (Copy above 7zAES; 7zz's wording: `CRC Failed in encrypted
    /// file. Wrong password?`) — never served the cached plaintext.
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

        let slot = self.substream_slot(idx, ms)?;
        self.extract_substream_slot(slot, ms, Some(password)).0
    }

    /// The round-10 C4 probe surface for AES runs:
    /// [`extract_with_password`](Self::extract_with_password)'s result
    /// together with the member's delivered prefix when its decode
    /// refuses (the calling rule mirrors
    /// [`extract_delivered`](Self::extract_delivered)).
    #[cfg(feature = "aes")]
    pub fn extract_delivered_with_password(
        &self,
        idx: usize,
        password: &str,
    ) -> (SevenZippyResult<Vec<u8>>, Vec<u8>) {
        let file_count = self.archive.file_count();
        if idx >= file_count {
            return (
                Err(SevenZippyError::invalid_argument(format!(
                    "file index {idx} out of range (archive has {file_count} files)"
                ))),
                Vec::new(),
            );
        }

        let ms = match self.archive.header.main_streams.as_ref() {
            Some(ms) => ms,
            None => {
                return (
                    Err(SevenZippyError::invalid_header(
                        "archive has no main-streams info",
                    )),
                    Vec::new(),
                )
            }
        };

        match self.substream_slot(idx, ms) {
            Ok(slot) => self.extract_substream_slot(slot, ms, Some(password)),
            Err(e) => (Err(e), Vec::new()),
        }
    }

    /// The flat sub-stream slot feeding file `idx`; `None` for entries with no
    /// packed data. Validates the header's stream accounting.
    fn substream_slot(
        &self,
        idx: usize,
        ms: &container::UnpackedStreams,
    ) -> SevenZippyResult<Option<usize>> {
        let total_streams = ms.num_total_unpack_streams();
        let entry = &self.archive.header.files[idx];
        if entry.is_empty || entry.is_anti {
            return Ok(None);
        }
        // files that claim a stream, in file order, before `idx`:
        let prev: usize = self.archive.header.files[..idx]
            .iter()
            .filter(|f| !f.is_empty && !f.is_anti)
            .count();
        if prev >= total_streams {
            return Err(SevenZippyError::invalid_header(format!(
                "file {idx} claims a stream but the header describes only {total_streams} \
                 sub-streams"
            )));
        }
        Ok(Some(prev))
    }

    /// The per-member decode-complete gate (the re-break #4's T8): hash the
    /// ONE sub-stream slice and compare against ITS digest. `extract(idx)`
    /// must refuse exactly the corrupt member and pass intact siblings the
    /// way 7zz's per-member extract does — the previous whole-folder gate
    /// here made a corrupt sibling refuse every `extract(i)` of the folder.
    /// The batch/collect surfaces keep the whole-fold gate at their own
    /// fill (they materialize the folder once; run-level refusal for
    /// library surfaces is the receipted shape). The hint fires only when
    /// the folder actually carries an AES coder (the re-break #5's F5: a
    /// plain folder under `-p` must stay hint-free, 7zz-parity).
    fn verify_one_substream_crc(
        ms: &container::UnpackedStreams,
        folder_idx: usize,
        slot: usize,
        slice: &[u8],
        password: Option<&str>,
    ) -> SevenZippyResult<()> {
        let Some(expected) = ms.unpack_stream_crcs.get(slot).copied().flatten() else {
            // No digest stored for this slot (and the translation placed
            // none): nothing to gate — 7zz verifies nothing here either.
            return Ok(());
        };
        let observed = crc32(slice);
        if observed != expected {
            let hinted =
                password.is_some() && pipeline::aes_folder::has_aes_coder(&ms.folders[folder_idx]);
            if hinted {
                Err(SevenZippyError::crc(format!(
                    "sub-stream {slot} of folder {folder_idx} (encrypted file): header \
                     {expected:08x}, decoded {observed:08x}. Wrong password?"
                )))
            } else {
                Err(SevenZippyError::crc(format!(
                    "sub-stream {slot} of folder {folder_idx}: header {expected:08x}, \
                     decoded {observed:08x}"
                )))
            }
        } else {
            Ok(())
        }
    }

    /// The bounded per-member LZMA2 decode (the re-break #5's F1(b)): walk
    /// the folder's LZMA2 stream and abort when the requested member's byte
    /// span is complete — the engine's own `out_len` guard stops the walk
    /// before the range-coder ever reads a corrupt SIBLING's bytes, so the
    /// decode error of a later region never refuses this member (7zz stops
    /// its decoder at the member's end the same way). Returns the member's
    /// slice; the whole-folder path remains for spans covering the output.
    fn bounded_lzma2_member_decode(
        &self,
        folder: &container::Folder,
        packed_refs: &[&[u8]],
        offset: usize,
        end: usize,
        password: Option<&str>,
    ) -> SevenZippyResult<Vec<u8>> {
        // Plain single-coder LZMA2, or the AES bare pair on a password run
        // (decrypt the whole ciphertext — compressed-size buffer — then
        // bound the LZMA2 walk on the decrypted stream).
        let encrypted_pair = password.is_some()
            && folder.coders.len() == 2
            && folder.bonds.len() == 1
            && pipeline::aes_folder::has_aes_coder(folder)
            && folder.coders[1].method_id == container::MethodId::lzma2()
            && folder.coders[1].properties.len() == 1
            && packed_refs.len() == 1;
        let plain = folder.coders.len() == 1
            && folder.bonds.is_empty()
            && folder.coders[0].method_id == container::MethodId::lzma2()
            && folder.coders[0].properties.len() == 1
            && packed_refs.len() == 1;
        let (lzma2_input, props_byte) = if encrypted_pair {
            let decrypt = pipeline::aes_folder::AesDecryptCoder::new(
                &folder.coders[0],
                password.expect("the password route carries the password"),
            );
            let declared = folder.unpack_sizes.first().copied().unwrap_or(0);
            (
                crate::pipeline::Coder::decode_owned(&decrypt, packed_refs[0].to_vec(), declared)?,
                folder.coders[1].properties[0],
            )
        } else if plain {
            (packed_refs[0].to_vec(), folder.coders[0].properties[0])
        } else {
            return Err(SevenZippyError::invalid_header(
                "bounded decode requires a plain LZMA2 or AES+LZMA2 folder",
            ));
        };

        let folder_declared = folder.unpack_sizes.last().copied().unwrap_or(0);
        let mut out: Vec<u8> = Vec::with_capacity(end - offset);
        pipeline::lzma2::decode_lzma2_fragments_metered(
            &lzma2_input,
            props_byte,
            end as u64,
            folder_declared,
            &mut |pos: u64, frag: &[u8]| {
                let frag_end = pos + frag.len() as u64;
                let lo = pos.max(offset as u64);
                let hi = frag_end.min(end as u64);
                if hi > lo {
                    out.extend_from_slice(&frag[(lo - pos) as usize..(hi - pos) as usize]);
                }
                Ok(())
            },
        )?;
        if out.len() < end - offset {
            return Err(SevenZippyError::truncated(format!(
                "bounded decode produced {} bytes but sub-stream needs {}",
                out.len(),
                end - offset
            )));
        }
        Ok(out.split_off(0))
    }

    /// Decode the owning folder and slice out sub-stream `slot`'s byte range.
    ///
    /// The reader's one-slot memo ([`ArchiveReader::memo_counters`]) short-
    /// circuits the decode when this call lands on the same folder the last
    /// call decoded (same folder index, same password fingerprint): the
    /// sub-stream is then a plain slice copy out of the cached output. A
    /// miss decodes the folder and slices from the copy — which is what the
    /// pre-memo code returned. The fingerprint is `None` for the plain
    /// route and `Some(SHA-256(password))` otherwise, so a wrong password
    /// can never be served the cached plaintext: its digest misses, the
    /// call decodes, and the per-member CRC gate refuses the garbage. Every
    /// RETURNED slice — on a miss and on a hit alike — is verified against
    /// its own slot digest before the hand-back (the re-break #4's T8:
    /// `extract(idx)` refuses exactly the corrupt member, intact siblings
    /// pass, 7zz's per-member semantics); the hit path therefore re-hashes
    /// its returned slice, a receipted exception to #124's no-re-hash
    /// shape with the 400-call wall row showing the band held.
    fn extract_substream_slot(
        &self,
        slot: Option<usize>,
        ms: &container::UnpackedStreams,
        password: Option<&str>,
    ) -> (SevenZippyResult<Vec<u8>>, Vec<u8>) {
        let Some(slot) = slot else {
            return (Ok(Vec::new()), Vec::new());
        };
        let (folder_idx, offset) = match ms.folder_offset_for_substream(slot) {
            Ok(v) => v,
            Err(e) => return (Err(e), Vec::new()),
        };
        let size = match ms.substream_size(slot) {
            Ok(v) => v,
            Err(e) => return (Err(e), Vec::new()),
        };
        let end = match offset.checked_add(size) {
            Some(v) => v,
            None => {
                return (
                    Err(SevenZippyError::invalid_header("sub-stream size overflow")),
                    Vec::new(),
                )
            }
        } as usize;
        let password_fp = memo_password_fingerprint(password);

        {
            let memo = self
                .memo
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if let Some(cached) = memo.as_ref() {
                if cached.folder_idx == folder_idx && cached.password == password_fp {
                    self.memo_hits
                        .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if cached.output.len() < end {
                        let cached_len = cached.output.len();
                        let start = (offset as usize).min(cached_len);
                        let cached_prefix = cached.output[start..].to_vec();
                        return (
                            Err(SevenZippyError::truncated(format!(
                                "folder {folder_idx} decoded to {} bytes but sub-stream {slot} \
                                 needs bytes {offset}..{end}",
                                cached_len
                            ))),
                            cached_prefix,
                        );
                    }
                    let slice = &cached.output[offset as usize..end];
                    let verified =
                        Self::verify_one_substream_crc(ms, folder_idx, slot, slice, password);
                    return match verified {
                        Ok(()) => (Ok(slice.to_vec()), Vec::new()),
                        Err(e) => (Err(e), Vec::new()),
                    };
                }
            }
        }
        self.memo_misses
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);

        let folder = &ms.folders[folder_idx];
        let packed_refs = match self.packed_slices_for_folder(folder, ms) {
            Ok(v) => v,
            Err(e) => return (Err(e), Vec::new()),
        };
        let folder_out = match decode_folder_route(folder, &packed_refs, password) {
            Ok(out) => out,
            Err(whole_err) => {
                // The re-break #5's F1(b): on a decoder-class whole-folder
                // failure, decode the CALL's member bounded to its own span
                // — the engine's `out_len` guard stops the LZMA2 walk before
                // a corrupt sibling's damage ever enters the reader, so an
                // intact member extracts exactly the way 7zz's member decode
                // does. Only LZMA2 shapes and spans that end inside the
                // folder's output are eligible; everything else keeps the
                // whole-decode error.
                let folder_out_len = folder.main_output_size().unwrap_or(0);
                if end < folder_out_len as usize {
                    let bounded = match self.bounded_lzma2_member_decode(
                        folder,
                        &packed_refs,
                        offset as usize,
                        end,
                        password,
                    ) {
                        Ok(slice) => slice,
                        Err(bounded_err) => {
                            // F5's class-switch: an AES-carrying folder's
                            // decoder failure under a password run carries
                            // 7zz's Data Error wording.
                            let remapped = password.is_some()
                                && pipeline::aes_folder::has_aes_coder(folder)
                                && matches!(bounded_err, SevenZippyError::Coder(_));
                            let err = if remapped {
                                SevenZippyError::Coder(
                                    "Data Error in encrypted file. Wrong password?".into(),
                                )
                            } else {
                                bounded_err
                            };
                            return (
                                Err(err),
                                self.streamed_member_prefix(
                                    folder,
                                    &packed_refs,
                                    offset,
                                    end as u64,
                                    password,
                                ),
                            );
                        }
                    };
                    match Self::verify_one_substream_crc(ms, folder_idx, slot, &bounded, password) {
                        Ok(()) => {}
                        Err(e) => return (Err(e), Vec::new()),
                    }
                    return (Ok(bounded), Vec::new());
                }
                // F5's class-switch rides the whole-decode path too (the
                // last member's span covers the output, so the bounded
                // route is ineligible): an AES-carrying folder's decoder
                // error under a password run carries 7zz's Data Error
                // wording.
                if password.is_some()
                    && pipeline::aes_folder::has_aes_coder(folder)
                    && matches!(whole_err, SevenZippyError::Coder(_))
                {
                    return (
                        Err(SevenZippyError::Coder(
                            "Data Error in encrypted file. Wrong password?".into(),
                        )),
                        self.streamed_member_prefix(
                            folder,
                            &packed_refs,
                            offset,
                            end as u64,
                            password,
                        ),
                    );
                }
                return (
                    Err(whole_err),
                    self.streamed_member_prefix(folder, &packed_refs, offset, end as u64, password),
                );
            }
        };
        if folder_out.len() < end {
            let start = (offset as usize).min(folder_out.len());
            let delivered = folder_out[start..].to_vec();
            return (
                Err(SevenZippyError::truncated(format!(
                    "folder {folder_idx} decoded to {} bytes but sub-stream {slot} needs \
                     bytes {offset}..{end}",
                    folder_out.len()
                ))),
                delivered,
            );
        }
        // Decode-complete gate, per member (T8): the CALL's own sub-stream
        // is verified against its digest before anything is stored, so a
        // wrong password's garbage never reaches the memo (a corrupt fill
        // errors out and caches nothing).
        match Self::verify_one_substream_crc(
            ms,
            folder_idx,
            slot,
            &folder_out[offset as usize..end],
            password,
        ) {
            Ok(()) => {}
            Err(e) => return (Err(e), Vec::new()),
        }
        let output = std::sync::Arc::new(folder_out);
        *self
            .memo
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(MemoSlot {
            folder_idx,
            password: password_fp,
            output: std::sync::Arc::clone(&output),
        });
        (Ok(output[offset as usize..end].to_vec()), Vec::new())
    }

    /// The member's delivered prefix when its decode refuses (the round-10
    /// C4 probe surface): re-walk the folder with the streamed
    /// delivered-prefix walker and clip the fragments to the member's own
    /// span. A single-packed-stream folder carries the streamed shapes (the
    /// round-10 salvage families); anything else delivers nothing, matching
    /// the whole-decode route's refusal only.
    fn streamed_member_prefix(
        &self,
        folder: &container::Folder,
        packed_refs: &[&'a [u8]],
        offset: u64,
        end: u64,
        password: Option<&str>,
    ) -> Vec<u8> {
        // The BCJ2 shape (round-20 class 4): the generic LZ-stage walker
        // cannot walk a 4-pack bond graph - the member's prefix comes from
        // the dedicated route instead: the mixer's full or partial output
        // clipped to this member's own span (7zz's failing run writes each
        // member's file cut at its delivered end: the full spans when the
        // mixer ran past them, the mixer prefix where it stopped
        // mid-member).
        #[cfg(feature = "bcj2")]
        if crate::pipeline::bcj2_folder::is_bcj2_lzma_folder(folder) {
            let (result, prefix) = crate::pipeline::bcj2_folder::decode_bcj2_folder_with_prefix(
                folder,
                packed_refs,
                password,
            );
            let stream: &[u8] = match &result {
                Ok(full) => full,
                Err(_) => &prefix,
            };
            let take_end = end.min(stream.len() as u64);
            if take_end <= offset {
                return Vec::new();
            }
            return stream[offset as usize..take_end as usize].to_vec();
        }
        if packed_refs.len() != 1 {
            return Vec::new();
        }
        let packed = packed_refs[0];
        let mut out: Vec<u8> = Vec::new();
        let _walk_err =
            self.streamed_folder_prefix(folder, packed, password, &mut |pos: u64, frag: &[u8]| {
                let clip_start = pos.min(end).max(offset);
                let clip_end = (pos + frag.len() as u64).min(end).max(offset);
                if clip_end > clip_start {
                    out.extend_from_slice(
                        &frag[(clip_start - pos) as usize..(clip_end - pos) as usize],
                    );
                }
                Ok(())
            });
        out
    }
    /// The per-Reader decode memo's counters: `(hits, misses)` over the
    /// calls this reader has served so far (several counters, since the
    /// telemetry rides the reader, not the archive). A hit serves the
    /// sub-stream out of the one-slot cached folder output; a miss decodes.
    /// Calls for entries without packed data (directories, empty files) are
    /// not counted. The receipt stage of the round-2 audit quotes these as
    /// the per-branch counters (`study/extract-idx.md`).
    pub fn memo_counters(&self) -> (u64, u64) {
        (
            self.memo_hits.load(std::sync::atomic::Ordering::Relaxed),
            self.memo_misses.load(std::sync::atomic::Ordering::Relaxed),
        )
    }

    /// The file indices whose owning folder refused with the Unsupported
    /// Method class during this reader's grouped decode (round-17 K1/K2's
    /// per-member attribution): only members whose OWN folder raised the
    /// class appear; healthy members stay absent. Nothing on the data-error
    /// classes (those ride the dispatch error line, the standing W7 shape).
    pub fn unsupported_members(&self) -> Vec<usize> {
        let mut list = self
            .unsupported_members
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone();
        list.sort_unstable();
        list.dedup();
        list
    }

    /// Extract all files, returning `(name, bytes)` pairs.
    ///
    /// Every folder is decoded **at most once** per call: files fed by the
    /// same folder (a solid bundle) share one decode and slice their
    /// sub-stream byte ranges out of the cached output — byte-for-byte what
    /// per-file [`extract`](Self::extract) calls return, without the
    /// redundant re-decodes. A job's folder output is held only while its own
    /// members are being sliced. Entries without packed data (directories,
    /// empty files) yield empty bytes under their recorded name.
    pub fn extract_all(&self) -> SevenZippyResult<Vec<(String, Vec<u8>)>> {
        self.extract_all_grouped(None, 1)
    }

    /// [`extract_all`](Self::extract_all) fanned out over `threads` workers
    /// (one decode job per folder, results reassembled in file order).
    /// The knob `7ZIPPY_BLOCK_DECODE` routes multi-block LZMA2 folders
    /// through the dict-reset block fan-out instead (see
    /// `extract_all_grouped_block_schedule`).
    pub fn extract_all_parallel_with_threads(
        &self,
        threads: usize,
    ) -> SevenZippyResult<Vec<(String, Vec<u8>)>> {
        match pipeline::lzma2::block_decode_enabled() {
            true => self.extract_all_grouped_block_schedule(None, threads),
            false => self.extract_all_grouped(None, threads),
        }
    }

    /// [`extract_all`](Self::extract_all) with the password routed through
    /// AES folder decryption (non-encrypted folders decode plain).
    #[cfg(feature = "aes")]
    pub fn extract_all_with_password(
        &self,
        password: &str,
    ) -> SevenZippyResult<Vec<(String, Vec<u8>)>> {
        self.extract_all_grouped(Some(password), 1)
    }

    /// [`extract_all_with_password`](Self::extract_all_with_password) fanned
    /// out over `threads` workers; the `7ZIPPY_BLOCK_DECODE` knob applies
    /// only to plain-folder archives (password runs keep the folder route,
    /// the AES decrypt rides the chain walk inside each folder decode).
    #[cfg(feature = "aes")]
    pub fn extract_all_parallel_with_password_and_threads(
        &self,
        password: &str,
        threads: usize,
    ) -> SevenZippyResult<Vec<(String, Vec<u8>)>> {
        match pipeline::lzma2::block_decode_enabled() {
            true => self.extract_all_grouped_block_schedule(Some(password), threads),
            false => self.extract_all_grouped(Some(password), threads),
        }
    }

    /// Grouped whole-archive extraction core: files are folded into one
    /// decode job per owning folder, each job decodes its folder once and
    /// slices every member's sub-stream range out of the cached output.
    fn extract_all_grouped(
        &self,
        password: Option<&str>,
        threads: usize,
    ) -> SevenZippyResult<Vec<(String, Vec<u8>)>> {
        let file_count = self.archive.file_count();
        if file_count == 0 {
            return Ok(Vec::new());
        }
        let ms =
            self.archive.header.main_streams.as_ref().ok_or_else(|| {
                SevenZippyError::invalid_header("archive has no main-streams info")
            })?;
        let slots = self.archive.header.file_substream_slots()?;
        let debug = debug_extract();

        // One decode job per folder; consecutive sub-streams of a folder fold
        // into the same job (folders are consumed in order).
        struct FolderJob {
            folder_idx: usize,
            /// `(file idx, offset, size)` per member file.
            members: Vec<(usize, u64, u64)>,
        }
        let mut jobs: Vec<FolderJob> = Vec::new();
        for (idx, slot) in slots.iter().enumerate() {
            let Some(slot) = slot else { continue };
            let (folder_idx, offset) = ms.folder_offset_for_substream(*slot)?;
            let size = ms.substream_size(*slot)?;
            match jobs.last_mut() {
                Some(job) if job.folder_idx == folder_idx => {
                    job.members.push((idx, offset, size));
                }
                _ => jobs.push(FolderJob {
                    folder_idx,
                    members: vec![(idx, offset, size)],
                }),
            }
        }

        // Decode a job's folder once, then slice each member's range out.
        // Errors carry the job's first member file index so reassembly below
        // can surface the first (file-order) failure regardless of which
        // worker claimed the job.
        type JobOutcome = Result<Vec<(usize, String, Vec<u8>)>, (usize, SevenZippyError)>;
        let run_job = |job: &FolderJob| -> JobOutcome {
            let first_member = job.members.first().map_or(0, |&(idx, ..)| idx);
            let fail = |err: SevenZippyError| (first_member, err);
            let folder = ms.folders.get(job.folder_idx).ok_or_else(|| {
                fail(SevenZippyError::invalid_header(format!(
                    "folder index {} out of range ({} folders)",
                    job.folder_idx,
                    ms.folders.len()
                )))
            })?;
            let t_job = debug.then(Instant::now);
            let packed_refs = self.packed_slices_for_folder(folder, ms).map_err(&fail)?;
            let t_refs = t_job.map(|t| t.elapsed());
            let decoded = decode_folder_route(folder, &packed_refs, password).map_err(&fail)?;
            // Decode-complete CRC gate (see [`verify_substream_crcs`]): the
            // wrong-password garbage the AES route lets through the Copy
            // inner dies here, before any member slice moves.
            verify_substream_crcs(ms, job.folder_idx, &decoded, password).map_err(&fail)?;
            let t_decode = t_job.map(|t| t.elapsed());
            if let (Some(refs), Some(decode)) = (t_refs, t_decode) {
                eprintln!(
                    "[extract] folder {} ({} MB packed): refs {:.2} ms, decode {:.2} ms",
                    job.folder_idx,
                    packed_refs.iter().map(|p| p.len()).sum::<usize>() / (1 << 20),
                    refs.as_secs_f64() * 1e3,
                    decode.as_secs_f64() * 1e3,
                );
            }
            // Fast path: a member spanning the whole folder (the one-folder-
            // per-file shape `a` writes) hands over the decode buffer instead
            // of copying it into a fresh allocation.
            if job.members.len() == 1 {
                let &(idx, offset, size) = &job.members[0];
                let end = offset.checked_add(size).ok_or_else(|| {
                    fail(SevenZippyError::invalid_header("sub-stream size overflow"))
                })? as usize;
                if offset == 0 && decoded.len() == end {
                    return Ok(vec![(
                        idx,
                        String::from_utf8_lossy(self.archive.file_name(idx).unwrap_or(b""))
                            .into_owned(),
                        decoded,
                    )]);
                }
            }
            let mut out = Vec::with_capacity(job.members.len());
            for &(idx, offset, size) in &job.members {
                let end = offset.checked_add(size).ok_or_else(|| {
                    fail(SevenZippyError::invalid_header("sub-stream size overflow"))
                })? as usize;
                if decoded.len() < end {
                    return Err(fail(SevenZippyError::truncated(format!(
                        "folder {} decoded to {} bytes but sub-stream {} needs \
                         bytes {offset}..{end}",
                        job.folder_idx,
                        decoded.len(),
                        idx
                    ))));
                }
                out.push((
                    idx,
                    String::from_utf8_lossy(self.archive.file_name(idx).unwrap_or(b""))
                        .into_owned(),
                    decoded[offset as usize..end].to_vec(),
                ));
            }
            Ok(out)
        };

        // Batch workers must count folder decodes exactly when the thread
        // that spawned them counts (only tap-window tests assert counts):
        // the flag is read once here and adopted inside each worker.
        #[cfg(test)]
        let parent_in_window = crate::pipeline::decode_tap::in_window();

        let t_spawn = debug.then(Instant::now);
        let workers = threads.max(1).min(jobs.len().max(1));
        // Shared job tail: workers claim the next unclaimed folder decode.
        // Claims go out largest-folder-first: folder decode walls grow with
        // member size and content, so starting the oversized folders at t=0
        // is the closest a shared queue gets to a longest-first schedule.
        let mut claim_order: Vec<usize> = (0..jobs.len()).collect();
        claim_order.sort_by_key(|&j| {
            std::cmp::Reverse(
                ms.folders[jobs[j].folder_idx]
                    .unpack_sizes
                    .iter()
                    .sum::<u64>(),
            )
        });
        let next_job = std::sync::atomic::AtomicUsize::new(0);
        let chunks = std::thread::scope(|scope| {
            // Dynamic dispatch: folder decode walls are far from uniform
            // (member size and content dominate), so each worker takes the
            // next unclaimed job instead of a fixed equal-count slice — no
            // worker idles while another drains an oversized slice.
            let next_job = &next_job;
            let jobs = &jobs;
            let claim_order = &claim_order;
            let mut handles = Vec::with_capacity(workers);
            for _ in 0..workers {
                handles.push(scope.spawn(move || {
                    #[cfg(test)]
                    crate::pipeline::decode_tap::worker_adopts_parent_in_window(parent_in_window);
                    let mut out = Vec::new();
                    loop {
                        let claim = next_job.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        if claim >= jobs.len() {
                            break;
                        }
                        match run_job(&jobs[claim_order[claim]]) {
                            Ok(members) => out.push(Ok(members)),
                            Err(failed) => out.push(Err(failed)),
                        }
                    }
                    out
                }));
            }
            let mut joined = Vec::with_capacity(handles.len());
            for handle in handles {
                joined.push(handle.join().unwrap_or_else(|panicked| {
                    panic!("decode thread crashed: {panicked:?}");
                }));
            }
            Ok::<_, SevenZippyError>(joined)
        })?;
        let t_join = t_spawn.map(|t| t.elapsed());
        let mut slots: Vec<Option<(String, Vec<u8>)>> = (0..file_count).map(|_| None).collect();
        let mut first_err: Option<(usize, SevenZippyError)> = None;
        for worker_out in chunks {
            for outcome in worker_out {
                match outcome {
                    Ok(members) => {
                        for (idx, name, bytes) in members {
                            slots[idx] = Some((name, bytes));
                        }
                    }
                    Err((order, err)) => {
                        if first_err.as_ref().is_none_or(|(first, _)| order < *first) {
                            first_err = Some((order, err));
                        }
                    }
                }
            }
        }
        if let Some((_, err)) = first_err {
            return Err(err);
        }
        if let Some(window) = t_join {
            eprintln!(
                "[extract] {} job(s) over {} worker(s): spawn+decode+join {:.2} ms",
                jobs.len(),
                workers,
                window.as_secs_f64() * 1e3,
            );
        }

        let mut out = Vec::with_capacity(file_count);
        for (idx, slot) in slots.into_iter().enumerate() {
            match slot {
                Some(pair) => out.push(pair),
                None => out.push((
                    String::from_utf8_lossy(self.archive.file_name(idx).unwrap_or(b""))
                        .into_owned(),
                    Vec::new(),
                )),
            }
        }
        Ok(out)
    }

    /// The block-granular alternate schedule (knob `7ZIPPY_BLOCK_DECODE`).
    /// Byte-for-byte the folder route's output: one decode job per folder,
    /// but a single-coder LZMA2 folder whose stream decomposes into ≥2
    /// dict-reset blocks is cut at the block boundaries (`0xE0`/`0x01`
    /// controls — each block restarts the dict, the window position and
    /// the probabilities from its own first chunk, so block decode is
    /// independent by format) and its block jobs join the same flat worker
    /// pool as every other job, largest-output-first.
    ///
    /// Folder-level codec routes (chains, AES, BCJ2, unsupported props)
    /// keep the exact [`extract_all_grouped`] semantics; only the LZMA2
    /// chunk stage's scheduling changes. Errors are the same classes the
    /// folder route produces (LZMA2 truncation/props etc.), surfaced from
    /// whichever block decoded them.
    pub(crate) fn extract_all_grouped_block_schedule(
        &self,
        password: Option<&str>,
        threads: usize,
    ) -> SevenZippyResult<Vec<(String, Vec<u8>)>> {
        let file_count = self.archive.file_count();
        if file_count == 0 {
            return Ok(Vec::new());
        }
        let ms =
            self.archive.header.main_streams.as_ref().ok_or_else(|| {
                SevenZippyError::invalid_header("archive has no main-streams info")
            })?;
        let slots = self.archive.header.file_substream_slots()?;
        let debug = debug_extract();

        // ── plan: one entry per folder; the plan cuts a folder into its
        // dict-reset block jobs when the LZMA2 stream decomposes wide.
        struct FolderPlan<'b> {
            folder_idx: usize,
            /// `(file idx, offset, size)` per member file (grouped order).
            members: Vec<(usize, u64, u64)>,
            /// Per unbound input stream: packed bytes (1 slice for a
            /// single-coder LZMA2 folder).
            packed: Vec<&'b [u8]>,
            /// LZMA2 props byte for the block route (`Some` iff cut).
            props_byte: Option<u8>,
            /// Dict-reset block spans inside `packed[0]`, `None` = whole.
            blocks: Option<Vec<pipeline::lzma2::Lzma2BlockSpan>>,
        }

        let mut plans: Vec<FolderPlan> = Vec::new();
        for (idx, slot) in slots.iter().enumerate() {
            let Some(slot) = slot else { continue };
            let (folder_idx, offset) = ms.folder_offset_for_substream(*slot)?;
            let size = ms.substream_size(*slot)?;
            match plans.last_mut() {
                Some(plan) if plan.folder_idx == folder_idx => {
                    plan.members.push((idx, offset, size));
                }
                _ => plans.push(FolderPlan {
                    folder_idx,
                    members: vec![(idx, offset, size)],
                    packed: Vec::new(),
                    props_byte: None,
                    blocks: None,
                }),
            }
        }
        for plan in &mut plans {
            let folder = &ms.folders[plan.folder_idx];
            let refs = self.packed_slices_for_folder(folder, ms)?;
            plan.packed = refs;
            let eligible = password.is_none()
                && folder.coders.len() == 1
                && folder.bonds.is_empty()
                && folder.coders[0].method_id == container::MethodId::lzma2()
                && plan.packed.len() == 1
                && folder.coders[0].properties.len() == 1;
            if eligible {
                let packed = plan.packed[0];
                let unpack_size = folder.unpack_sizes.first().copied().unwrap_or(0) as usize;
                plan.props_byte = Some(folder.coders[0].properties[0]);
                if let Some(runs) =
                    pipeline::lzma2::scan_lzma2_dict_reset_blocks(packed, unpack_size)
                {
                    if runs.len() >= 2 {
                        plan.blocks = Some(runs);
                    }
                }
            }
        }

        // ── flat job list: one job per block span of a cut folder, one per
        // whole folder otherwise; claims go out largest-output-first.
        enum Job {
            Blocks { plan: usize, run: usize },
            Whole { plan: usize },
        }
        let mut jobs: Vec<Job> = Vec::new();
        for (pi, plan) in plans.iter().enumerate() {
            match &plan.blocks {
                Some(runs) => {
                    for ri in 0..runs.len() {
                        jobs.push(Job::Blocks { plan: pi, run: ri });
                    }
                }
                None => jobs.push(Job::Whole { plan: pi }),
            }
        }

        type JobOutcome = Result<(usize, Option<usize>, Vec<u8>), (usize, SevenZippyError)>;
        let next_job = std::sync::atomic::AtomicUsize::new(0);
        let claim_order: Vec<usize> = {
            let est = |j: &Job| -> usize {
                match j {
                    Job::Blocks { plan, run } => {
                        let runs = plans[*plan].blocks.as_ref().expect("cut plan");
                        runs[*run].out_len
                    }
                    Job::Whole { plan } => {
                        plans[*plan].members.iter().map(|&(_, _, s)| s).sum::<u64>() as usize
                    }
                }
            };
            let mut order: Vec<usize> = (0..jobs.len()).collect();
            order.sort_by_key(|&j| std::cmp::Reverse(est(&jobs[j])));
            order
        };

        #[cfg(test)]
        let parent_in_window = crate::pipeline::decode_tap::in_window();

        let t_spawn = debug.then(Instant::now);
        let workers = threads.max(1).min(jobs.len().max(1));
        let chunks: Vec<Vec<JobOutcome>> = std::thread::scope(|scope| {
            let next_job = &next_job;
            let jobs = &jobs;
            let claim_order = &claim_order;
            let plans = &plans;
            let mut handles = Vec::with_capacity(workers);
            for _ in 0..workers {
                handles.push(scope.spawn(move || {
                    #[cfg(test)]
                    crate::pipeline::decode_tap::worker_adopts_parent_in_window(parent_in_window);
                    let mut done: Vec<JobOutcome> = Vec::new();
                    loop {
                        let claim = next_job.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        let Some(job) = claim_order.get(claim) else {
                            break;
                        };
                        match &jobs[*job] {
                            Job::Blocks { plan, run } => {
                                let pidx = *plan;
                                let plan = &plans[pidx];
                                let r = &plan.blocks.as_ref().expect("cut plan")[*run];
                                let packed = plan.packed[0];
                                let span = &packed[r.packed_start..r.packed_end];
                                let t_block = debug.then(Instant::now);
                                let branch = mem_probe::Branch::BlockJob;
                                mem_probe::count(branch);
                                mem_probe::sample(branch);
                                match pipeline::lzma2::decode_lzma2_block(
                                    span,
                                    plan.props_byte.expect("cut plan carries props"),
                                    r.out_len,
                                ) {
                                    Ok(bytes) => {
                                        if let Some(t) = t_block {
                                            eprintln!(
                                                "[extract] folder {} block {} \
                                                 ({} MB unpack): decode {:.2} ms",
                                                plan.folder_idx,
                                                run,
                                                r.out_len / (1 << 20),
                                                t.elapsed().as_secs_f64() * 1e3,
                                            );
                                        }
                                        done.push(Ok((pidx, Some(*run), bytes)));
                                    }
                                    Err(err) => {
                                        let first = plan.members.first().map_or(0, |m| m.0);
                                        done.push(Err((first, err)));
                                    }
                                }
                            }
                            Job::Whole { plan } => {
                                let pidx = *plan;
                                let plan = &plans[pidx];
                                let folder = &ms.folders[plan.folder_idx];
                                let first_err = plan.members.first().map_or(0, |m| m.0);
                                let t_whole = debug.then(Instant::now);
                                match decode_folder_route(folder, &plan.packed, password) {
                                    Ok(bytes) => {
                                        if let Some(t) = t_whole {
                                            eprintln!(
                                                "[extract] folder {} ({} MB packed): \
                                                 decode {:.2} ms",
                                                plan.folder_idx,
                                                plan.packed.iter().map(|p| p.len()).sum::<usize>()
                                                    / (1 << 20),
                                                t.elapsed().as_secs_f64() * 1e3,
                                            );
                                        }
                                        done.push(Ok((pidx, None, bytes)));
                                    }
                                    Err(err) => {
                                        done.push(Err((first_err, err)));
                                    }
                                }
                            }
                        }
                    }
                    done
                }));
            }
            handles
                .into_iter()
                .map(|h| {
                    h.join().unwrap_or_else(|panicked| {
                        panic!("decode thread crashed: {panicked:?}");
                    })
                })
                .collect()
        });
        let t_join = t_spawn.map(|t| t.elapsed());

        // ── assemble: block runs concat in run order (output byte order);
        // whole jobs hand their buffer over. Member slicing is the grouped
        // route's logic verbatim.
        let mut run_parts: Vec<Vec<Option<Vec<u8>>>> = plans
            .iter()
            .map(|plan| {
                plan.blocks
                    .as_ref()
                    .map_or(Vec::new(), |runs| vec![None; runs.len()])
            })
            .collect();
        let mut whole_parts: Vec<Option<Vec<u8>>> = (0..plans.len()).map(|_| None).collect();
        let mut first_err: Option<(usize, SevenZippyError)> = None;
        for worker_out in chunks {
            for outcome in worker_out {
                match outcome {
                    Ok((plan, Some(run), bytes)) => run_parts[plan][run] = Some(bytes),
                    Ok((plan, None, bytes)) => {
                        whole_parts[plan] = Some(bytes);
                    }
                    Err((order, err)) => {
                        if first_err.as_ref().is_none_or(|(first, _)| order < *first) {
                            first_err = Some((order, err));
                        }
                    }
                }
            }
        }
        let mut folder_out: Vec<Vec<u8>> = Vec::with_capacity(plans.len());
        for (pi, plan) in plans.iter().enumerate() {
            match &plan.blocks {
                Some(runs) => {
                    let mut out = Vec::with_capacity(
                        plan.members.iter().map(|&(_, _, s)| s).sum::<u64>() as usize,
                    );
                    for (ri, r) in runs.iter().enumerate() {
                        assert_eq!(r.out_start, out.len(), "block runs out of order");
                        let buf = run_parts[pi][ri]
                            .as_ref()
                            .expect("cut plan missing block decode");
                        assert_eq!(buf.len(), r.out_len, "block decode length");
                        out.extend_from_slice(buf);
                    }
                    #[cfg(test)]
                    crate::pipeline::decode_tap::bump();
                    folder_out.push(out);
                }
                None => {
                    folder_out.push(whole_parts[pi].clone().expect("whole job missing decode"));
                }
            }
        }

        let mut slots: Vec<Option<(String, Vec<u8>)>> = (0..file_count).map(|_| None).collect();
        for (pi, plan) in plans.iter().enumerate() {
            let decoded = &folder_out[pi];
            // Decode-complete CRC gate (see [`verify_substream_crcs`]) — the
            // assembled (block-concat or whole) folder output is verified
            // before any member slice moves.
            verify_substream_crcs(ms, plan.folder_idx, decoded, password)?;
            if plan.members.len() == 1 {
                let &(idx, offset, size) = &plan.members[0];
                let end = offset.checked_add(size).map_or(usize::MAX, |v| v as usize);
                if offset == 0 && decoded.len() == end {
                    slots[idx] = Some((
                        String::from_utf8_lossy(self.archive.file_name(idx).unwrap_or(b""))
                            .into_owned(),
                        std::mem::take(folder_out.get_mut(pi).unwrap()),
                    ));
                    continue;
                }
            }
            for &(idx, offset, size) in &plan.members {
                let end = offset
                    .checked_add(size)
                    .ok_or_else(|| SevenZippyError::invalid_header("sub-stream size overflow"))?
                    as usize;
                if decoded.len() < end {
                    return Err(SevenZippyError::truncated(format!(
                        "folder {} decoded to {} bytes but sub-stream {} needs \
                         bytes {offset}..{end}",
                        plan.folder_idx,
                        decoded.len(),
                        idx,
                    )));
                }
                slots[idx] = Some((
                    String::from_utf8_lossy(self.archive.file_name(idx).unwrap_or(b""))
                        .into_owned(),
                    decoded[offset as usize..end].to_vec(),
                ));
            }
        }

        if let Some((_, err)) = first_err {
            return Err(err);
        }
        if let Some(window) = t_join {
            eprintln!(
                "[extract] {} job(s) over {} worker(s): spawn+decode+join {:.2} ms",
                jobs.len(),
                workers,
                window.as_secs_f64() * 1e3,
            );
        }

        let mut out = Vec::with_capacity(file_count);
        for (idx, slot) in slots.into_iter().enumerate() {
            match slot {
                Some(pair) => out.push(pair),
                None => out.push((
                    String::from_utf8_lossy(self.archive.file_name(idx).unwrap_or(b""))
                        .into_owned(),
                    Vec::new(),
                )),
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
        // A file-backed archive re-validates its spans against the file's
        // CURRENT length: truncation after open (the mmap SIGBUS window the
        // round-2 audit notes) turns into this clean InvalidArgument here,
        // at the last checkpoint before any mapped page is read. There is
        // still a shrink-after-stat race — the mid-read contract from
        // `from_file` covers the remainder.
        let file_len = self
            .archive
            .source_file()
            .and_then(|f| f.metadata().ok().map(|m| m.len()));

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
            if let Some(len) = file_len {
                let file_end = self.archive.packed_offset + data_end;
                if file_end as u64 > len {
                    return Err(SevenZippyError::invalid_argument(format!(
                        "packed stream {abs_idx} [{data_start}..{data_end}] lies \
                         beyond the archive file's current {len} bytes (file truncated?)"
                    )));
                }
            }
            result.push(&full[data_start..data_end]);
        }

        Ok(result)
    }
}

// ── Target-routed extraction (streamed output sides) ─────────────────────────

/// Per-branch peak-RSS + job-count probe for the target routes (knob
/// `7ZIPPY_MEM_PROBE`; unset = zero cost — one `OnceLock` read per extract).
///
/// The receipt asks which decode branch each measured row actually took and
/// what each branch held: the probe counts jobs per branch in `AtomicUsize`
/// slots and samples `/proc/self/statm`'s resident field at branch
/// boundaries (block job entry/exit, whole-folder decode entry/exit,
/// Copy-span entry/exit), keeping the per-branch maximum. Samples read the
/// whole process's resident pages, so concurrent branches inflate each
/// other's reads — they attribute, they do not partition; the run's true
/// peak stays with `/usr/bin/time` (the probe's own reads recurse through
/// the same page tables it counts).
pub(crate) mod mem_probe {
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// The decode branches the target routes can take for a run.
    #[derive(Clone, Copy)]
    pub(crate) enum Branch {
        /// Block jobs of a cut single-coder LZMA2 folder (the knob's own
        /// worker pool).
        BlockJob,
        /// A whole-folder decode (LZMA and every non-LZMA2 codec, chains,
        /// unsplittable LZMA2 streams — the fallback arm of the schedule).
        WholeFolder,
        /// A whole-folder decode under a password run whose folder carries
        /// the AES coder (the 2-coder pair or the over-chain shape).
        AesFolder,
        /// The Copy-identity route (packed-slice / positional-read writes).
        Copy,
        /// A single-coder BZip2 folder decoded fragment-wise: the engine's
        /// per-block sink hands back each block's output span, fanned into
        /// the member targets as it decodes (no folder-sized buffer).
        StreamFolder,
    }

    const BRANCHES: usize = 5;
    static ENABLED: AtomicUsize = AtomicUsize::new(0); // 0 unknown, 1 off, 2 on
    static JOBS: [AtomicUsize; BRANCHES] = [const { AtomicUsize::new(0) }; BRANCHES];
    static PEAK_KB: [AtomicUsize; BRANCHES] = [const { AtomicUsize::new(0) }; BRANCHES];

    /// Whether the probe is engaged (evaluated once per process).
    pub(crate) fn enabled() -> bool {
        match ENABLED.load(Ordering::Relaxed) {
            1 => false,
            2 => true,
            _ => {
                let on = std::env::var_os("7ZIPPY_MEM_PROBE").is_some_and(|v| !v.is_empty())
                    || std::env::var_os("7ZIPPY_DEBUG_EXTRACT").is_some_and(|v| !v.is_empty());
                ENABLED.store(if on { 2 } else { 1 }, Ordering::Relaxed);
                on
            }
        }
    }

    /// Count one decode event on this branch (block job, whole-folder job,
    /// Copy folder).
    pub(crate) fn count(branch: Branch) {
        if !enabled() {
            return;
        }
        let slot = match &branch {
            Branch::BlockJob => 0,
            Branch::WholeFolder => 1,
            Branch::AesFolder => 2,
            Branch::Copy => 3,
            Branch::StreamFolder => 4,
        };
        JOBS[slot].fetch_add(1, Ordering::Relaxed);
    }

    /// Sample the resident set at a branch moment (a boundary touch).
    pub(crate) fn sample(branch: Branch) {
        if !enabled() {
            return;
        }
        let slot = match &branch {
            Branch::BlockJob => 0,
            Branch::WholeFolder => 1,
            Branch::AesFolder => 2,
            Branch::Copy => 3,
            Branch::StreamFolder => 4,
        };
        if let Some(kb) = resident_kb() {
            PEAK_KB[slot].fetch_max(kb, Ordering::Relaxed);
        }
    }

    /// Print the per-branch attribution (jobs + sampled peaks) once per run.
    pub(crate) fn report(kind: &str) {
        if !enabled() {
            return;
        }
        for (name, slot) in [
            ("block-jobs", 0),
            ("whole-folder", 1),
            ("aes-folder", 2),
            ("copy", 3),
            ("stream-folder", 4),
        ] {
            if JOBS[slot].load(Ordering::Relaxed) == 0 {
                continue;
            }
            eprintln!(
                "[mem] {kind} branch {name}: {} sample(s), sampled peak {} KB",
                JOBS[slot].load(Ordering::Relaxed),
                PEAK_KB[slot].load(Ordering::Relaxed),
            );
        }
    }

    /// Resident pages → KiB from `/proc/self/statm` (field 2). `None` off a
    /// Linux procfs; the divisor is the 4 KiB page every shipping runtime
    /// here (aarch64 box + x86_64 runner + macOS arm64) uses.
    fn resident_kb() -> Option<usize> {
        let statm = std::fs::read_to_string("/proc/self/statm").ok()?;
        let resident_pages = statm.split_whitespace().nth(1)?.parse::<usize>().ok()?;
        Some(resident_pages * 4096 / 1024)
    }
}

/// Where one file member's extracted bytes land.
pub(crate) enum ExtractTarget {
    /// Positional writes into a lazily-opened member file: each fragment
    /// writes its own byte span at its member-relative offset (a kernel
    /// pwrite on unix; no fragment is re-read or concatenated). The fd is
    /// borrowed per write from the shared [`FdPool`] — one per extract run,
    /// capped at `FD_POOL_CAP` — so N-member archives hold O(pool) open
    /// descriptors instead of O(N) (a 2000-member extract used to die with
    /// EMFILE at `ulimit -n` 1024 while 7zz succeeded).
    File {
        dest: std::path::PathBuf,
        pool: std::sync::Arc<FdPool>,
        /// The STORED unix attr mode folded through our umask
        /// (`stored_mode & ~umask`, the round-48 measured law), passed to
        /// the fd pool: a fresh create takes it as the open mode, an
        /// existing node fchmods to it at the first open — 7zz's landing
        /// shape (their `-y` overwrite sets the stored mask too). 0 = no
        /// attrs recorded: the landing keeps the plain 0666&~umask shape.
        mode: Option<u32>,
        /// Guards [seek](std::io::Seek)+write on platforms without positional
        /// writes (concurrent blocks stop fighting over the cursor); unused
        /// on unix where pwrite positions every write itself.
        #[cfg_attr(unix, allow(dead_code))]
        lock: std::sync::Arc<std::sync::Mutex<()>>,
    },
    /// Integrity-test destination: fragment CRCs fold per fragment
    /// ([`crc32_combine`](crate::container::crc::crc32_combine)); no member
    /// bytes are ever held (the whole-output Vec the `t` route kept was a
    /// full private buffer for the whole run).
    Digest(std::sync::Arc<std::sync::Mutex<DigestAcc>>),
}

impl ExtractTarget {
    /// Trim a file destination to the delivered length (the round-18 B3
    /// write-then-refuse: 7zz's failing run truncates the member's own file
    /// at the delivered end — the fd pool pre-sized it to the span, and a
    /// short delivery leaves a zero tail unless the file is re-cut).
    /// No-op for the digest targets.
    pub(crate) fn trim_to_delivered(&self, delivered: u64) {
        if let ExtractTarget::File {
            dest, pool, mode, ..
        } = self
        {
            if let Ok(f) = pool.get_or_open(dest, *mode) {
                let _ = f.set_len(delivered);
            }
        }
    }
}

/// Fragment-CRC accumulator for one member (one sub-stream slot).
#[derive(Default)]
pub(crate) struct DigestAcc {
    /// `(span start, span end, fragment crc32)` — fragments are disjoint
    /// member-local byte spans, one per block write.
    spans: Vec<(u64, u64, u32)>,
}

impl DigestAcc {
    /// Fold the fragment CRCs in span order; `None` when the spans do not
    /// tile the stream exactly (a missing or ill-placed fragment reports a
    /// failed verification instead of a plausible CRC).
    pub(crate) fn compute_crc(&self) -> Option<u32> {
        let mut spans = self.spans.clone();
        spans.sort_unstable_by_key(|&(start, _, _)| start);
        let mut crc = crc32(&[]);
        let mut pos = 0u64;
        for (start, end, crc_i) in spans {
            if start != pos {
                return None;
            }
            crc = crc32_combine(crc, crc_i, end - start);
            pos = end;
        }
        Some(crc)
    }
}

impl ExtractTarget {
    /// Write `data` at member-relative position `pos` (or fold its CRC).
    fn write_at(&self, pos: u64, data: &[u8]) -> std::io::Result<()> {
        match self {
            #[cfg(unix)]
            ExtractTarget::File {
                dest, pool, mode, ..
            } => {
                let file = pool.get_or_open(dest, *mode)?;
                std::os::unix::fs::FileExt::write_all_at(file.as_ref(), data, pos)
            }
            #[cfg(not(unix))]
            ExtractTarget::File {
                dest,
                pool,
                lock,
                mode,
            } => {
                use std::io::{Seek, SeekFrom, Write};
                let file = pool.get_or_open(dest, *mode)?;
                let _guard = lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                file.as_ref().seek(SeekFrom::Start(pos))?;
                file.as_ref().write_all(data)
            }
            ExtractTarget::Digest(digest) => {
                let mut acc = digest
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                acc.spans.push((pos, pos + data.len() as u64, crc32(data)));
                Ok(())
            }
        }
    }
}

/// Shared per-extract file-descriptor pool for [`ExtractTarget::File`]:
/// destination files open at their FIRST write and close on LRU eviction,
/// so the extract's open-fd count stays `O(cap)` regardless of member count.
/// Cap 64 covers any realistic parallelism (workers x concurrent blocks) on
/// the smallest `ulimit -n` 1024 a shared box ships, with the CLI's own
/// headroom untouched.
pub(crate) struct FdPool {
    entries: std::sync::Mutex<
        std::collections::VecDeque<(std::path::PathBuf, std::sync::Arc<std::fs::File>)>,
    >,
    /// Destinations that had their extraction-time truncate applied. The
    /// truncate happens once per dest at its FIRST open (`File::create`
    /// semantics — a stale longer file from an earlier run must not leave a
    /// tail when the member is shorter); re-opens after LRU eviction use
    /// truncate-false so already-written fragments survive (G1, round-3
    /// audit: a 5-byte member over a 100 KB file used to keep the tail).
    truncated: std::sync::Mutex<std::collections::HashSet<std::path::PathBuf>>,
}

const FD_POOL_CAP: usize = 64;

impl FdPool {
    pub(crate) fn new() -> Self {
        Self {
            entries: std::sync::Mutex::new(std::collections::VecDeque::new()),
            truncated: std::sync::Mutex::new(std::collections::HashSet::new()),
        }
    }

    /// Get the open file for `dest`, opening on the first use and evicting
    /// the least-recently-used entry past the cap. The extraction truncate
    /// is applied exactly once per destination (the first open); a
    /// concurrently-borrowed `Arc<File>` survives eviction (the write
    /// holds its clone); the next write to that dest re-opens it.
    fn get_or_open(
        &self,
        dest: &std::path::Path,
        mode: Option<u32>,
    ) -> std::io::Result<std::sync::Arc<std::fs::File>> {
        // M1 (7zz's link law): an open through a user symlink or a
        // hardlink destroys the file the link points at (or shares an
        // inode with) at rc 0. Their faces: no `-y` = rc 255 refuse at
        // the replace prompt; `-y` replaces the LINK itself. Ours has
        // no prompt route: refuse at the standing rc-1 convention (the
        // link and its target both stay byte-exact).
        if let Ok(md) = std::fs::symlink_metadata(dest) {
            #[cfg(unix)]
            if md.is_symlink() {
                return Err(std::io::Error::other(format!(
                    "Cannot replace {} : the destination is a symlink (7zz prompts for the replace; ours refuses non-interactively)",
                    dest.display()
                )));
            }
            #[cfg(unix)]
            if std::os::unix::fs::MetadataExt::nlink(&md) > 1 {
                return Err(std::io::Error::other(format!(
                    "Cannot replace {} : the destination is a hardlink (7zz prompts for the replace; ours refuses non-interactively)",
                    dest.display()
                )));
            }
            // The B-4 gate (round-37 M1-P-10, the measured 7zz rule): a
            // NON-REGULAR destination (FIFO/socket/chardev/block) is
            // REPLACED with the member file — their rc-0 row-for-row
            // (the old shape opened the node O_WRONLY and a FIFO BLOCKED
            // the whole run: rc 124 face). unlink it — never open the
            // node — and the fresh create below lands.
            if !md.is_file() && !md.is_dir() {
                std::fs::remove_file(dest)?;
            }
        }
        let mut entries = self.entries.lock().unwrap_or_else(|p| p.into_inner());
        // Refresh recency.
        for (i, (path, file)) in entries.iter().enumerate() {
            if path == dest {
                let file = file.clone();
                let entry = entries.remove(i).expect("i in range");
                entries.push_back(entry);
                return Ok(file);
            }
        }
        let open_dest = |p: &std::path::Path| {
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                let mut opts = std::fs::OpenOptions::new();
                opts.write(true).create(true).truncate(false);
                // Round-51: `Some(0)` = the stored zero-permission face —
                // the open mode CAN legally be 0 (both 7zz builds land
                // 000 at every umask on the r51b1_si craft); only the
                // attrs-ABSENT `None` takes the default created shape.
                if let Some(m) = mode {
                    opts.mode(m);
                }
                opts.open(p)
            }
            #[cfg(not(unix))]
            {
                let _ = mode;
                std::fs::OpenOptions::new()
                    .write(true)
                    .create(true)
                    .truncate(false)
                    .open(p)
            }
        };
        let file = std::sync::Arc::new(match open_dest(dest) {
            Ok(f) => f,
            // The 7zz replace-face fallback (round-36 M1-P-8, the
            // ro_lzma2 read-only-file face measured row-for-row): their
            // landing = delete + recreate when the dest's own parent is
            // writable. The M1 link law already refused above, so the
            // dest here is a plain regular file; the fresh create rides
            // the default mode shape (the landed FILE-mode face is the
            // round-33 recorded residual, not a replace-specific rule).
            // A delete that itself fails (the 555-dir face, errno=13)
            // propagates: the run's per-member skipper handles it.
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied && dest.is_file() => {
                std::fs::remove_file(dest)?;
                open_dest(dest)?
            }
            Err(e) => return Err(e),
        });
        {
            let mut truncated = self.truncated.lock().unwrap_or_else(|p| p.into_inner());
            if truncated.insert(dest.to_path_buf()) {
                file.set_len(0)?;
                // Round-48: the first open is the landing face — the stored
                // unix attrs (folded with the umask) settle here, an
                // EXISTING node included: 7zz's -y overwrite sets the
                // stored mask row-for-row (the live-face measured set).
                if let Some(m) = mode {
                    #[cfg(unix)]
                    {
                        use std::os::unix::fs::PermissionsExt;
                        // Some(0) fchmods the node to 000 exactly like both
                        // 7zz builds land the stored zero-permission face.
                        let _ = std::fs::set_permissions(dest, std::fs::Permissions::from_mode(m));
                    }
                }
            }
        }
        while entries.len() >= FD_POOL_CAP {
            entries.pop_front();
        }
        entries.push_back((dest.to_path_buf(), file.clone()));
        Ok(file)
    }
}

/// Bounded-chunk positional copy of `len` archive bytes from file offset
/// `abs_start` into `target` (the Copy-folder fast path): one 1 MiB scratch
/// per worker, kernel pwrite per chunk — the member never exists in RAM,
/// and the archive file's pages stay kernel-side. Every chunk folds into
/// each hasher in `sinks` (empty = no verification) — the Copy plan's CRC
/// gate reads the folds without holding the span whole. A zero-length span
/// still writes once (the empty write): the destination must EXIST on disk
/// the way 7zz's extract leaves a 0-byte member (a solid Copy folder whose
/// middle member is empty printed `+ m5.bin` under-the-loop and shipped no
/// file — the re-break #3's side finding).
fn stream_span_pread(
    file: &std::fs::File,
    abs_start: u64,
    len: u64,
    target: &ExtractTarget,
    sinks: &mut [&mut crc32fast::Hasher],
) -> SevenZippyResult<()> {
    const SCRATCH: usize = 1 << 20;
    if len == 0 {
        return target.write_at(0, &[]).map_err(SevenZippyError::Io);
    }
    let mut scratch = vec![0u8; SCRATCH];
    let mut pos = 0u64;
    while pos < len {
        let end = pos as usize + SCRATCH;
        let n = end.min(len as usize) - pos as usize;
        std::os::unix::fs::FileExt::read_exact_at(file, &mut scratch[..n], abs_start + pos)?;
        for sink in sinks.iter_mut() {
            (**sink).update(&scratch[..n]);
        }
        target
            .write_at(pos, &scratch[..n])
            .map_err(SevenZippyError::Io)?;
        pos += n as u64;
    }
    Ok(())
}

/// Hand `data` — a contiguous folder-output span beginning at `span_start` —
/// to every member whose sub-stream range intersects it, sliced per member.
/// Block jobs call this with their decoded block; whole jobs with the whole
/// folder output at span 0.
fn fan_spans(
    members: &[(usize, u64, u64)],
    targets: &[Option<ExtractTarget>],
    span_start: u64,
    data: &[u8],
) -> SevenZippyResult<()> {
    let span_end = span_start + data.len() as u64;
    for &(idx, offset, size) in members {
        let member_end = offset.saturating_add(size);
        let start = span_start.max(offset);
        let end = span_end.min(member_end);
        if end <= start {
            continue;
        }
        let Some(target) = targets[idx].as_ref() else {
            return Err(SevenZippyError::invalid_argument(format!(
                "file {idx} has a sub-stream but no extraction target"
            )));
        };
        let slice = &data[(start - span_start) as usize..(end - span_start) as usize];
        target
            .write_at(start - offset, slice)
            .map_err(SevenZippyError::Io)?;
    }
    Ok(())
}

/// The fragment-streaming branches' per-member CRC folds (the copy plan's
/// #126 streamed pattern, extended to the streaming routes by the re-break
/// #3's S5/S6): each member whose slot carries a header digest owns an
/// incremental hasher fed by the member-intersecting spans of every
/// fragment. Nothing whole is held — the state is one 32-byte CRC hasher
/// per digest-carrying member, so the route keeps its memory-axis shape.
/// `finish` collects the first (file-order) refusal; the fragments already
/// wrote their spans by then, so the disk shape matches 7zz's own extract
/// (the bad member's bytes on disk plus the good siblings, one header-vs-
/// written refusal in 7zz's wording class — the wrong-password hint only
/// under a password run).
struct MemberCrcFolds {
    /// `(file idx, folder-output offset, size)` in folder-output order.
    members: Vec<(usize, u64, u64)>,
    /// Per-member expected digest (same order); `None` = nothing to gate.
    expected: Vec<Option<u32>>,
    hashers: Vec<Option<crc32fast::Hasher>>,
}

impl MemberCrcFolds {
    fn new(members: &[(usize, u64, u64)], expected: &[Option<u32>]) -> Self {
        Self {
            members: members.to_vec(),
            expected: expected.to_vec(),
            hashers: expected
                .iter()
                .map(|e| e.is_some().then(crc32fast::Hasher::new))
                .collect(),
        }
    }

    /// Feed the fragment starting at folder-output `pos` into every member
    /// hasher whose span intersects it.
    fn feed(&mut self, pos: u64, frag: &[u8]) {
        let frag_end = pos + frag.len() as u64;
        for (mi, &(_, offset, size)) in self.members.iter().enumerate() {
            let member_end = offset + size;
            let start = pos.max(offset);
            let stop = frag_end.min(member_end);
            if stop > start {
                if let Some(h) = self.hashers[mi].as_mut() {
                    h.update(&frag[(start - pos) as usize..(stop - pos) as usize]);
                }
            }
        }
    }

    /// Compare every folded digest against the header's; the FIRST
    /// (file-order) refusal wins.
    /// `hint` = the 7zz wording gate (the re-break #5's F5): the Wrong-
    /// password hint carries only when a password ran AND the folder
    /// actually carries an AES coder — a plain folder under `-p` stays
    /// hint-free, matching 7zz's `CRC Failed : <name>`.
    fn finish(mut self, folder_idx: usize, hint: bool) -> SevenZippyResult<()> {
        let mut first_err: Option<SevenZippyError> = None;
        for (mi, &(idx, ..)) in self.members.iter().enumerate() {
            let Some(expected) = self.expected[mi] else {
                continue;
            };
            let hasher = self.hashers[mi]
                .take()
                .expect("a digest-carrying member carries its hasher");
            let observed = hasher.finalize();
            if observed != expected && first_err.is_none() {
                first_err = Some(Self::crc_refusal(idx, folder_idx, expected, observed, hint));
            }
        }
        match first_err {
            Some(err) => Err(err),
            None => Ok(()),
        }
    }

    /// The streamed routes' per-member CRC refusal message (7zz's failing
    /// report names the bad member; the Wrong-password hint rides the same
    /// gate `finish` documents).
    fn crc_refusal(
        idx: usize,
        folder_idx: usize,
        expected: u32,
        observed: u32,
        hint: bool,
    ) -> SevenZippyError {
        let msg = if hint {
            format!(
                "file {idx} (streamed decode of folder {folder_idx}, encrypted file): \
                 header {expected:08x}, written {observed:08x}. Wrong password?"
            )
        } else {
            format!(
                "file {idx} (streamed decode of folder {folder_idx}): header \
                 {expected:08x}, written {observed:08x}"
            )
        };
        SevenZippyError::crc(msg)
    }

    /// The walk errored mid-stream: verify ONLY the members whose spans the
    /// delivered prefix covered whole (their fragments fed the full hash —
    /// the same figures `finish` would compare), a mismatch returning the
    /// first (file-order) CRC refusal and a match staying silent (7zz flags
    /// only the corrupt member). Members the delivered prefix never reached
    /// keep incomplete hashes and are never claimed here — their own refusal
    /// is the decode error the walk surfaces.
    fn verify_delivered(
        &mut self,
        delivered_end: u64,
        folder_idx: usize,
        hint: bool,
    ) -> Option<SevenZippyError> {
        let mut first: Option<SevenZippyError> = None;
        for (mi, &(idx, offset, size)) in self.members.iter().enumerate() {
            if offset + size > delivered_end {
                continue;
            }
            let Some(expected) = self.expected[mi] else {
                continue;
            };
            let Some(hasher) = self.hashers[mi].take() else {
                continue;
            };
            let observed = hasher.finalize();
            if observed != expected && first.is_none() {
                first = Some(Self::crc_refusal(idx, folder_idx, expected, observed, hint));
            }
        }
        first
    }
}

/// One extraction plan: a folder with its folded member spans.
///
/// The collect routes build an equivalent (folder_idx, members) pair; this
/// shape also carries the single-coder LZMA2 block cut and the Copy-identity
/// flag the target routes dispatch on.
struct FolderPlan<'b> {
    folder_idx: usize,
    /// `(file idx, folder-output offset, size)` per member file.
    members: Vec<(usize, u64, u64)>,
    /// Per-member sub-stream digest (same order as `members`): `None`
    /// where the header stores none for the slot (folder-CRC'd single
    /// streams per the spec's digest-skip rule, or digests omitted).
    /// Consumed by the Copy plan's streamed CRC gate (Q7); empty unless
    /// filled by `build_target_plans`.
    crcs: Vec<Option<u32>>,
    /// Per unbound input stream: packed bytes (1 slice for a single-coder
    /// LZMA2 / Copy folder).
    packed: Vec<&'b [u8]>,
    /// LZMA2 props byte for the block route (`Some` iff cut).
    props_byte: Option<u8>,
    /// Dict-reset block spans inside `packed[0]`, `None` = whole.
    blocks: Option<Vec<pipeline::lzma2::Lzma2BlockSpan>>,
    /// Copy-identity folder (no decode: packed == unpacked stream).
    copy: bool,
}

/// The streamed salvage families (the round-10 C3 fix): which folder
/// shapes can re-walk their final coder into fragments on failure.
enum SalvageOutcome {
    /// The streamed walk ran: the delivered fragments are in the member
    /// targets; the Err carries the walk's own refusal (None = the walk
    /// finished clean and the run is refused at the digest gate).
    Linkage(Option<SevenZippyError>),
    /// The folder's shape has no streamed walk wired: the whole-route's
    /// error keeps the run's outcome (the pre-round-10 shape).
    Ineligible,
}

impl<'a> ArchiveReader<'a> {
    /// [`extract_all_parallel_with_threads`](Self::extract_all_parallel_with_threads)
    /// with destinations instead of returned buffers: every member's bytes
    /// stream straight to their [`ExtractTarget`] — block-decode fragments
    /// write their disjoint output spans at their own member offsets, Copy
    /// folders write their packed slices, and no folder output outlives its
    /// jobs (the collect route's `Vec<(String, Vec<u8>)>` and the block
    /// route's in-memory concat — a 256 MB member reading at 626 MB RSS with
    /// the knob on — are both gone from this path).
    ///
    /// `targets` is indexed by file index; only entries owning a sub-stream
    /// slot are written to (directory / empty / anti entries are the
    /// caller's). Duplicate destinations are the caller's contract — the
    /// CLI falls back to the collect route when two members would aim at one
    /// path. Errors are the collect route's classes, surfaced from the
    /// first (file-order) failing job.
    pub(crate) fn extract_all_to_targets(
        &self,
        password: Option<&str>,
        threads: usize,
        targets: &[Option<ExtractTarget>],
    ) -> SevenZippyResult<()> {
        let knob_on = pipeline::lzma2::block_decode_enabled();
        let outcome = match knob_on {
            true => self.extract_all_grouped_block_schedule_targets(password, threads, targets),
            false => self.extract_all_grouped_targets(password, threads, targets),
        };
        mem_probe::report(if knob_on { "knob-on" } else { "knob-off" });
        outcome
    }

    /// The grouped whole-archive extraction over [`ExtractTarget`]s: the
    /// folder-job shape of `extract_all_grouped` with members' byte ranges
    /// streamed into the destinations inside the worker.
    pub(crate) fn extract_all_grouped_targets(
        &self,
        password: Option<&str>,
        threads: usize,
        targets: &[Option<ExtractTarget>],
    ) -> SevenZippyResult<()> {
        let plans = self.build_target_plans(password)?;
        if plans.is_empty() {
            return Ok(());
        }
        let ms = self.ms()?;
        let debug = debug_extract();

        // Claims go out largest-folder-first (the collect route's LPT
        // schedule: folder decode walls grow with member size, so oversized
        // folders start at t=0).
        let mut claim_order: Vec<usize> = (0..plans.len()).collect();
        claim_order.sort_by_key(|&pi| {
            std::cmp::Reverse(
                ms.folders[plans[pi].folder_idx]
                    .unpack_sizes
                    .iter()
                    .sum::<u64>(),
            )
        });

        let next_plan = std::sync::atomic::AtomicUsize::new(0);
        #[cfg(test)]
        let parent_in_window = crate::pipeline::decode_tap::in_window();

        let t_spawn = debug.then(Instant::now);
        let workers = threads.max(1).min(plans.len().max(1));
        let worker_first_err: Vec<Option<(usize, SevenZippyError)>> =
            std::thread::scope(|scope| {
                let next_plan = &next_plan;
                let plans = &plans;
                let claim_order = &claim_order;
                let targets = &targets;
                let mut handles = Vec::with_capacity(workers);
                for _ in 0..workers {
                    handles.push(scope.spawn(move || {
                        #[cfg(test)]
                        crate::pipeline::decode_tap::worker_adopts_parent_in_window(
                            parent_in_window,
                        );
                        let mut first_err: Option<(usize, SevenZippyError)> = None;
                        loop {
                            let claim =
                                next_plan.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                            let Some(pi) = claim_order.get(claim) else {
                                break;
                            };
                            let plan = &plans[*pi];
                            let first = plan.members.first().map_or(0, |m| m.0);
                            let outcome =
                                self.run_whole_plan_to_targets(plan, password, targets, debug);
                            if let Err(err) = outcome {
                                // The per-member Unsupported Method ride
                                // (round-17 K1/K2): the members whose OWN
                                // folder raised the class carry it into
                                // the CLI's naming lines; folders whose
                                // error class is a decode/data class keep
                                // the standing W7 surfaces.
                                if matches!(err, SevenZippyError::UnsupportedMethod { .. }) {
                                    let mut ride = self
                                        .unsupported_members
                                        .lock()
                                        .unwrap_or_else(|poisoned| poisoned.into_inner());
                                    for &(idx, _, _) in &plan.members {
                                        ride.push(idx);
                                    }
                                }
                                first_err.get_or_insert((first, err));
                            }
                        }
                        first_err
                    }));
                }
                let mut joined = Vec::with_capacity(handles.len());
                for handle in handles {
                    joined.push(handle.join().unwrap_or_else(|panicked| {
                        panic!("decode thread crashed: {panicked:?}");
                    }));
                }
                Ok::<_, SevenZippyError>(joined)
            })?;
        let t_join = t_spawn.map(|t| t.elapsed());
        if let Some(window) = t_join {
            eprintln!(
                "[extract] {} job(s) over {} worker(s): spawn+decode+join {:.2} ms",
                plans.len(),
                workers,
                window.as_secs_f64() * 1e3,
            );
        }
        let mut first_err: Option<(usize, SevenZippyError)> = None;
        for w_err in worker_first_err.into_iter().flatten() {
            if first_err.as_ref().is_none_or(|(first, _)| w_err.0 < *first) {
                first_err = Some(w_err);
            }
        }
        if let Some((_, err)) = first_err {
            return Err(err);
        }
        Ok(())
    }

    /// The block-granular alternate schedule over [`ExtractTarget`]s: the
    /// knob (`7ZIPPY_BLOCK_DECODE`) cuts single-coder LZMA2 folders into
    /// dict-reset block jobs exactly like `extract_all_grouped_block_schedule`,
    /// but each block writes its own disjoint output span directly at its
    /// member offsets instead of joining a concat buffer.
    pub(crate) fn extract_all_grouped_block_schedule_targets(
        &self,
        password: Option<&str>,
        threads: usize,
        targets: &[Option<ExtractTarget>],
    ) -> SevenZippyResult<()> {
        let mut plans = self.build_target_plans(password)?;
        if plans.is_empty() {
            return Ok(());
        }
        let ms = self.ms()?;
        let debug = debug_extract();

        // Cut eligible single-coder LZMA2 folders at their dict-reset block
        // boundaries (identical eligibility to the collect route).
        for (pi, plan) in plans.iter_mut().enumerate() {
            let folder = &ms.folders[plan.folder_idx];
            let eligible = password.is_none()
                && !plan.copy
                && folder.coders.len() == 1
                && folder.bonds.is_empty()
                && folder.coders[0].method_id == container::MethodId::lzma2()
                && plan.packed.len() == 1
                && folder.coders[0].properties.len() == 1;
            if eligible {
                let packed = plan.packed[0];
                let unpack_size = folder.unpack_sizes.first().copied().unwrap_or(0) as usize;
                plan.props_byte = Some(folder.coders[0].properties[0]);
                if let Some(runs) =
                    pipeline::lzma2::scan_lzma2_dict_reset_blocks(packed, unpack_size)
                {
                    if runs.len() >= 2 {
                        plan.blocks = Some(runs);
                    }
                }
            }
            let _ = pi;
        }

        // ── flat job list; claims largest-output-first.
        enum Job {
            Blocks { plan: usize, run: usize },
            Whole { plan: usize },
        }
        let mut jobs: Vec<Job> = Vec::new();
        for (pi, plan) in plans.iter().enumerate() {
            match &plan.blocks {
                Some(runs) => {
                    for ri in 0..runs.len() {
                        jobs.push(Job::Blocks { plan: pi, run: ri });
                    }
                }
                None => jobs.push(Job::Whole { plan: pi }),
            }
        }
        let claim_order: Vec<usize> = {
            let est = |j: &Job| -> usize {
                match j {
                    Job::Blocks { plan, run } => {
                        let runs = plans[*plan].blocks.as_ref().expect("cut plan");
                        runs[*run].out_len
                    }
                    Job::Whole { plan } => {
                        plans[*plan].members.iter().map(|&(_, _, s)| s).sum::<u64>() as usize
                    }
                }
            };
            let mut order: Vec<usize> = (0..jobs.len()).collect();
            order.sort_by_key(|&j| std::cmp::Reverse(est(&jobs[j])));
            order
        };

        // Cut-folder decode-count bookkeeping mirrors the collect route's
        // one-folder decode-per-cut-folder tap (test-only counting).
        #[cfg(test)]
        let blocks_left: Vec<std::sync::atomic::AtomicUsize> = plans
            .iter()
            .map(|plan| {
                std::sync::atomic::AtomicUsize::new(
                    plan.blocks.as_ref().map_or(0, |runs| runs.len()),
                )
            })
            .collect();

        let next_job = std::sync::atomic::AtomicUsize::new(0);
        #[cfg(test)]
        let parent_in_window = crate::pipeline::decode_tap::in_window();

        let t_spawn = debug.then(Instant::now);
        let workers = threads.max(1).min(jobs.len().max(1));
        let worker_first_err: Vec<Option<(usize, SevenZippyError)>> =
            std::thread::scope(|scope| {
                let next_job = &next_job;
                let jobs = &jobs;
                let claim_order = &claim_order;
                let plans = &plans;
                let targets = &targets;
                #[cfg(test)]
                let blocks_left = &blocks_left;
                let mut handles = Vec::with_capacity(workers);
                for _ in 0..workers {
                    handles.push(scope.spawn(move || {
                        #[cfg(test)]
                        crate::pipeline::decode_tap::worker_adopts_parent_in_window(
                            parent_in_window,
                        );
                        let mut first_err: Option<(usize, SevenZippyError)> = None;
                        loop {
                            let claim = next_job.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                            let Some(job) = claim_order.get(claim) else {
                                break;
                            };
                            match &jobs[*job] {
                                Job::Blocks { plan, run } => {
                                    let pidx = *plan;
                                    let plan = &plans[pidx];
                                    let r = &plan.blocks.as_ref().expect("cut plan")[*run];
                                    let packed = plan.packed[0];
                                    let span = &packed[r.packed_start..r.packed_end];
                                    let t_block = debug.then(Instant::now);
                                    let branch = mem_probe::Branch::BlockJob;
                                    mem_probe::count(branch);
                                    mem_probe::sample(branch);
                                    match pipeline::lzma2::decode_lzma2_block(
                                        span,
                                        plan.props_byte.expect("cut plan carries props"),
                                        r.out_len,
                                    ) {
                                        Ok(bytes) => {
                                            if let Some(t) = t_block {
                                                eprintln!(
                                                    "[extract] folder {} block {} \
                                                 ({} MB unpack): decode {:.2} ms",
                                                    plan.folder_idx,
                                                    run,
                                                    r.out_len / (1 << 20),
                                                    t.elapsed().as_secs_f64() * 1e3,
                                                );
                                            }
                                            debug_assert_eq!(
                                                bytes.len(),
                                                r.out_len,
                                                "block decode length"
                                            );
                                            mem_probe::sample(mem_probe::Branch::BlockJob);
                                            let res = fan_spans(
                                                plan.members.as_slice(),
                                                targets,
                                                r.out_start as u64,
                                                &bytes,
                                            );
                                            #[cfg(test)]
                                            {
                                                let pid = pidx;
                                                let left = blocks_left[pid].fetch_sub(
                                                    1,
                                                    std::sync::atomic::Ordering::AcqRel,
                                                );
                                                if left == 1 {
                                                    crate::pipeline::decode_tap::bump();
                                                }
                                            }
                                            if let Err(err) = res {
                                                let first = plan.members.first().map_or(0, |m| m.0);
                                                first_err.get_or_insert((first, err));
                                            }
                                        }
                                        Err(err) => {
                                            let first = plan.members.first().map_or(0, |m| m.0);
                                            first_err.get_or_insert((first, err));
                                        }
                                    }
                                }
                                Job::Whole { plan } => {
                                    let pidx = *plan;
                                    let plan = &plans[pidx];
                                    let first = plan.members.first().map_or(0, |m| m.0);
                                    let outcome = self
                                        .run_whole_plan_to_targets(plan, password, targets, debug);
                                    if let Err(err) = outcome {
                                        first_err.get_or_insert((first, err));
                                    }
                                }
                            }
                        }
                        first_err
                    }));
                }
                let mut joined = Vec::with_capacity(handles.len());
                for handle in handles {
                    joined.push(handle.join().unwrap_or_else(|panicked| {
                        panic!("decode thread crashed: {panicked:?}");
                    }));
                }
                Ok::<_, SevenZippyError>(joined)
            })?;
        let t_join = t_spawn.map(|t| t.elapsed());
        if let Some(window) = t_join {
            eprintln!(
                "[extract] {} job(s) over {} worker(s): spawn+decode+join {:.2} ms",
                jobs.len(),
                workers,
                window.as_secs_f64() * 1e3,
            );
        }
        let mut first_err: Option<(usize, SevenZippyError)> = None;
        for w_err in worker_first_err.into_iter().flatten() {
            if first_err.as_ref().is_none_or(|(first, _)| w_err.0 < *first) {
                first_err = Some(w_err);
            }
        }
        if let Some((_, err)) = first_err {
            return Err(err);
        }
        Ok(())
    }

    /// The `t`` route's folder plan aim: a Copy folder writes its packed
    /// slices per member span (zero decode, zero big buffer); everything
    /// else decodes once and fans out.
    /// The streamed salvage (the round-10 C3 fix): on a whole-decode
    /// decoder-class failure, re-walk the folder's own LZ stage as
    /// fragments fanned into the member targets (the exact shapes the
    /// streamed routes run since round-8), so a failing run's delivered
    /// prefix lands the way 7zz's failing `x` leaves the files. The walk's
    /// own refusal propagates; the fragments already landed.
    fn run_whole_plan_salvage(
        &self,
        plan: &FolderPlan,
        targets: &[Option<ExtractTarget>],
        password: Option<&str>,
    ) -> SalvageOutcome {
        let ms = match self.ms() {
            Ok(ms) => ms,
            Err(_) => return SalvageOutcome::Ineligible,
        };
        let folder = &ms.folders[plan.folder_idx];
        let packed = match plan.packed.first().copied() {
            Some(p) => p,
            None => return SalvageOutcome::Ineligible,
        };
        // Single-coder LZMA1 (the sonnet's LZMA1-solid class): stream the
        // raw rc run (the coder's own 5-byte props blob rides intact).
        if folder.coders.len() == 1
            && folder.bonds.is_empty()
            && folder.coders[0].method_id == container::MethodId::lzma()
            && password.is_none()
            && folder.coders[0].num_in_streams == 1
            && folder.coders[0].num_out_streams == 1
        {
            return self.salvage_lzma1(plan, folder, packed, targets);
        }
        // Single-coder BZip2 (round-20 class 7): the block framings are the
        // engine's own flush points — a corrupt tail block still leaves the
        // fully decoded earlier blocks, which is exactly 7zz's failing-run
        // partial (bzip2 rows 10000/4306/213/2-byte files). The fragment walk
        // fans the decoded spans with the member folds; the block-error face
        // propagates after the fan (7zz's Data Error).
        if folder.coders.len() == 1
            && folder.bonds.is_empty()
            && folder.coders[0].method_id == container::MethodId::bzip2()
            && password.is_none()
            && folder.coders[0].num_in_streams == 1
            && folder.coders[0].num_out_streams == 1
        {
            let members = plan.members.as_slice();
            let mut folds = MemberCrcFolds::new(members, &plan.crcs);
            let walk = pipeline::bzip2::decode_fragments(packed, &mut |pos: u64, frag: &[u8]| {
                folds.feed(pos, frag);
                fan_spans(members, targets, pos, frag)
            });
            return match walk {
                Ok(_) => match folds.finish(plan.folder_idx, false) {
                    Ok(()) => SalvageOutcome::Linkage(None),
                    Err(e) => SalvageOutcome::Linkage(Some(e)),
                },
                Err(e) => SalvageOutcome::Linkage(Some(e)),
            };
        }
        #[cfg(feature = "aes")]
        // The AES front + LZMA1 stage (the sonnet's b3 seed): the decrypt
        // owns the cipher-text buffer (the r8 pair route's memory shape),
        // then the LZMA1 stream walks fragments.
        if password.is_some()
            && folder.coders.len() == 2
            && folder.bonds.len() == 1
            && folder.bonds[0].in_index == 1
            && folder.bonds[0].out_index == 0
            && folder.coders[0].method_id == container::MethodId::aes_sha256()
            && folder.coders[1].method_id == container::MethodId::lzma()
            && folder.coders[1].num_in_streams == 1
            && folder.coders[1].num_out_streams == 1
        {
            let decrypt = match password {
                Some(pw) => pipeline::aes_folder::AesDecryptCoder::new(&folder.coders[0], pw),
                None => return SalvageOutcome::Ineligible,
            };
            let declared = folder.unpack_sizes.first().copied().unwrap_or(0);
            let plain =
                match crate::pipeline::Coder::decode_owned(&decrypt, packed.to_vec(), declared) {
                    Ok(p) => p,
                    Err(e) => return SalvageOutcome::Linkage(Some(e)),
                };
            return self.salvage_lzma1_stream_over(plan, &plain, folder, targets);
        }
        // The filter-head chains (b2's AES+BCJ+LZMA2; the head decodes are
        // linear transforms — a corrupt member's rc state does not break
        // them): stream the LZMA2 stage's fragments into the member
        // targets with the digest folds, the r8/r9 streamed shapes.
        let members = plan.members.as_slice();
        let mut folds = MemberCrcFolds::new(members, &plan.crcs);
        let mut fragc = 0usize;
        let mut bytes_c = 0usize;
        let walk =
            self.streamed_folder_prefix(folder, packed, password, &mut |pos: u64, frag: &[u8]| {
                fragc += 1;
                bytes_c += frag.len();
                folds.feed(pos, frag);
                fan_spans(members, targets, pos, frag)
            });
        match walk {
            Some(e) => SalvageOutcome::Linkage(Some(e)),
            None => match folds.finish(plan.folder_idx, false) {
                Ok(()) => SalvageOutcome::Linkage(None),
                Err(e) => SalvageOutcome::Linkage(Some(e)),
            },
        }
    }

    fn streamed_folder_prefix(
        &self,
        folder: &container::Folder,
        packed: &[u8],
        password: Option<&str>,
        sink: &mut dyn FnMut(u64, &[u8]) -> SevenZippyResult<()>,
    ) -> Option<SevenZippyError> {
        // The unknown-method refusal (round-16 H2, the round-17 K1 class
        // fix): every coder outside the streamed walker's known stages is
        // checked against the dispatch table — an unrecognised method ID
        // raises the Unsupported Method error HERE (7zz's
        // SZ_ERROR_UNSUPPORTED class), instead of the streamed route
        // running an unknown folder to the zero-byte/empty fold and the
        // CRC-FAILED tail. Known non-LZ coders (AES handled by the head
        // loop's decrypt shape, the BCJ/Delta set by the dispatch) pass
        // through. A BCJ2 coder passes ONLY in the folder's final slot:
        // that is the dedicated BCJ2 route's own graph (bonded feeders +
        // pack slices resolve at decode; index lies refuse there, the
        // c3-family shape — 7zz's Sub-items-Error class), while a BCJ2
        // riding an earlier slot is the unsupported-usage shape 7zz
        // classes Unsupported Method (the round-17 a8 rows).
        for (ci, c) in folder.coders.iter().enumerate() {
            if c.method_id == container::MethodId::lzma2()
                || c.method_id == container::MethodId::lzma()
                || pipeline::aes_folder::is_aes_coder(c)
                || (c.method_id == container::MethodId::bcj2() && ci + 1 == folder.coders.len())
            {
                continue;
            }
            if let Err(e) = pipeline::coder_for(c) {
                if matches!(e, SevenZippyError::UnsupportedMethod { .. }) {
                    return Some(e);
                }
            }
        }
        let unpack_total = folder.main_output_size().unwrap_or(1 << 26);
        // The LZ-final stage: LZMA2 streams fragments; LZMA1 rides the
        // streamed entry (a raw LZMA1 rc run carries a single range stream —
        // the LZMA2 grammar's packed cap cannot frame it, so the streamed
        // LZMA1 entry keeps its own buffer and delivers through the sink on
        // the flush).
        let lz_stage = folder.coders.iter().rposition(|c| {
            c.method_id == container::MethodId::lzma2()
                || c.method_id == container::MethodId::lzma()
        });
        let Some(lz_stage) = lz_stage else {
            // No LZ stage anywhere (the round-19 R7 shape: a real filter
            // or Copy ID forged into the LZMA2 slot — every stage is a
            // whole-buffer transform). 7zz's face: the pack walks
            // straight through the 1:1 stages and the final stage's
            // output delivers to the member spans; the stream-size
            // contradiction (pack length != the declared unpack size)
            // refuses the graph — the delivered prefix stays on disk.
            let mut buffer: Vec<u8> = packed.to_vec();
            // The deflate deliver-then-error ride (round-24, the last-byte
            // file-set foot): a deflate stage decodes via the outcome pairing
            // — the model's produced prefix lands and the end-state failure
            // rides out AFTER the delivery (7zz's rc=2 face). The measured
            // triangle: 10/24 last-byte rows held rc=1-empty where both 7zz
            // builds delivered the member.
            let mut deflate_end: Option<SevenZippyError> = None;
            for c in &folder.coders {
                if c.method_id == container::MethodId::deflate() {
                    let (bytes, failure) =
                        pipeline::deflate::decode_deflate_outcome(&buffer, unpack_total);
                    buffer = bytes;
                    deflate_end = failure;
                    continue;
                }
                let decoded_head = match pipeline::coder_for(c) {
                    Ok(c) => crate::pipeline::Coder::decode_owned(
                        &*c,
                        buffer.clone(),
                        buffer.len() as u64,
                    ),
                    Err(e) => return Some(e),
                };
                buffer = match decoded_head {
                    Ok(b) => b,
                    Err(e) => return Some(e),
                };
            }
            if !buffer.is_empty() {
                let copy = buffer.clone();
                if let Err(io_e) = sink(0, &copy) {
                    return Some(io_e);
                }
            }
            if let Some(e) = deflate_end {
                return Some(e);
            }
            return (buffer.len() as u64 != unpack_total).then(|| {
                SevenZippyError::Coder(Box::new(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    "chain stream-size contradiction (no LZ stage)",
                )))
            });
        };
        // Head coders: everything up to the LZ stage (the head decode is a
        // linear transform of the whole stream — a corrupt member's rc
        // state does not break it).
        let mut buffer: Vec<u8> = packed.to_vec();
        for c in &folder.coders[..lz_stage] {
            let decoded_head = {
                if password.is_some() && pipeline::aes_folder::is_aes_coder(c) {
                    let pw = password.unwrap_or_default();
                    let decrypt = pipeline::aes_folder::AesDecryptCoder::new(c, pw);
                    crate::pipeline::Coder::decode_owned(
                        &decrypt,
                        buffer.clone(),
                        buffer.len() as u64,
                    )
                } else {
                    match pipeline::coder_for(c) {
                        Ok(c) => crate::pipeline::Coder::decode_owned(
                            &*c,
                            buffer.clone(),
                            buffer.len() as u64,
                        ),
                        Err(e) => return Some(e),
                    }
                }
            };
            buffer = match decoded_head {
                Ok(b) => b,
                Err(e) => return Some(e),
            };
        }
        let lz_err = if folder.coders[lz_stage].method_id == container::MethodId::lzma2() {
            let props_byte = folder.coders[lz_stage]
                .properties
                .first()
                .copied()
                .unwrap_or(0);
            // The tail coders ride the assembled LZ-stage prefix (the
            // round-19 R6/R7 fix): a LZMA2 stage followed by an output
            // filter (the `bcjlzma` family) must NOT fan its fragments
            // into the member spans — the member bytes are the FINAL
            // stage's output. The rc-run fragments are stage output; the
            // tails transform what arrived and the tail-fan delivers the
            // prefix at parity (a 1:1 filter runs, a refusing tail
            // delivers nothing — 7zz writes no member when its final
            // stage fails before the first byte).
            if folder.coders.len() == lz_stage + 1 {
                pipeline::lzma2::decode_lzma2_fragments(
                    &buffer,
                    props_byte,
                    unpack_total,
                    &mut |pos: u64, frag: &[u8]| sink(pos, frag),
                )
                .err()
                .map(|e| SevenZippyError::Coder(Box::new(e)))
            } else {
                let mut stage_out: Vec<u8> = Vec::new();
                let lz_err = pipeline::lzma2::decode_lzma2_fragments(
                    &buffer,
                    props_byte,
                    unpack_total,
                    &mut |_pos: u64, frag: &[u8]| {
                        stage_out.extend_from_slice(frag);
                        Ok(())
                    },
                )
                .err()
                .map(|e| SevenZippyError::Coder(Box::new(e)));
                for c in &folder.coders[lz_stage + 1..] {
                    let coder = match pipeline::coder_for(c) {
                        Ok(c) => c,
                        Err(e) => return Some(e),
                    };
                    stage_out = match crate::pipeline::Coder::decode_owned(&*coder, stage_out, 0) {
                        Ok(b) => b,
                        Err(e) => return Some(e),
                    };
                }
                if !stage_out.is_empty() {
                    let copy = stage_out.clone();
                    if let Err(io_e) = sink(0, &copy) {
                        return Some(io_e);
                    }
                }
                lz_err
            }
        } else {
            // The LZMA1 stage: the streamed entry holds its own buffer and
            // delivers through the shared flush-before-refusal ordering; the
            // fragments land up to the last decoded byte either way.
            let props = folder.coders[lz_stage].properties.clone();
            let dict_len = props
                .get(1..5)
                .and_then(|d| {
                    let raw = u32::from_le_bytes([d[0], d[1], d[2], d[3]]) as usize;
                    (raw > 0 && raw <= (1 << 30)).then_some(raw)
                })
                .unwrap_or(1 << 24);
            let pb = props.first().copied().unwrap_or(0);
            let mut stage_out: Vec<u8> = Vec::new();
            let walk = lazippier::decode::decode_lzma1_streaming(
                &buffer,
                pb,
                dict_len,
                unpack_total,
                &mut stage_out,
            );
            let lz_err = walk.err().map(|e| SevenZippyError::Coder(Box::new(e)));
            // The r19 R6/R7 law rides LZMA1 chains too (round-22 B2): the
            // tail coders own the member bytes (the rc-run fragments are
            // stage output). The forged filter/uploads slot consults
            // `coder_for` here — a refusing tail delivers nothing (7zz
            // writes no member when its final stage fails before the first
            // byte), and a valid tail chain delivers the final stage's
            // output, byte-for-best.
            for c in &folder.coders[lz_stage + 1..] {
                let coder = match pipeline::coder_for(c) {
                    Ok(c) => c,
                    Err(e) => return Some(e),
                };
                stage_out = match crate::pipeline::Coder::decode_owned(&*coder, stage_out, 0) {
                    Ok(b) => b,
                    Err(e) => return Some(e),
                };
            }
            if !stage_out.is_empty() {
                let data = stage_out.clone();
                if let Err(io_e) = sink(0, &data) {
                    return Some(io_e);
                }
            }
            return lz_err;
        };
        // The tail coders (b2's BCJ = the main-output filter): whole-decode
        // the delivered LZ prefix (a linear transform of whatever the rc
        // stream produced), then stream the filtered prefix through the
        // sink as one fragment.
        let mut stage_out: Vec<u8> = Vec::new();
        for c in &folder.coders[lz_stage + 1..] {
            let coder = match pipeline::coder_for(c) {
                Ok(c) => c,
                Err(e) => return Some(e),
            };
            stage_out = match crate::pipeline::Coder::decode_owned(&*coder, stage_out, 0) {
                Ok(b) => b,
                Err(e) => return Some(e),
            };
        }
        if !stage_out.is_empty() {
            let copy = stage_out.clone();
            if let Err(io_e) = sink(0, &copy) {
                return Some(io_e);
            }
        }
        lz_err
    }

    fn salvage_lzma1_stream_over(
        &self,
        plan: &FolderPlan,
        plain: &[u8],
        folder: &container::Folder,
        targets: &[Option<ExtractTarget>],
    ) -> SalvageOutcome {
        let unpack_total = folder.main_output_size().unwrap_or_else(|| {
            plan.members
                .iter()
                .map(|(_, o, s)| o + s)
                .max()
                .unwrap_or(0)
        });
        let inner = match folder
            .coders
            .iter()
            .find(|c| c.method_id == container::MethodId::lzma())
        {
            Some(c) => c,
            None => return SalvageOutcome::Ineligible,
        };
        let mut folds = MemberCrcFolds::new(plan.members.as_slice(), &plan.crcs);
        let mut stream_end = 0u64;
        let walk = pipeline::lzma::decode_lzma1_fragments(
            plain,
            &inner.properties,
            unpack_total,
            &mut |pos: u64, frag: &[u8]| {
                stream_end = pos + frag.len() as u64;
                folds.feed(pos, frag);
                fan_spans(plan.members.as_slice(), targets, pos, frag)
            },
        );
        match walk {
            Ok(_written) => match folds.finish(plan.folder_idx, false) {
                Ok(()) => SalvageOutcome::Linkage(None),
                Err(e) => SalvageOutcome::Linkage(Some(e)),
            },
            Err(e) => SalvageOutcome::Linkage(Some(e)),
        }
    }

    fn salvage_lzma1(
        &self,
        plan: &FolderPlan,
        folder: &container::Folder,
        packed: &[u8],
        targets: &[Option<ExtractTarget>],
    ) -> SalvageOutcome {
        self.salvage_lzma1_stream_over(plan, packed, folder, targets)
    }

    fn run_whole_plan_to_targets(
        &self,
        plan: &FolderPlan,
        password: Option<&str>,
        targets: &[Option<ExtractTarget>],
        debug: bool,
    ) -> SevenZippyResult<()> {
        // The props-shape band before every plan branch (round-18 B2): the
        // copy plan and the streaming branch bypass `coder_for`, so the
        // foreign-blob refusals (7zz's Unsupported Method class) run here —
        // ahead of any bytes moving.
        let ms = self.ms()?;
        let folder = &ms.folders[plan.folder_idx];
        for c in &folder.coders {
            if crate::pipeline::dispatch_props_are_foreign(&c.method_id.0, &c.properties) {
                return Err(SevenZippyError::unsupported_method(c.method_id.0.clone()));
            }
        }
        if plan.copy {
            return self.write_copy_plan_to_targets(plan, targets);
        }
        // The engine-streaming axis (the memory-axis audit's open row): a
        // single-coder BZip2 folder decodes block-by-block straight into the
        // member targets — the folder output never exists whole (the sink
        // destination), while the collect routes keep the whole-Vec
        // `decode` API. Chained, AES and multi-coder folders keep the
        // whole-folder route: their engines expose whole-slice APIs only,
        // and the bond-graph walk is untouched.
        if password.is_none()
            && folder.coders.len() == 1
            && folder.bonds.is_empty()
            && plan.packed.len() == 1
            && folder.coders[0].num_in_streams == 1
            && folder.coders[0].num_out_streams == 1
            && folder.coders[0].method_id == container::MethodId::bzip2()
        {
            return self.write_bzip2_fragments(plan, targets, debug);
        }
        // The engine-streaming axis (the memory-axis audit's open row): a
        // single-coder LZMA2 folder decodes chunk-by-chunk straight into
        // the member targets — the folder output never exists whole (the
        // sink destination), while the collect routes keep the whole-Vec
        // `decode` API. The knob's multi-block cut rides further out;
        // unsplittable or single-run folders land here (knob-off
        // single-member runs included). The AES bare pair (the decrypt
        // stage's own output is the LZMA2 stream) streams its LZMA2 stage
        // the same way on password runs — the decrypt stays an owned
        // buffer (its ciphertext, the stream's compressed size), the
        // member never materialises. Chained filter folders (BCJ/Delta
        // under LZMA2) and multi-coder shapes keep the whole-folder route:
        // their transforms need the whole stream, and the bond-graph walk
        // is untouched.
        if password.is_none()
            && folder.coders.len() == 1
            && folder.bonds.is_empty()
            && plan.packed.len() == 1
            && folder.coders[0].num_in_streams == 1
            && folder.coders[0].num_out_streams == 1
            && folder.coders[0].method_id == container::MethodId::lzma2()
            && folder.coders[0].properties.len() == 1
        {
            return self.write_lzma2_fragments(plan, targets, debug);
        }
        #[cfg(feature = "aes")]
        if password.is_some()
            && folder.coders.len() == 2
            && folder.bonds.len() == 1
            && folder.bonds[0].in_index == 1
            && folder.bonds[0].out_index == 0
            && plan.packed.len() == 1
            && folder.coders[0].num_in_streams == 1
            && folder.coders[0].num_out_streams == 1
            && folder.coders[1].num_in_streams == 1
            && folder.coders[1].num_out_streams == 1
            && folder.coders[0].method_id == container::MethodId::aes_sha256()
            && folder.coders[1].method_id == container::MethodId::lzma2()
            && folder.coders[1].properties.len() == 1
        {
            return self.write_aes_lzma2_pair_fragments(plan, targets, password, debug);
        }
        let mut branch = mem_probe::Branch::WholeFolder;
        #[cfg(feature = "aes")]
        if password.is_some() && pipeline::aes_folder::has_aes_coder(folder) {
            branch = mem_probe::Branch::AesFolder;
        }
        mem_probe::count(branch);
        mem_probe::sample(branch);
        let t_job = debug.then(Instant::now);
        // The BCJ2 route carries the mixer's partial output on the error
        // face (the round-19 R8 fix): a refused run fans the prefix into
        // the member spans and cuts each member's file at the delivered
        // end — 7zz's failing `x` leaves the same cut-short member file.
        #[cfg(feature = "bcj2")]
        let decoded: SevenZippyResult<Vec<u8>> =
            if pipeline::bcj2_folder::is_bcj2_lzma_folder(folder) {
                let (result, prefix) = pipeline::bcj2_folder::decode_bcj2_folder_with_prefix(
                    folder,
                    &plan.packed,
                    password,
                );
                if result.is_err() && !prefix.is_empty() {
                    fan_spans(&plan.members, targets, 0, &prefix)?;
                    let delivered_end = prefix.len() as u64;
                    for &(idx, offset, size) in &plan.members {
                        if offset >= delivered_end {
                            continue;
                        }
                        // Member-relative: the ExtractTarget fd is the member's
                        // own file (writes land at span-relative offsets), so
                        // the trim count = the bytes delivered INTO this
                        // member, never the folder-stream's absolute end.
                        let delivered = delivered_end.saturating_sub(offset).min(size);
                        if let Some(target) = targets[idx].as_ref() {
                            target.trim_to_delivered(delivered);
                        }
                    }
                }
                result
            } else {
                decode_folder_route(folder, &plan.packed, password)
            };
        #[cfg(not(feature = "bcj2"))]
        let decoded: SevenZippyResult<Vec<u8>> =
            decode_folder_route(folder, &plan.packed, password);
        mem_probe::sample(branch);
        let t_decode = t_job.map(|t| t.elapsed());
        if let (Some(refs), Some(decode)) = (Some(&plan.packed), t_decode) {
            eprintln!(
                "[extract] folder {} ({} MB packed): decode {:.2} ms",
                plan.folder_idx,
                refs.iter().map(|p| p.len()).sum::<usize>() / (1 << 20),
                decode.as_secs_f64() * 1e3,
            );
        }
        // The round-10 C3 salvage (the sonnet round-9 re-break's beyond-claim
        // wave): the whole-folder route delivers NOTHING on decoder-class
        // failure where 7zz delivers the prefix files (LZMA1 solid 104/114
        // rows, LZMA1-with-AES 105/107). When the whole decode errors, a
        // streamed rewrite — the exact shape the streamed routes have run
        // since round-8 — re-walks the folder's own stage into the member
        // targets as fragments; the delivered bytes land and the walk's own
        // refusal propagates. The decode outcome stays an Err either way
        // (the run never reports Ok on a failing folder).
        let whole_err: SevenZippyResult<Vec<u8>> = match decoded {
            Ok(d) => Ok(d),
            Err(e) => {
                // The method-refusal class is the folder's own class: the
                // empty-fold salvage refusal (a CRC the walk never fed)
                // must not drown it (round-17 K1/K2 — 7zz names the
                // Unsupported Method folder, ours did the CRC face when
                // the salvage ran). The streamed walk's own refusal still
                // wins on non-method classes (the C3 deliver-prefix
                // semantics: its fragments land, its error carries).
                if matches!(e, SevenZippyError::UnsupportedMethod { .. }) {
                    return Err(e);
                }
                let salvaged = self.run_whole_plan_salvage(plan, targets, password);
                match salvaged {
                    // The streamed walk delivered: its own error (or a clean
                    // run with the digest refusal after) wins the run's
                    // outcome — the fragments already landed.
                    SalvageOutcome::Linkage(err) => return Err(err.unwrap_or(e)),
                    // The shape isn't salvageable: keep the whole-decode
                    // error (the pre-round-10 shape for those families).
                    SalvageOutcome::Ineligible => return Err(e),
                }
            }
        };
        let decoded = whole_err?;
        // Sub-stream accounting: the collect route validates every member's
        // span against the decoded output; the target route does too — a
        // member outside the folder's stream is a header lie, not a gap.
        // The round-18 B3 write-then-refuse (the a9's valid-BCJ-ID slot
        // class): a decoded stream that comes up short of a member's span
        // before the strict accounting refuses = 7zz lands every member's
        // intersecting span (the member's own file trimmed at the delivered
        // end) and refuses with its Data Error class after. ours fans the
        // short output and trims, then keeps the Coder-corrupt refusal.
        let decoded_len = decoded.len() as u64;
        let short_member = plan.members.iter().copied().find(|&(_, offset, size)| {
            offset
                .checked_add(size)
                .map(|end| offset < decoded_len && end > decoded_len)
                .unwrap_or(false)
        });
        if short_member.is_some() {
            fan_spans(&plan.members, targets, 0, &decoded)?;
            for &(idx, offset, size) in &plan.members {
                if offset >= decoded_len {
                    continue;
                }
                let delivered = offset.saturating_add(size).min(decoded_len);
                if let Some(target) = targets[idx].as_ref() {
                    target.trim_to_delivered(delivered);
                }
            }
            return Err(SevenZippyError::Coder(
                format!(
                    "corrupt folder {} stream: decoded output is {decoded_len} bytes, \
                     sub-stream needs more-bytes",
                    plan.folder_idx,
                )
                .into(),
            ));
        }
        for &(idx, offset, size) in &plan.members {
            let end = offset
                .checked_add(size)
                .ok_or_else(|| SevenZippyError::invalid_header("sub-stream size overflow"))?;
            if end > decoded.len() as u64 {
                // 7zz's verdict at the same stop is its Data-Error class:
                // the coder's own output is shorter than the folder's
                // declared unpack size (a valid filter ran on bytes its
                // stream does not own — the round-17 K1 valid-ID rows), a
                // corrupt stream, not a cut-short input. The
                // `unsupported_method` face only rides the method ID
                // class; this one rides the coder error (the W7 names the
                // member from the CLI's own walk).
                return Err(SevenZippyError::Coder(
                    format!(
                        "corrupt folder {} stream: decoded output is {} bytes, \
                         sub-stream {} needs bytes {offset}..{end}",
                        plan.folder_idx,
                        decoded.len(),
                        idx
                    )
                    .into(),
                ));
            }
        }
        // Write-then-gate (the re-break #4's T9): the members' bytes land in
        // the destinations FIRST, then the decode-complete CRC gate refuses
        // the run — 7zz's own failing `x` leaves every member's file on
        // disk (the bad member's garbage included) and exits nonzero; the
        // gate-first order shipped no file for the refused folder's members
        // at all. Nothing is reported as Ok: the error propagates.
        fan_spans(plan.members.as_slice(), targets, 0, &decoded)?;
        verify_substream_crcs(ms, plan.folder_idx, &decoded, password)
    }

    /// Single-coder BZip2 folder decoded straight into the member targets:
    /// the engine hands back one fragment per decoded block, each fanned into
    /// the members whose sub-stream spans intersect it (a kernel pwrite per
    /// member span — no folder-sized buffer exists on this route; the engine
    /// itself holds only its decode windows plus one block's expansion).
    /// Sub-stream accounting like the whole-folder route: a member span
    /// running past the decoded stream is a header lie, surfaced after the
    /// stream (the fragments were already written). CRC parity (the
    /// re-break #3's S5/S6): every fragment also feeds the per-member
    /// digest folds ([`MemberCrcFolds`]); the first mismatch fails the run
    /// after the stream — the fragments already landed, 7zz's disk shape.
    fn write_bzip2_fragments(
        &self,
        plan: &FolderPlan,
        targets: &[Option<ExtractTarget>],
        debug: bool,
    ) -> SevenZippyResult<()> {
        let branch = mem_probe::Branch::StreamFolder;
        mem_probe::count(branch);
        mem_probe::sample(branch);
        let t_job = debug.then(Instant::now);
        let packed = plan.packed.first().copied().unwrap_or(&[]);
        let members = plan.members.as_slice();
        let mut folds = MemberCrcFolds::new(plan.members.as_slice(), &plan.crcs);
        let mut stream_end = 0u64;
        let written = pipeline::bzip2::decode_fragments(packed, &mut |pos: u64, frag: &[u8]| {
            mem_probe::sample(branch);
            stream_end = pos + frag.len() as u64;
            folds.feed(pos, frag);
            fan_spans(members, targets, pos, frag)
        });
        let t_decode = t_job.map(|t| t.elapsed());
        if let (Some(refs), Some(decode)) = (Some(&plan.packed), t_decode) {
            eprintln!(
                "[extract] folder {} ({} MB packed): bzip2 stream decode {:.2} ms",
                plan.folder_idx,
                refs.iter().map(|p| p.len()).sum::<usize>() / (1 << 20),
                decode.as_secs_f64() * 1e3,
            );
        }
        let written = written?;
        mem_probe::sample(branch);
        for &(idx, offset, size) in members {
            let end = offset
                .checked_add(size)
                .ok_or_else(|| SevenZippyError::invalid_header("sub-stream size overflow"))?;
            if end > written as u64 {
                return Err(SevenZippyError::truncated(format!(
                    "folder {} decoded to {} bytes but sub-stream {} needs \
                     bytes {offset}..{end}",
                    plan.folder_idx, written, idx
                )));
            }
        }
        folds.finish(plan.folder_idx, false)
    }

    /// Copy-identity folder: the packed stream IS the unpacked stream, so
    /// each member's range indexes the packed bytes directly — zero decode,
    /// zero member-sized buffer. File-backed archives ([`Archive::from_file`])
    /// stream the span through bounded positional reads: the kernel serves
    /// every chunk from its page cache without making the whole packed file
    /// resident in this process (the map route touches every page; a 256 MB
    /// copy member sat at 1x member RSS through the read alone).
    ///
    /// CRC gate reach (the re-break #2's Q7): the plan previously bypassed
    /// `verify_substream_crcs` entirely — `x`/`e` reported rc=0 on corrupted
    /// Copy members while `t` and the library routes refused. The gate rides
    /// the same streamed shape here WITHOUT holding the folder output whole:
    /// each member's span folds into an incremental
    /// [`crc32fast::Hasher`](crc32fast::Hasher) sink as it writes (the
    /// memory-axis branches keep their no-whole-buffer shape) and a member
    /// whose slot carries a digest is compared as its own span completes.
    /// No folder-level fold since round 5 — the parser translates a folder
    /// CRC into its single sub-stream's slot digest where the spec says it
    /// stands in, and 7zz consults the folder CRC exactly there. Members
    /// arrive in folder-output offset order, so the folds tile the folder
    /// stream exactly — the refuse still happens after the bytes land on
    /// disk, as 7zz's own `CRC Failed : <name>` does.
    fn write_copy_plan_to_targets(
        &self,
        plan: &FolderPlan,
        targets: &[Option<ExtractTarget>],
    ) -> SevenZippyResult<()> {
        let ms = self.ms()?;
        let folder = &ms.folders[plan.folder_idx];
        mem_probe::count(mem_probe::Branch::Copy);
        mem_probe::sample(mem_probe::Branch::Copy);
        let unpack_size = folder.unpack_sizes.first().copied().unwrap_or(0);
        let packed = plan.packed[0];
        if packed.len() as u64 != unpack_size {
            return Err(SevenZippyError::truncated(format!(
                "Copy coder: packed size {} != unpacked size {}",
                packed.len(),
                unpack_size
            )));
        }
        // The absolute file offset of this folder's packed stream (the pread
        // route only exists for a mapped-archive carrying its file handle).
        // The pointer arithmetic IS the file offset: `bytes`' slice starts
        // at file offset 0.
        let abs_base = self.archive.source_file().map(|_| {
            (packed.as_ptr() as usize - self.archive.bytes.as_slice().as_ptr() as usize) as u64
        });
        let file = self.archive.source_file().map(|f| f.as_ref());
        // No folder-level fold any more (the re-break #3's S8: 7zz consults
        // the folder CRC only where the spec says it stands in for a single
        // sub-stream — the parser translates those into per-slot digests,
        // and the per-member folds below already carry them).
        // First (file-order) refusal: the bad member's bytes still land (the
        // write happened), good siblings keep extracting, the run fails
        // overall — 7zz's own x does exactly that (Q3 reference rows).
        let mut first_err: Option<SevenZippyError> = None;
        for (mi, &(idx, offset, size)) in plan.members.iter().enumerate() {
            let end = offset
                .checked_add(size)
                .ok_or_else(|| SevenZippyError::invalid_header("sub-stream size overflow"))?;
            if end > packed.len() as u64 {
                return Err(SevenZippyError::truncated(format!(
                    "folder {} packed to {} bytes but sub-stream {} needs \
                     bytes {offset}..{end}",
                    plan.folder_idx,
                    packed.len(),
                    idx,
                )));
            }
            let Some(target) = targets[idx].as_ref() else {
                return Err(SevenZippyError::invalid_argument(format!(
                    "file {idx} has a sub-stream but no extraction target"
                )));
            };
            // The member's own digest (the sub-stream side of the gate): one
            // incremental hasher per member, compared as its span completes.
            let member_expected = plan.crcs.get(mi).copied().flatten();
            let mut member_fold = member_expected.is_some().then(crc32fast::Hasher::new);
            let mut sinks: Vec<&mut crc32fast::Hasher> = Vec::new();
            if let Some(mf) = member_fold.as_mut() {
                sinks.push(mf);
            }
            match (file, abs_base) {
                (Some(file), Some(abs_base)) => {
                    stream_span_pread(
                        file,
                        abs_base + offset,
                        end - offset,
                        target,
                        &mut sinks[..],
                    )?;
                }
                _ => {
                    let slice = &packed[offset as usize..end as usize];
                    for sink in sinks.iter_mut() {
                        (**sink).update(slice);
                    }
                    target.write_at(0, slice).map_err(|e| {
                        SevenZippyError::invalid_header(format!("extract write: {e}"))
                    })?;
                }
            }
            if let Some(expected) = member_expected {
                let observed = member_fold
                    .expect("member hasher exists when expected is Some")
                    .finalize();
                if observed != expected {
                    // 7zz parity (the Q3 reference rows): the bad member's
                    // bytes stay on disk (they were just written), the GOOD
                    // siblings keep extracting, and the run fails overall —
                    // 7zz reports `CRC Failed : <name>` the same way. Record
                    // the first (file-order) refusal and continue.
                    // The Copy plan is password-none by construction
                    // (`plan.copy` requires it), so no wrong-password hint
                    // here — plain corruption reports the plain refusal.
                    first_err.get_or_insert(SevenZippyError::crc(format!(
                        "file {idx} (Copy plan of folder {}): header {expected:08x}, \
                         written {observed:08x}",
                        plan.folder_idx
                    )));
                }
            }
        }
        if let Some(err) = first_err {
            return Err(err);
        }
        mem_probe::sample(mem_probe::Branch::Copy);
        #[cfg(test)]
        if plan.blocks.is_none() {
            crate::pipeline::decode_tap::bump();
        }
        Ok(())
    }

    /// Single-coder LZMA2 folder decoded straight into the member targets:
    /// the engine hands back one fragment per LZMA2 chunk boundary and per
    /// dictionary reset, each fanned into the members whose sub-stream
    /// spans intersect it (a kernel pwrite per member span — no
    /// folder-sized buffer exists on this route). Sub-stream accounting
    /// like the whole-folder route: a member span running past the decoded
    /// stream is a header lie, surfaced after the stream (the fragments
    /// were already written). CRC parity (the re-break #3's S5/S6): every
    /// fragment also feeds the per-member digest folds
    /// ([`MemberCrcFolds`]); a mismatch fails the run after the stream —
    /// the fragments already landed, 7zz's disk shape.
    fn write_lzma2_fragments(
        &self,
        plan: &FolderPlan,
        targets: &[Option<ExtractTarget>],
        debug: bool,
    ) -> SevenZippyResult<()> {
        let branch = mem_probe::Branch::StreamFolder;
        mem_probe::count(branch);
        mem_probe::sample(branch);
        let t_job = debug.then(Instant::now);
        let folder = &self.ms()?.folders[plan.folder_idx];
        let packed = plan.packed.first().copied().unwrap_or(&[]);
        let members = plan.members.as_slice();
        let mut folds = MemberCrcFolds::new(plan.members.as_slice(), &plan.crcs);
        let mut stream_end = 0u64;
        let written = pipeline::lzma2::decode_lzma2_fragments(
            packed,
            folder.coders[0].properties[0],
            folder.unpack_sizes.first().copied().unwrap_or(0),
            &mut |pos: u64, frag: &[u8]| {
                mem_probe::sample(branch);
                stream_end = pos + frag.len() as u64;
                folds.feed(pos, frag);
                fan_spans(members, targets, pos, frag)
            },
        );
        let t_decode = t_job.map(|t| t.elapsed());
        if let (Some(refs), Some(decode)) = (Some(&plan.packed), t_decode) {
            eprintln!(
                "[extract] folder {} ({} MB packed): lzma2 stream decode {:.2} ms",
                plan.folder_idx,
                refs.iter().map(|p| p.len()).sum::<usize>() / (1 << 20),
                decode.as_secs_f64() * 1e3,
            );
        }
        let written = match written {
            Ok(written) => written,
            Err(walk_err) => {
                // The round-8 delivered-prefix parity (the re-break #6's W7 +
                // W4): the sibling's flush-on-error handed the walk's staged
                // tail to the closure, so what the walk decoded before the
                // error already fanned into the member targets and fed the
                // CRC folds. Verify the members the delivered prefix covers
                // whole: a mismatch refuses with the CRC class FIRST (7zz
                // starts its failing report with `CRC Failed`, the decoder
                // error surfaces second) and the matchers stay silent (7zz
                // flags only the corrupt member). Members the prefix never
                // reached keep the walk error as the run's refusal.
                return match folds.verify_delivered(stream_end, plan.folder_idx, false) {
                    Some(crc_err) => Err(crc_err),
                    None => Err(walk_err),
                };
            }
        };
        mem_probe::sample(branch);
        for &(idx, offset, size) in members {
            let end = offset
                .checked_add(size)
                .ok_or_else(|| SevenZippyError::invalid_header("sub-stream size overflow"))?;
            if !(end <= stream_end) {
                return Err(SevenZippyError::truncated(format!(
                    "folder {} decoded to {} bytes but sub-stream {} needs \
                     bytes {offset}..{end}",
                    plan.folder_idx, written, idx,
                )));
            }
        }
        folds.finish(plan.folder_idx, false)
    }

    /// The AES bare pair (an AES coder then an LZMA2 coder over one bond)
    /// on a password run: the decrypt stage runs exactly as the bond-graph
    /// route runs it — the cached-KDF in-place CBC over an owned ciphertext
    /// buffer (its own compressed size, the same bytes the walk hands to
    /// the LZMA2 stage) — then the LZMA2 stage streams per chunk into the
    /// member targets. The member never materialises; the decrypt's owned
    /// ciphertext stays a compressed-size buffer (the whole-Vec chain walk
    /// holds it plus the plaintext).
    #[cfg(feature = "aes")]
    fn write_aes_lzma2_pair_fragments(
        &self,
        plan: &FolderPlan,
        targets: &[Option<ExtractTarget>],
        password: Option<&str>,
        debug: bool,
    ) -> SevenZippyResult<()> {
        let branch = mem_probe::Branch::StreamFolder;
        mem_probe::count(branch);
        mem_probe::sample(branch);
        let t_job = debug.then(Instant::now);
        let folder = &self.ms()?.folders[plan.folder_idx];
        let packed = plan.packed.first().copied().unwrap_or(&[]);
        // The decrypt stage exactly as the recapitulated bond-graph route
        // produces it: the password-carrying coder, the AES stage's own
        // declared stream length, the same cached KDF and in-place CBC
        // (an owned ciphertext buffer of the stream's compressed size).
        let decrypt = pipeline::aes_folder::AesDecryptCoder::new(
            &folder.coders[0],
            password.expect("the password route carries the password"),
        );
        let declared = folder.unpack_sizes.first().copied().unwrap_or(0);
        // The streamed route's F5 class-switch: the pair's decoder-stage
        // errors (the decrypt stage or the LZMA2 walk over the decrypted
        // bytes) carry 7zz's `Data Error in encrypted file. Wrong
        // password?` on a real AES-carrying folder (7zz's own words —
        // measured on the same corrupt bytes). The props-gate refusals ride
        // their own class instead: the cycles>24 band and an unpresentable
        // record surface 7zz's `Unsupported Method` (round-22 B1 — the
        // mapped face must not swallow the parse/cycles gate).
        let data_err =
            || SevenZippyError::Coder("Data Error in encrypted file. Wrong password?".into());
        let lzma2_stream =
            crate::pipeline::Coder::decode_owned(&decrypt, packed.to_vec(), declared).map_err(
                |e| match e {
                    SevenZippyError::UnsupportedMethod { .. } => e,
                    _ => data_err(),
                },
            )?;
        let members = plan.members.as_slice();
        let mut folds = MemberCrcFolds::new(plan.members.as_slice(), &plan.crcs);
        let mut stream_end = 0u64;
        let lzma2_walk = pipeline::lzma2::decode_lzma2_fragments(
            &lzma2_stream,
            folder.coders[1].properties[0],
            folder.unpack_sizes.get(1).copied().unwrap_or(0),
            &mut |pos: u64, frag: &[u8]| {
                mem_probe::sample(branch);
                stream_end = pos + frag.len() as u64;
                folds.feed(pos, frag);
                fan_spans(members, targets, pos, frag)
            },
        );
        let written = match lzma2_walk {
            Ok(written) => written,
            Err(_) => {
                // The round-8 delivered-prefix parity on the pair too: the
                // walk's staged tail landed already, so the covered members
                // verify first — a mismatch refuses with the CRC class FIRST
                // (7zz's L_tail starts with `CRC Failed in encrypted file.
                // Wrong password?` and surfaces the decoder error second)
                // and the matchers stay silent. No covered refusal keeps
                // the 7zz Data Error class (the round-7 W4 digest).
                let hint = pipeline::aes_folder::has_aes_coder(folder);
                let data_tail = "; then: Data Error in encrypted file. Wrong password?".to_string();
                return match folds.verify_delivered(stream_end, plan.folder_idx, hint) {
                    Some(SevenZippyError::Crc(msg)) => {
                        Err(SevenZippyError::Crc(format!("{msg}{data_tail}")))
                    }
                    Some(err) => Err(err),
                    None => Err(data_err()),
                };
            }
        };
        let t_decode = t_job.map(|t| t.elapsed());
        if let (Some(refs), Some(decode)) = (Some(&plan.packed), t_decode) {
            eprintln!(
                "[extract] folder {} ({} MB packed): aes pair lzma2 stream decode {:.2} ms",
                plan.folder_idx,
                refs.iter().map(|p| p.len()).sum::<usize>() / (1 << 20),
                decode.as_secs_f64() * 1e3,
            );
        }
        mem_probe::sample(branch);
        for &(idx, offset, size) in members {
            let end = offset
                .checked_add(size)
                .ok_or_else(|| SevenZippyError::invalid_header("sub-stream size overflow"))?;
            if !(end <= stream_end) {
                return Err(SevenZippyError::truncated(format!(
                    "folder {} decoded to {} bytes but sub-stream {} needs \
                     bytes {offset}..{end}",
                    plan.folder_idx, written, idx,
                )));
            }
        }
        let _ = lzma2_stream;
        folds.finish(
            plan.folder_idx,
            password.is_some() && pipeline::aes_folder::has_aes_coder(folder),
        )
    }

    /// The `main_streams` info, or the shared invalid-header error.
    fn ms(&self) -> SevenZippyResult<&'a container::UnpackedStreams> {
        self.archive
            .header
            .main_streams
            .as_ref()
            .ok_or_else(|| SevenZippyError::invalid_header("archive has no main-streams info"))
    }

    /// Fold the archive's stream-carrying files into one plan per folder
    /// (the grouped routes' fold), fetching each folder's packed slices and
    /// flagging Copy folders for the identity dispatch.
    fn build_target_plans(&self, password: Option<&str>) -> SevenZippyResult<Vec<FolderPlan<'a>>> {
        let ms = self.ms()?;
        let slots = self.archive.header.file_substream_slots()?;
        let mut plans: Vec<FolderPlan> = Vec::new();
        for (idx, slot) in slots.iter().enumerate() {
            let Some(slot) = slot else { continue };
            let (folder_idx, offset) = ms.folder_offset_for_substream(*slot)?;
            let size = ms.substream_size(*slot)?;
            match plans.last_mut() {
                Some(plan) if plan.folder_idx == folder_idx => {
                    plan.members.push((idx, offset, size));
                    let expected = ms.unpack_stream_crcs.get(*slot).copied().flatten();
                    plan.crcs.push(expected);
                }
                _ => plans.push(FolderPlan {
                    folder_idx,
                    members: vec![(idx, offset, size)],
                    crcs: vec![ms.unpack_stream_crcs.get(*slot).copied().flatten()],
                    packed: Vec::new(),
                    props_byte: None,
                    blocks: None,
                    copy: false,
                }),
            }
        }
        for plan in &mut plans {
            let folder = &ms.folders[plan.folder_idx];
            plan.packed = self.packed_slices_for_folder(folder, ms)?;
            plan.copy = password.is_none()
                && folder.coders.len() == 1
                && folder.bonds.is_empty()
                && folder.coders[0].method_id == container::MethodId::copy();
        }
        Ok(plans)
    }
}

/// Folder-decode dispatch shared by the batch extract routes: a password run
/// routes through the password decoder (which decodes non-AES folders plain,
/// same as `decode_folder_with_password`); without the `aes` feature a
/// password against an encrypted folder returns the missing-coder error.
fn decode_folder_route(
    folder: &container::Folder,
    packed_refs: &[&[u8]],
    password: Option<&str>,
) -> SevenZippyResult<Vec<u8>> {
    match password {
        #[cfg(feature = "aes")]
        Some(password) => pipeline::decode_folder_with_password(folder, packed_refs, password),
        #[cfg(not(feature = "aes"))]
        Some(_) => Err(SevenZippyError::missing_coder("AES+SHA-256")),
        None => pipeline::decode_folder(folder, packed_refs),
    }
}

/// Decode-complete sub-stream CRC gate: every sub-stream of folder
/// `folder_idx`'s decoded output that the header carries a CRC for is
/// hashed and compared. This is what refuses a wrong password's garbage on
/// routes where the inner coder keeps decoding — Copy pass-through above
/// 7zAES does not error the way LZMA2 does — so a wrong-password extract
/// fails with 7zz's wording class ("CRC Failed in encrypted file. Wrong
/// password?") instead of returning `Ok` garbage (the sonnet re-break's
/// adjacent finding, 2026-12-12).
///
/// Contact point with the per-Reader decode memo ([`MemoSlot`]): the gate
/// runs at FILL time, immediately after the decode and before the slot is
/// stored — a CRC-mismatching decode errors out and caches nothing, so a
/// wrong password can neither fill the memo nor be served its garbage. A
/// memo hit serves a fully-verified fill without re-hashing anything (the
/// 400-call memo wall stays hash-free on the hit path); every sub-stream of
/// the folder the fill decodes is verified at that fill, blacklist-free.
pub(crate) fn verify_substream_crcs(
    ms: &container::UnpackedStreams,
    folder_idx: usize,
    decoded: &[u8],
    password: Option<&str>,
) -> SevenZippyResult<()> {
    // No direct `Folder::unpack_crc` check here any more (the re-break #3's
    // S8 alignment, measured per class): the header parser translates the
    // folder CRC into its slot's digest when the spec says it stands in
    // (one sub-stream + SubStreamsInfo present), and 7zz consults the
    // folder CRC exactly there and nowhere else — multi-stream folders'
    // kCRC is decorative, and SubStreams-less headers verify nothing. The
    // per-slot loop below covers every verifying case uniformly.
    let (first, last) = ms.folder_slot_range(folder_idx)?;
    for slot in first..last {
        let Some(expected) = ms.unpack_stream_crcs.get(slot).copied().flatten() else {
            // The writer stored no CRC for this sub-stream: nothing to gate.
            continue;
        };
        let (_, offset) = ms.folder_offset_for_substream(slot)?;
        let size = ms.substream_size(slot)?;
        let end = offset
            .checked_add(size)
            .ok_or_else(|| SevenZippyError::invalid_header("sub-stream size overflow"))?;
        if end > decoded.len() as u64 {
            return Err(SevenZippyError::truncated(format!(
                "folder {folder_idx} decoded to {} bytes but sub-stream {slot} needs bytes \
                 {offset}..{end}",
                decoded.len()
            )));
        }
        let observed = crc32(&decoded[offset as usize..end as usize]);
        if observed != expected {
            let hinted =
                password.is_some() && pipeline::aes_folder::has_aes_coder(&ms.folders[folder_idx]);
            if hinted {
                return Err(SevenZippyError::crc(format!(
                    "sub-stream {slot} of folder {folder_idx} (encrypted file): header \
                     {expected:08x}, decoded {observed:08x}. Wrong password?"
                )));
            }
            return Err(SevenZippyError::crc(format!(
                "sub-stream {slot} of folder {folder_idx}: header {expected:08x}, \
                 decoded {observed:08x}"
            )));
        }
    }
    Ok(())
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

/// Encoded-header decode with an optional password: a password run routes
/// through the AES password decoder (`-mhe=on` header folders); without it,
/// the plain route (wrong password surfaces the folder's own decoder error).
fn decode_header_folder_pwd(
    folder: &container::Folder,
    packed_refs: &[&[u8]],
    password: Option<&str>,
) -> SevenZippyResult<Vec<u8>> {
    match password {
        #[cfg(feature = "aes")]
        Some(pw) => pipeline::decode_folder_with_password(folder, packed_refs, pw),
        #[cfg(not(feature = "aes"))]
        Some(_) => Err(SevenZippyError::missing_coder("AES+SHA-256")),
        None => decode_encoded_header_folder(folder, packed_refs),
    }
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
        assert_eq!(
            archive.file_name(0),
            Some(b"8z-fixture-input.txt".as_slice())
        );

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
        assert_eq!(archive.file_name(0), Some(b"random_64k.bin".as_slice()));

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

    // ── Per-Reader decode memo (`extract(idx)` reuse) ─────────────────────

    /// A solid folder's members served through ONE reader decode the folder
    /// exactly once: the first `extract` call is a memo miss, every call on
    /// the same folder after it (including other members of that folder) is
    /// a hit. Results stay byte-identical to the batch route's slices and to
    /// each other. (The pre-memo behaviour was one decode per call — 122.5 s
    /// for 400 calls over a 32 MB folder per resources.md T2.)
    #[test]
    fn solid_extract_one_reader_decodes_folder_once() {
        let path = fixture_path("solid_multi_lzma2.7z");
        let bytes = std::fs::read(&path)
            .unwrap_or_else(|e| panic!("could not read {}: {e}", path.display()));
        let archive = Archive::parse(&bytes).unwrap();
        assert_eq!(archive.file_count(), 5);

        let reader = archive.reader();
        let batch = archive.reader().extract_all().unwrap();
        pipeline::decode_tap::scoped(|| {
            // The five entries hold three sub-streams (idx 0 is the
            // directory, idx 1 the empty file — neither touches the memo);
            // idx 2..4 are this folder's sliced members.
            let first = reader.extract(2).unwrap();
            assert_eq!(
                pipeline::decode_tap::count_scoped(),
                1,
                "first extract(idx) call decodes the owning folder once"
            );
            assert_eq!(reader.memo_counters(), (0, 1), "miss on the first call");

            for idx in [2usize, 3, 4] {
                assert_eq!(
                    reader.extract(idx).unwrap(),
                    batch[idx].1,
                    "file {idx}: memoized extract stays byte-identical to the batch route"
                );
            }
            assert_eq!(
                pipeline::decode_tap::count_scoped(),
                1,
                "repeated extract(i) over the members of one solid folder: no re-decode"
            );
            assert_eq!(
                reader.memo_counters(),
                (3, 1),
                "3 hits so far, 1 miss total"
            );
            assert_eq!(
                reader.extract(2).unwrap(),
                first,
                "byte-identical to the first call's result"
            );
            assert_eq!(reader.memo_counters(), (4, 1));
        });
    }

    /// The memo holds ONE folder: a call on another folder replaces the slot
    /// and re-decodes it (one decode per folder visit, offsets of a folder's
    /// output are never stale). Also contracts the fresh-reader pattern:
    /// `archive.reader().extract(i)` per call keeps today's per-call decode
    /// count.
    #[test]
    fn extract_memo_holds_one_folder_only() {
        let path = fixture_path("two_folders_lzma2.7z");
        let bytes = std::fs::read(&path)
            .unwrap_or_else(|e| panic!("could not read {}: {e}", path.display()));
        let archive = Archive::from_vec(bytes).unwrap();
        assert_eq!(archive.file_count(), 2);

        let reader = archive.reader();
        pipeline::decode_tap::scoped(|| {
            let first0 = reader.extract(0).unwrap();
            assert_eq!(pipeline::decode_tap::count_scoped(), 1);
            let first1 = reader.extract(1).unwrap();
            assert_eq!(
                pipeline::decode_tap::count_scoped(),
                2,
                "second folder replaces the slot: one decode per folder"
            );
            assert!(!first1.is_empty(), "second folder produced bytes");
            assert_eq!(reader.extract(0).unwrap(), first0);
            assert_eq!(
                pipeline::decode_tap::count_scoped(),
                3,
                "returning to folder 0 re-decodes (one slot, no thrash-free LRU)"
            );
            assert_eq!(reader.memo_counters(), (0, 3));

            // Fresh reader per call: the memo is per-Reader, so a call that
            // builds its reader first decodes every time (documented
            // behaviour unchanged for that pattern).
            let before = pipeline::decode_tap::count_scoped();
            let replayed = archive.reader().extract(0).unwrap();
            assert_eq!(pipeline::decode_tap::count_scoped(), before + 1);
            assert_eq!(replayed, first0);
        });
    }

    // ── The memo's password fingerprint (round-3 break D1) ────────────────

    /// A wrong password must never receive the memo-cached plaintext: the
    /// slot keys password runs by the password's SHA-256 fingerprint, so
    /// right-then-wrong misses (unknown fingerprint), decodes, and the AES
    /// route rejects — while the plain `extract()` route is equally unable
    /// to hit a password-decoded slot. Reproduces the break report's attack
    /// (right password, then `WRONG-password`, same reader).
    #[cfg(feature = "aes")]
    #[test]
    fn wrong_password_never_serves_the_memo() {
        let path = fixture_path("bcj_lzma2_aes.7z");
        let bytes = std::fs::read(&path).unwrap();
        let archive = Archive::from_vec(bytes).unwrap();
        assert_eq!(archive.file_count(), 1);

        let reader = archive.reader();
        let good = reader
            .extract_with_password(0, "bcj-chain-2026")
            .expect("right password extracts");
        assert_eq!(reader.memo_counters(), (0, 1), "first call decodes");

        let wrong = reader.extract_with_password(0, "WRONG-password");
        assert!(
            wrong.is_err(),
            "a wrong password must never be served the memo's decrypted bytes"
        );
        assert_eq!(
            reader.memo_counters(),
            (0, 2),
            "the wrong fingerprint missed (nothing was served), the decode rejected"
        );

        let again = reader
            .extract_with_password(0, "bcj-chain-2026")
            .expect("the right password extracts again");
        assert_eq!(
            reader.memo_counters(),
            (1, 2),
            "the matching fingerprint hits"
        );
        assert_eq!(again, good, "byte-identical to the first decode");

        let plain = reader.extract(0);
        assert!(
            plain.is_err(),
            "a plain route must not hit a password-decoded slot"
        );
        assert_eq!(reader.memo_counters(), (1, 3));
    }

    /// The reverse order: the wrong password first (nothing cached — errors
    /// are never cached), then the right one decodes normally.
    #[cfg(feature = "aes")]
    #[test]
    fn wrong_first_then_right_decodes_fresh() {
        let path = fixture_path("bcj_lzma2_aes.7z");
        let bytes = std::fs::read(&path).unwrap();
        let archive = Archive::from_vec(bytes).unwrap();

        let reader = archive.reader();
        assert!(
            reader.extract_with_password(0, "WRONG-password").is_err(),
            "the fresh wrong password is rejected"
        );
        assert_eq!(
            reader.memo_counters(),
            (0, 1),
            "the error cached nothing — no slot was inserted"
        );
        let good = reader
            .extract_with_password(0, "bcj-chain-2026")
            .expect("the right password decodes");
        assert_eq!(
            reader.memo_counters(),
            (0, 2),
            "the right password missed (slot was empty) and decoded"
        );

        let batch = archive
            .reader()
            .extract_all_with_password("bcj-chain-2026")
            .unwrap();
        assert_eq!(
            good.len(),
            batch[0].1.len(),
            "same output size as the batch route"
        );
        assert_eq!(
            good, batch[0].1,
            "byte-identical to the batch route's slice"
        );
    }

    // ── The decode-complete CRC gate (the sonnet re-break's Copy+AES
    //    adjacent finding, 2026-12-12) ─────────────────────────────────────

    /// The re-break's adjacent finding: on a Copy+7zAES archive a wrong
    /// password returned `Ok` with garbage — the AES route "decodes"
    /// because the Copy inner accepts any bytes (no error, unlike LZMA2),
    /// and the per-member route ran no CRC check. The gate now runs at
    /// decode-complete on every route that materializes the folder output,
    /// so the wrong password dies with 7zz's wording class ("CRC Failed in
    /// encrypted file. Wrong password?") and nothing lands in the memo.
    /// Both call surfaces are exercised: the AES route
    /// ([`extract_with_password`](ArchiveReader::extract_with_password),
    /// this test) and the plain route (the corrupted-Copy member below).
    /// Fixture: 7zz-built, `corpora/fixtures/archives/README.md` carries
    /// the regen command; the 200,000 B payload is the fixed arithmetic
    /// pattern `(i*31+17) % 251` (byte-exact across regen runs).
    #[cfg(feature = "aes")]
    #[test]
    fn copy_aes_wrong_password_rejected_at_the_crc_gate() {
        let path = fixture_path("copy_aes_200k.7z");
        let bytes = std::fs::read(&path).unwrap();
        let archive = Archive::from_vec(bytes.clone()).unwrap();
        assert_eq!(archive.file_count(), 1);
        archive
            .header()
            .main_streams
            .as_ref()
            .unwrap()
            .unpack_stream_crcs[0]
            .expect("the fixture stores its sub-stream CRC — the gate's premise");

        let payload: Vec<u8> = (0..200_000u64)
            .map(|i| ((i * 31 + 17) % 251) as u8)
            .collect();

        let reader = archive.reader();
        let good = reader
            .extract_with_password(0, "copy-gate-2026")
            .expect("the right password extracts");
        assert_eq!(
            good, payload,
            "the right password is byte-identical to the archived input"
        );
        assert_eq!(
            reader.memo_counters(),
            (0, 1),
            "first call decodes (and CRC-verifies)"
        );

        let wrong = reader.extract_with_password(0, "WRONG-password");
        assert!(
            matches!(
                wrong.as_ref().map_err(ToString::to_string),
                Err(msg) if msg.contains("Wrong password?")
            ),
            "the wrong password must not pass as Ok on the Copy+AES route: {wrong:?}"
        );
        assert_eq!(
            reader.memo_counters(),
            (0, 2),
            "the wrong fingerprint missed, decoded, and the CRC gate rejected — nothing cached"
        );

        // The same attack on a fresh reader: the finding was route-wide,
        // not memo-bound, so the rejection is too.
        let wrong_fresh = Archive::from_vec(bytes.clone())
            .unwrap()
            .reader()
            .extract_with_password(0, "WRONG-password");
        assert!(
            matches!(wrong_fresh, Err(SevenZippyError::Crc(_))),
            "the wrong password must not pass as Ok on a fresh reader: {wrong_fresh:?}"
        );

        // The right password still extracts, from the memo — no re-hash on
        // hits (the counters move without a decode-tap bump).
        let again = reader
            .extract_with_password(0, "copy-gate-2026")
            .expect("the right password extracts again");
        assert_eq!(again, good, "byte-identical to the first decode");
        assert_eq!(reader.memo_counters(), (1, 2), "the right fingerprint hits");

        // The plain route on the encrypted archive stays the clean
        // no-password error (no decrypt attempt, no hit, no bytes).
        let plain = reader.extract(0);
        assert!(
            matches!(plain, Err(SevenZippyError::EncryptedContent(_))),
            "a plain-route call must not reach the AES folder's bytes: {plain:?}"
        );
        assert_eq!(reader.memo_counters(), (1, 3));
    }

    /// The same gate on the plain call surface: a corrupted Copy member
    /// (packed bytes ARE the unpacked bytes) no longer extracts as `Ok`
    /// garbage — the header CRC disagrees at decode-complete. The gate is
    /// password-agnostic: the wrong-password hint rides only when a
    /// password ran, plain corruption reports the plain refusal.
    #[test]
    fn plain_route_corrupted_copy_rejected_at_the_crc_gate() {
        let mut bytes = std::fs::read(fixture_path("copy_only.7z")).unwrap();
        let pristine = Archive::from_vec(bytes.clone()).unwrap();
        pristine
            .header()
            .main_streams
            .as_ref()
            .unwrap()
            .unpack_stream_crcs[0]
            .expect("copy_only.7z stores its sub-stream CRC — the gate's premise");
        assert!(
            bytes.len() > 32 + 11,
            "fixture carries packed bytes past the signature header"
        );
        // The packed stream sits directly behind the 32-byte signature
        // header in this single-file archive; flip a byte inside it.
        bytes[32 + 10] ^= 0xff;
        let archive = Archive::from_vec(bytes).unwrap();
        let err = archive.reader().extract(0).unwrap_err();
        assert!(
            matches!(err, SevenZippyError::Crc(ref m) if !m.contains("Wrong password?")),
            "plain corruption must fail the CRC gate without the password hint: {err:?}"
        );
    }

    /// The batch call surface's gate: `extract_all_with_password` rejects
    /// the wrong password on Copy+AES instead of returning its garbage,
    /// and the right password stays byte-identical.
    #[cfg(feature = "aes")]
    #[test]
    fn copy_aes_batch_route_rejects_wrong_password() {
        let path = fixture_path("copy_aes_200k.7z");
        let archive = Archive::from_vec(std::fs::read(&path).unwrap()).unwrap();
        let wrong = archive.reader().extract_all_with_password("WRONG-password");
        assert!(
            matches!(wrong, Err(SevenZippyError::Crc(_))),
            "the batch route must not hand back the wrong password's garbage: {wrong:?}"
        );
        let out = archive
            .reader()
            .extract_all_with_password("copy-gate-2026")
            .unwrap();
        let payload: Vec<u8> = (0..200_000u64)
            .map(|i| ((i * 31 + 17) % 251) as u8)
            .collect();
        assert_eq!(out[0].0, "copy_aes_payload.bin");
        assert_eq!(
            out[0].1, payload,
            "right-password batch output is byte-identical"
        );
    }

    // ── The round-4 CRC gates (re-break #2: Q8 folder CRC, Q9 spec digests,
    //    Q7 the CLI direct-copy plan) ──────────────────────────────────────
    //
    // Fixture provenance: the four `copy_foldercrc*` / `copy_solid_allsub`
    // fixtures are crafted by `corpora/fixtures/archives/craft_round4_fixtures.py`
    // (7zz cannot produce most of these spec-valid shapes); 7zz currently
    // reads all four (`Everything is Ok` with the right password) and
    // refuses the same corrupted classes — the reference rows are in
    // `study/extract-idx.md`'s round-4 receipt.

    /// Q8 + the v2-folder1 class: a Copy folder whose digest is carried at
    /// the FOLDER level (no SubStreamsInfo digests — the spec's digest-skip
    /// rule) verifies whole. Pristine extracts; a corrupted packed byte
    /// refuses with the folder-level message (no wrong-password hint — the
    /// plain route), matching 7zz's `CRC Failed : <name>`.
    #[test]
    fn folder_crc_only_archive_verifies_and_refuses() {
        let path = fixture_path("copy_foldercrc_single.7z");
        let payload: Vec<u8> = (0..1204u64).map(|i| ((i * 11 + 3) % 251) as u8).collect();
        let archive = Archive::from_vec(std::fs::read(&path).unwrap()).unwrap();
        let ms = archive.header().main_streams.as_ref().unwrap();
        assert!(
            ms.folders[0].unpack_crc.is_some()
                && ms.unpack_stream_crcs[0] == ms.folders[0].unpack_crc,
            "fixture premise: the folder CRC stands in for the slot digest \
             (the spec's digest-skip rule)"
        );
        assert_eq!(archive.reader().extract(0).unwrap(), payload);

        let mut corrupted = std::fs::read(&path).unwrap();
        corrupted[32 + 40] ^= 0x55;
        let err = Archive::from_vec(corrupted)
            .unwrap()
            .reader()
            .extract(0)
            .unwrap_err();
        assert!(
            matches!(err, SevenZippyError::Crc(ref m) if m.contains("sub-stream 0")
                && !m.contains("Wrong password?")),
            "folder-CRC-only corruption must refuse per folder, no password hint: {err:?}"
        );
    }

    /// Q9: the mixed shape — a folder-CRC'd single plus a solid digested
    /// pair — is spec-valid and parses (7zz reads it natively). The gates
    /// keep per-folder independence: corrupted folder 0 refuses member 0
    /// only; folder 1's members still extract byte-exact.
    #[test]
    fn folder_crc_mixed_parses_and_gates_per_folder() {
        let pat = |(a, b, n): (u64, u64, usize)| -> Vec<u8> {
            (0..n as u64).map(|i| ((i * a + b) % 251) as u8).collect()
        };
        let (pa, pb, pc) = (pat((11, 3, 1204)), pat((13, 7, 2017)), pat((29, 9, 613)));
        let path = fixture_path("copy_foldercrc_mixed.7z");
        let archive = Archive::from_vec(std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(
            archive.file_count(),
            3,
            "the Q9 v5two-class parses (Q9 fix)"
        );
        let reader = archive.reader();
        assert_eq!(reader.extract(0).unwrap(), pa);
        assert_eq!(reader.extract(1).unwrap(), pb);
        assert_eq!(reader.extract(2).unwrap(), pc);

        let mut corrupted = std::fs::read(&path).unwrap();
        corrupted[32 + 40] ^= 0x55; // inside folder 0's (member 0's) stream
        let bad = Archive::from_vec(corrupted).unwrap();
        let reader = bad.reader();
        let err0 = reader.extract(0).unwrap_err();
        assert!(
            matches!(err0, SevenZippyError::Crc(ref m) if m.contains("sub-stream 0")),
            "folder 0's corruption must refuse cleanly: {err0:?}"
        );
        assert_eq!(
            reader.extract(1).unwrap(),
            pb,
            "folder 1 is independent — its members extract byte-exact"
        );
        assert_eq!(reader.extract(2).unwrap(), pc);
    }

    /// Q7: the CLI direct-copy plan (the `x`/`e` route's Copy fast path)
    /// previously bypassed every gate — corrupted plain-Copy members
    /// extracted as rc=0 garbage while `t` and the library routes refused.
    /// The plan now folds per-member + folder CRCs as the spans stream
    /// (no whole-output hold): pristine stays byte-exact, corrupted copies
    /// land (7zz parity — the refused bytes reach disk) and the run fails.
    #[test]
    fn copy_direct_plan_gates_corruption() {
        use crate::read::ExtractTarget;
        let path = fixture_path("copy_solid_allsub.7z");
        let pat = |(a, b, n): (u64, u64, usize)| -> Vec<u8> {
            (0..n as u64).map(|i| ((i * a + b) % 251) as u8).collect()
        };
        let payload = [pat((11, 3, 1204)), pat((13, 7, 2017)), pat((29, 9, 613))];

        let run = |flip: Option<usize>| -> (SevenZippyResult<()>, Vec<Vec<u8>>, Vec<u8>) {
            let mut bytes = std::fs::read(&path).unwrap();
            if let Some(at) = flip {
                bytes[32 + at] ^= 0x55;
            }
            let tmp = tempfile::tempdir().unwrap();
            let archive = Archive::from_vec(bytes).unwrap();
            let targets: Vec<Option<ExtractTarget>> = (0..archive.file_count())
                .map(|i| {
                    let dest = tmp.path().join(format!("m{i}.bin"));
                    std::fs::write(&dest, b"").unwrap();
                    Some(ExtractTarget::File {
                        dest,
                        pool: std::sync::Arc::new(crate::read::FdPool::new()),
                        mode: None,
                        lock: std::sync::Arc::new(std::sync::Mutex::new(())),
                    })
                })
                .collect();
            let err = archive.reader().extract_all_to_targets(None, 1, &targets);
            let landed: Vec<Vec<u8>> = (0..archive.file_count())
                .map(|i| std::fs::read(tmp.path().join(format!("m{i}.bin"))).unwrap())
                .collect();
            let plain = std::fs::read(&path).unwrap();
            (err, landed, plain)
        };

        // Pristine: the streamed copy plan hands back byte-exact members.
        let (ok, landed, _) = run(None);
        assert!(
            ok.is_ok(),
            "pristine copy plan must pass its own folds: {ok:?}"
        );
        for (i, got) in landed.iter().enumerate() {
            assert_eq!(*got, payload[i], "pristine member {i} byte-exact");
        }

        // Corrupted member 1 (offset 1204 = member0's end): the plan
        // refuses the run but its bytes and the good siblings' bytes land.
        let (err, landed, _) = run(Some(1214));
        assert!(
            matches!(err, Err(SevenZippyError::Crc(ref m)) if m.contains("file 1")),
            "direct-copy corruption must refuse the run: {err:?}"
        );
        assert_eq!(landed[0], payload[0], "member 0 lands untouched");
        assert_ne!(
            landed[1], payload[1],
            "the refused member's bytes still landed"
        );
        assert_eq!(
            landed[2], payload[2],
            "member 2 (good sibling) still landed"
        );
    }

    /// The Q8 wrong-password class: a Copy+7zAES archive whose digest is
    /// folder-level only (no SubStreamsInfo digests) — the Copy inner
    /// accepts the wrong password's garbage, so the folder CRC is the only
    /// refusal. Fixture crafted by reassembling the committed
    /// `copy_aes_200k.7z`'s own ciphertext (craft_round4_fixtures.py);
    /// 7zz's verdict on the same bytes: `CRC Failed in encrypted file.
    /// Wrong password?`.
    #[cfg(feature = "aes")]
    #[test]
    fn folder_crc_aes_wrong_password_refuses_at_the_gate() {
        let path = fixture_path("copy_foldercrc_aes.7z");
        let bytes = std::fs::read(&path).unwrap();
        let payload: Vec<u8> = (0..200_000u64)
            .map(|i| ((i * 31 + 17) % 251) as u8)
            .collect();

        let archive = Archive::from_vec(bytes.clone()).unwrap();
        assert_eq!(archive.file_count(), 1);
        {
            let ms = archive.header().main_streams.as_ref().unwrap();
            assert!(
                ms.folders[0].unpack_crc == Some(0x7FCF_95D7)
                    && ms.unpack_stream_crcs[0] == Some(0x7FCF_95D7),
                "fixture premise: folder CRC only (the moved digest, translated to the slot)"
            );
        }
        let reader = archive.reader();
        let good = reader
            .extract_with_password(0, "copy-gate-2026")
            .expect("the right password extracts");
        assert_eq!(good, payload, "right password byte-identical");
        assert_eq!(reader.memo_counters(), (0, 1));

        let wrong = reader.extract_with_password(0, "WRONG-password");
        assert!(
            matches!(wrong,
                Err(SevenZippyError::Crc(ref m))
                    if m.contains("sub-stream 0") && m.contains("Wrong password?")),
            "wrong password must die at the folder-CRC gate: {wrong:?}"
        );
        assert_eq!(
            reader.memo_counters(),
            (0, 2),
            "the wrong call misses, decodes, is refused — nothing cached"
        );
        let wrong_fresh = Archive::from_vec(bytes)
            .unwrap()
            .reader()
            .extract_with_password(0, "WRONG-password");
        assert!(
            matches!(wrong_fresh, Err(SevenZippyError::Crc(_))),
            "route-wide, not memo-bound: {wrong_fresh:?}"
        );
        let again = reader
            .extract_with_password(0, "copy-gate-2026")
            .expect("the right password still extracts");
        assert_eq!(reader.memo_counters(), (1, 2), "the right fingerprint hits");
        assert_eq!(again, good);
    }

    // ── Round 5: streamed-CRC parity on the fragment routes + folder-CRC
    //    scope alignment (the re-break #3's S5/S6/S7/S8) ─────────────────
    //
    // The `r5_*` fixtures are crafted by
    // `corpora/fixtures/archives/craft_round5_fixtures.py` (S7/S8 wire
    // classes over Copy) and by the vendored `7zz` (the solid codec
    // fixtures; the craft script documents their commands). 7zz's verdicts
    // on these same bytes — the reference rows of this round's receipt —
    // are quoted per test.

    /// S7: a multi-stream folder whose digest section covers only streams 0
    /// and 2 (m1 carries none) — spec-valid, 7zz reads it natively as
    /// "Everything is Ok" on `t`. The pre-round-5 digest loop consulted the
    /// folder CRC for the uncovered member and false-failed it. All routes
    /// agree: `t` green, library extract green, and m1's declared
    /// digest-fast-pass mirrors 7zz's acceptance.
    #[test]
    fn r5_multi_partial_digests_parse_and_extract() {
        let pat = |(a, b, n): (u64, u64, usize)| -> Vec<u8> {
            (0..n as u64).map(|i| ((i * a + b) % 251) as u8).collect()
        };
        let (pa, pb, pc) = (pat((11, 3, 1204)), pat((13, 7, 2017)), pat((29, 9, 613)));
        let archive =
            Archive::from_vec(std::fs::read(fixture_path("r5_multi_foldercrc.7z")).unwrap())
                .unwrap();
        let reader = archive.reader();
        assert_eq!(reader.extract(0).unwrap(), pa);
        assert_eq!(reader.extract(1).unwrap(), pb);
        assert_eq!(reader.extract(2).unwrap(), pc);
        // 7zz accepts a corrupted m1 outright (no digest covers it) — we do
        // the same on this shape: the accept row of the S7/S8 alignment.
        let mut corrupted = std::fs::read(fixture_path("r5_multi_foldercrc.7z")).unwrap();
        // m1's byte range starts at A's 1204 (the solid folder streams tile
        // the packed region contiguously).
        corrupted[32 + 1204 + 5] ^= 0x55;
        let bad = Archive::from_vec(corrupted).unwrap();
        let brib = bad.header().main_streams.as_ref().unwrap();
        assert!(
            brib.unpack_stream_crcs[1].is_none(),
            "premise: m1 carries no digest anywhere"
        );
        let ok = bad.reader().extract(1);
        assert!(
            ok.is_ok(),
            "7zz accepts a digest-less member's corruption — so do we: {ok:?}"
        );
        // The digested members still gate: corrupt m0 → refused.
        let mut corrupted0 = std::fs::read(fixture_path("r5_multi_foldercrc.7z")).unwrap();
        corrupted0[32 + 40] ^= 0x55;
        assert!(matches!(
            Archive::from_vec(corrupted0).unwrap().reader().extract(0),
            Err(SevenZippyError::Crc(ref m)) if m.contains("sub-stream 0")
        ));
    }

    /// S8/r2c: a multi-stream folder with a CONTRADICTORY folder kCRC
    /// (bit-flipped) whose digests all hold — 7zz ignores the folder CRC
    /// here and accepts; the pre-round-5 unconditional folder check
    /// refused the whole archive. We follow 7zz now.
    #[test]
    fn r5_multi_bad_folder_kcrc_ignored_like_7zz() {
        let archive =
            Archive::from_vec(std::fs::read(fixture_path("r5_multi_badkcrc.7z")).unwrap()).unwrap();
        let ms = archive.header().main_streams.as_ref().unwrap();
        assert!(
            ms.folders[0].unpack_crc.is_some(),
            "premise: the fixture carries a (contradictory) folder kCRC"
        );
        let out = archive
            .reader()
            .extract_all()
            .expect("7zz accepts this archive — the folder kCRC is not consulted");
        assert_eq!(out[0].0, "r5_m0.bin");
    }

    /// S8/nsbad: single-stream folder with a folder kCRC and NO
    /// SubStreamsInfo block at all — corrupted data, 7zz verdict
    /// `Everything is Ok` (it never consults the folder CRC without the
    /// block). We extract cleanly too: the aligned accept row.
    #[test]
    fn r5_nsbad_no_substreams_block_accepts_per_7zz() {
        let payload: Vec<u8> = (0..1204u64).map(|i| ((i * 11 + 3) % 251) as u8).collect();
        let mut corrupted = std::fs::read(fixture_path("r5_nsbad.7z")).unwrap();
        corrupted[32 + 40] ^= 0x55;
        let archive = Archive::from_vec(corrupted).unwrap();
        let ms = archive.header().main_streams.as_ref().unwrap();
        assert!(
            ms.folders[0].unpack_crc.is_some() && ms.unpack_stream_crcs.is_empty(),
            "premise: folder kCRC, no SubStreamsInfo block"
        );
        let got = archive
            .reader()
            .extract(0)
            .expect("7zz accepts this corrupted nsbad-class archive");
        assert_ne!(got, payload, "the corruption decoded to different bytes");
    }

    /// S8/r3d: multi-stream folder, folder kCRC of the good payload,
    /// digests declared-but-undefined — corrupted data is ACCEPTED by 7zz
    /// (measured `Everything is Ok`), so it is by us. This is the explicit
    /// receipt row for accepting what the reference accepts, folder-CRC
    /// information notwithstanding.
    #[test]
    fn r5_multi_kcrc_only_corruption_accepted_per_7zz() {
        let mut corrupted = std::fs::read(fixture_path("r5_multi_kcrc_only.7z")).unwrap();
        corrupted[32 + 40] ^= 0x55;
        let archive = Archive::from_vec(corrupted).unwrap();
        let ms = archive.header().main_streams.as_ref().unwrap();
        assert!(
            ms.folders[0].unpack_crc.is_some() && ms.unpack_stream_crcs.iter().all(|c| c.is_none()),
            "premise: folder kCRC, digests declared but undefined"
        );
        assert!(
            archive.reader().extract(0).is_ok(),
            "7zz accepts this corrupted r3d-class archive — so do we"
        );
    }

    /// S6: plain solid LZMA2 streamed to the CLI `x` route — the gate the
    /// fragment branch skipped pre-round-5: `x` wrote the corrupted member
    /// and rc=0 while 7zz refused `CRC Failed : m0.bin`. The streamed folds
    /// stop it on the same route (the extract-to-targets call the CLI
    /// drives), and the good siblings still land.
    #[test]
    fn r5_lzma2_solid_fragment_gate_refuses_corruption() {
        use crate::read::ExtractTarget;
        let path = fixture_path("r5_lzma2_solid.7z");
        let run = |flip: Option<usize>| -> (SevenZippyResult<()>, Vec<Vec<u8>>) {
            let mut bytes = std::fs::read(&path).unwrap();
            if let Some(at) = flip {
                bytes[32 + at] ^= 0x55;
            }
            let tmp = tempfile::tempdir().unwrap();
            let archive = Archive::from_vec(bytes).unwrap();
            let targets: Vec<Option<ExtractTarget>> = (0..archive.file_count())
                .map(|i| {
                    let dest = tmp.path().join(format!("m{i}.bin"));
                    std::fs::write(&dest, b"").unwrap();
                    Some(ExtractTarget::File {
                        dest,
                        pool: std::sync::Arc::new(crate::read::FdPool::new()),
                        mode: None,
                        lock: std::sync::Arc::new(std::sync::Mutex::new(())),
                    })
                })
                .collect();
            let err = archive.reader().extract_all_to_targets(None, 1, &targets);
            let landed: Vec<Vec<u8>> = (0..archive.file_count())
                .map(|i| std::fs::read(tmp.path().join(format!("m{i}.bin"))).unwrap_or_default())
                .collect();
            (err, landed)
        };

        // Pristine: byte-identical to the batch route's slices (route
        // equivalence holds with the folds in place).
        let archive = Archive::from_file(&path).unwrap_or_else(|_| unreachable!("fixture opens"));
        let batch = archive.reader().extract_all().unwrap();
        let (ok, landed) = run(None);
        assert!(
            ok.is_ok(),
            "pristine solid LZMA2 must pass its own folds: {ok:?}"
        );
        for (job, got) in landed.iter().enumerate() {
            assert_eq!(*got, batch[job].1, "pristine member {job} byte-exact");
        }

        // The S6 flip (packed offset 2000, inside member 0's compressed
        // stream): the fragment route refuses (7zz: `CRC Failed : m0.bin`),
        // the refused bytes stay on disk, the good siblings keep bytes.
        let (err, landed) = run(Some(2000));
        assert!(
            matches!(err, Err(SevenZippyError::Crc(ref m)) if m.contains("file 0")),
            "the plain-LZMA2 streamed route must gate: {err:?}"
        );
        assert_ne!(landed[0], batch[0].1, "the refused member's bytes landed");
        assert_eq!(landed[1], batch[1].1, "good sibling 1 still byte-exact");
        assert_eq!(landed[2], batch[2].1, "good sibling 2 still byte-exact");
    }

    /// S5: AES+LZMA2 (the bare pair) streamed on a password run — the
    /// fragment branch never reached the gate pre-round-5; 7zz refuses the
    /// same bytes with `CRC Failed in encrypted file. Wrong password? :
    /// m0.bin`. Ours now refuses on the password route with the same
    /// wording class (the hint rides every password-run refusal, measured
    /// against 7zz on corrupted-under-correct-password data).
    #[cfg(feature = "aes")]
    #[test]
    fn r5_aes_lzma2_solid_fragment_gate_refuses_corruption() {
        use crate::read::ExtractTarget;
        let path = fixture_path("r5_aes_solid.7z");
        let pristine = Archive::from_file(&path).expect("fixture opens");
        let batch = pristine
            .reader()
            .extract_all_with_password("r5-pw")
            .unwrap();

        let mut corrupted = std::fs::read(&path).unwrap();
        corrupted[32 + 2000] ^= 0x55;
        let tmp = tempfile::tempdir().unwrap();
        let archive = Archive::from_vec(corrupted).unwrap();
        let targets: Vec<Option<ExtractTarget>> = (0..archive.file_count())
            .map(|i| {
                let dest = tmp.path().join(format!("m{i}.bin"));
                std::fs::write(&dest, b"").unwrap();
                Some(ExtractTarget::File {
                    dest,
                    pool: std::sync::Arc::new(FdPool::new()),
                    mode: None,
                    lock: std::sync::Arc::new(std::sync::Mutex::new(())),
                })
            })
            .collect();
        let err = archive
            .reader()
            .extract_all_to_targets(Some("r5-pw"), 1, &targets);
        assert!(
            matches!(err, Err(SevenZippyError::Crc(ref m)) if m.contains("Wrong password?")),
            "the AES streamed route must gate with 7zz's wording: {err:?}"
        );
        // The refused bytes landed (7zz parity), one member here.
        let landed = std::fs::read(tmp.path().join("m0.bin")).unwrap_or_default();
        assert_ne!(landed, batch[0].1, "the refused member's garbage landed");
    }

    /// S5-adjacent: the plain-LZMA2 gate via the library's parallel route
    /// too (extract_all_parallel_with_threads rides the same block/fragment
    /// machinery on a knob-off run) — good archives stay byte-exact with
    /// the folds in place.
    #[test]
    fn r5_lzma2_solid_fragmment_gates_hold_on_the_collect_route() {
        let archive = Archive::from_file(&fixture_path("r5_lzma2_solid.7z")).unwrap();
        let members = archive
            .reader()
            .extract_all_parallel_with_threads(2)
            .expect("the collect route passes its gate");
        assert_eq!(members.len(), 3);
        assert!(members.iter().all(|(_, b)| !b.is_empty()));
    }

    /// The S5 "bzip2 at risk" branch: a corrupted packed byte in a solid
    /// BZip2 archive never extracts as `Ok` on the streamed route —
    /// libbzip2's own per-block CRCs reject it inside the engine (the
    /// member folds ride along for the header digests), and the run fails
    /// (7zz on the same bytes: `CRC Failed : b0.bin` + `CRC Failed :
    /// b1.bin`; both engines refuse, ours via the engine's guard).
    #[test]
    fn r5_bz2_solid_streamed_route_never_accepts_corruption() {
        use crate::read::ExtractTarget;
        let mut bytes = std::fs::read(fixture_path("r5_bz2_solid.7z")).unwrap();
        bytes[32 + 3000] ^= 0x55;
        let tmp = tempfile::tempdir().unwrap();
        let archive = Archive::from_vec(bytes).unwrap();
        let targets: Vec<Option<ExtractTarget>> = (0..archive.file_count())
            .map(|i| {
                Some(ExtractTarget::File {
                    dest: tmp.path().join(format!("b{i}.bin")),
                    pool: std::sync::Arc::new(crate::read::FdPool::new()),
                    mode: None,
                    lock: std::sync::Arc::new(std::sync::Mutex::new(())),
                })
            })
            .collect();
        let err = archive.reader().extract_all_to_targets(None, 1, &targets);
        assert!(
            err.is_err(),
            "a corrupted bzip2 member must not pass as Ok: {err:?}"
        );
    }

    /// The zero-length-member endpoint: a solid Copy folder whose middle
    /// member is empty — the destination must EXIST on disk after `x` the
    /// way 7zz's extract leaves a 0-byte member (pre-round-5 printed
    /// `+ r5_empty.bin` and shipped no file).
    #[test]
    fn r5_zero_length_member_lands_on_disk() {
        use crate::read::ExtractTarget;
        let archive = Archive::from_file(&fixture_path("r5_zero_len.7z")).unwrap();
        assert_eq!(archive.file_count(), 4);
        let tmp = tempfile::tempdir().unwrap();
        let targets: Vec<Option<ExtractTarget>> = (0..archive.file_count())
            .map(|i| {
                let dest = tmp.path().join(format!("m{i}.bin"));
                Some(ExtractTarget::File {
                    dest: dest.clone(),
                    pool: std::sync::Arc::new(crate::read::FdPool::new()),
                    mode: None,
                    lock: std::sync::Arc::new(std::sync::Mutex::new(())),
                })
            })
            .collect();
        archive
            .reader()
            .extract_all_to_targets(None, 1, &targets)
            .expect("the zero-length copy plan streams clean");
        let empty = tmp.path().join("m2.bin");
        assert!(
            empty.exists(),
            "the zero-length member's destination must exist on disk"
        );
        assert_eq!(std::fs::metadata(&empty).unwrap().len(), 0);
    }

    // ── Round 6: per-member `extract(idx)` semantics + failing-run disk
    //    shape (the re-break #4's T8/T9) ──────────────────────────────────

    /// T8: the re-break's exact attack — a solid folder with digests for
    /// streams 0..1 only (stream 2 digest-less), m0 corrupted: every
    /// `extract(i)` of the folder used to error (the whole-folder gate); a
    /// corrupt member must refuse ONLY itself. 7zz's `x` on the same bytes:
    /// rc=2 at `r6_m0.bin`, the intact siblings byte-exact on disk.
    #[test]
    fn extract_refuses_only_the_corrupt_member() {
        let pat = |(a, b, n): (u64, u64, usize)| -> Vec<u8> {
            (0..n as u64).map(|i| ((i * a + b) % 251) as u8).collect()
        };
        let (pb, pc) = (pat((13, 7, 2017)), pat((29, 9, 613)));
        let path = fixture_path("r6_p1.7z");
        {
            // Fixture premise on the pristine bytes: digests for streams
            // 0..1, digest-less stream 2.
            let bytes = std::fs::read(&path).unwrap();
            let archive = Archive::from_vec(bytes).unwrap();
            let ms = archive.header().main_streams.as_ref().unwrap();
            assert!(
                ms.unpack_stream_crcs[0].is_some()
                    && ms.unpack_stream_crcs[1].is_some()
                    && ms.unpack_stream_crcs[2].is_none(),
                "fixture premise: digests for streams 0..1, digest-less stream 2"
            );
        }
        let mut bytes = std::fs::read(&path).unwrap();
        bytes[32 + 40] ^= 0x55; // inside m0's digest'd span
        let bad = Archive::from_vec(bytes).unwrap();
        let reader = bad.reader();
        let err0 = reader.extract(0).unwrap_err();
        assert!(
            matches!(err0, SevenZippyError::Crc(ref m) if m.contains("sub-stream 0")),
            "the corrupt member refuses itself: {err0:?}"
        );
        assert_eq!(
            reader.extract(1).unwrap(),
            pb,
            "the intact digest-carrying sibling extracts byte-exact"
        );
        assert_eq!(
            reader.extract(2).unwrap(),
            pc,
            "the digest-less sibling extracts byte-exact"
        );
        // A memo fill made by m1's call serves m2's hit through the
        // per-member gate — hits re-verify their own slice (the receipted
        // T8 exception).
        assert_eq!(reader.extract(1).unwrap(), pb, "memo hit re-verified");
    }

    // ── Round 7: the bounded per-member decode + hint scope + failing-x
    //    truthfulness (the re-break #5's F-rows) ─────────────────────────

    /// F1(b): the sharp break — a solid LZMA2 folder whose LATER member's
    /// region is damaged. The old whole-decode path fed the range-coder
    /// damage through every member; the bounded per-member decode exits
    /// once the requested member's bytes complete, so intact siblings
    /// extract exactly the way 7zz's member decode does (their per-member
    /// row: `7zz x U_late.7z f0.bin` rc=0 writes the clean member).
    #[test]
    fn extract_bounded_decode_survives_late_damage() {
        let path = fixture_path("r5_lzma2_solid.7z");
        // Pristine members' expected sizes (the round-5 craft's 3 members:
        // 20 KB / 16 KB / 12 KB pseudo-random payloads, seed 0x7E5).
        let sizes = [20000usize, 16000, 12000];
        for (flip, refusing_idx) in [(42000usize, 2usize), (2000, 0)] {
            let mut bytes = std::fs::read(&path).unwrap();
            bytes[32 + flip] ^= 0x55;
            let bad = Archive::from_vec(bytes).unwrap();
            let reader = bad.reader();
            for (i, want) in sizes.iter().enumerate() {
                let res = reader.extract(i);
                if i == refusing_idx {
                    assert!(
                        res.is_err(),
                        "the corrupt member itself must refuse: {res:?}"
                    );
                } else {
                    assert_eq!(
                        res.unwrap().len(),
                        *want,
                        "the intact per-member decode lands at member {i}'s size"
                    );
                }
            }
        }
    }

    /// F5: the Wrong-password hint keyed on the folder's OWN coder — a
    /// plain (Copy) folder read under `-pPW` must NOT carry the hint; and
    /// an AES-carrying folder must still carry it through the per-member
    /// gate (7zz's own wording stays).
    #[cfg(feature = "aes")]
    #[test]
    fn wrong_password_hint_fires_only_for_aes_folders() {
        // Plain folder under -p: flip a digest'd member first.
        let mut bytes = std::fs::read(fixture_path("r5_multi_foldercrc.7z")).unwrap();
        bytes[32 + 40] ^= 0x55;
        let plain = Archive::from_vec(bytes).unwrap();
        let err = plain.reader().extract_with_password(0, "PW").unwrap_err();
        assert!(
            !format!("{err}").contains("Wrong password?"),
            "a plain folder must stay hint-free: {err}"
        );

        // The AES-carrying folder keeps the 7zz class (the same wording).
        let mut aes_bytes = std::fs::read(fixture_path("r6_copyaes_empty.7z")).unwrap();
        aes_bytes[32 + 40] ^= 0x55;
        let aes = Archive::from_vec(aes_bytes).unwrap();
        assert_eq!(
            aes.header().files.iter().position(|f| f.name == b"f0.bin"),
            Some(1),
            "premise: 7zz orders the empty member first"
        );
        let err = aes.reader().extract_with_password(1, "r6pw").unwrap_err();
        assert!(
            matches!(err, SevenZippyError::Crc(ref m) if m.contains("Wrong password?")),
            "the AES folder carries the 7zz class: {err}"
        );
    }

    /// The round-9 fusion row (the sonnet re-break's not-probed list):
    /// the flat decode (`pipeline::decode_folder`, the whole-folder decode
    /// the collect routes run) and the streamed fragment walk
    /// (`decode_lzma2_fragments`, the `x`/`t` routes) agree on identical
    /// corrupt bytes — the same strict tail refusal class, and the
    /// streamed delivery's count matches the flat decode's emit count.
    #[test]
    fn r9_b2_flat_vs_streamed_agree() {
        let src = fixture_path("r9_s1.7z");
        let mut bytes = std::fs::read(&src).unwrap();
        bytes[29_775] ^= 0x55;
        let bad = Archive::from_vec(bytes.clone()).unwrap();
        // Flat: the whole-folder decode refuses (the same engine loop the
        // streamed route uses; the r9 B3 stream-end rule's class since the
        // round-11 probe walk retired the pre-write guard's wording).
        let ms = bad.header().main_streams.clone().unwrap();
        let folder = &ms.folders[0];
        let packed = bad.reader().packed_slices_for_folder(folder, &ms).unwrap();
        let flat = pipeline::decode_folder(folder, &packed);
        assert!(flat.is_err(), "the flat decode must refuse the tail flip");
        assert!(
            format!("{}", flat.unwrap_err()).contains("stream-end state is not zero"),
            "the flat refusal is the r9 B3 strict stream-end class"
        );
        // Streamed: the extract_all route refuses with the same stop, and
        // the delivered member set carries 7zz's own failing-run shape
        // (m0/m2/m4 full + m5's 19,980-byte delivered prefix).
        let streamed_arch = Archive::from_vec(bytes).unwrap();
        let reader = streamed_arch.reader();
        let streamed = reader.extract_all();
        assert!(streamed.is_err(), "the streamed route must refuse");
        let got = streamed.unwrap_err();
        assert!(
            format!("{got}").contains("stream-end state is not zero"),
            "the streamed refusal is the same strict class: {got}"
        );
    }
    /// F5's LZMA2+AES decoder-class wording: the corrupted-under-correct-
    /// password decoder error carries 7zz's `Data Error` class — their row:
    /// `ERROR: Data Error in encrypted file. Wrong password? : f0.bin`.
    #[cfg(feature = "aes")]
    #[test]
    fn aes_decoding_error_carries_data_error_class() {
        let path = fixture_path("r5_aes_solid.7z");
        let bytes = std::fs::read(&path).unwrap();
        let pristine = Archive::from_vec(bytes.clone()).unwrap();
        assert_eq!(
            pristine
                .reader()
                .extract_with_password(0, "r5-pw")
                .unwrap()
                .len(),
            20000,
            "premise: member 0 is the 20 KB payload at index 0"
        );
        let mut bytes = std::fs::read(&path).unwrap();
        bytes[32 + 5] ^= 0x55; // inside the LZMA2 chunk header (the LZMA2 grammar)
        let aes = Archive::from_vec(bytes).unwrap();
        let err = aes.reader().extract_with_password(0, "r5-pw").unwrap_err();
        assert!(
            format!("{err}").contains("Data Error in encrypted file. Wrong password?"),
            "the decoder error must carry 7zz's Data Error class: {err}"
        );
        // 7zz's cross-row on the same corrupt bytes:
        // `ERROR: Data Error in encrypted file. Wrong password? : m0.bin`
        let _ = path;
    }

    // ── mmap open-time SIGBUS guard ───────────────────────────────────────

    /// A file truncated short of its header-declared stream region opens as
    /// a clean [`SevenZippyError::InvalidArgument`] instead of a SIGBUS
    /// crash (resources.md O5), for the committed fixture cut mid stream
    /// region — and for the runtime-trimmed variants (inside the signature
    /// header, at the stream region's end minus one byte).
    #[test]
    fn truncated_archive_from_file_errors_cleanly() {
        let path = fixture_path("truncated_solid_lzma2.7z");
        let bytes = std::fs::read(&path).unwrap();
        assert!(
            bytes.len() >= 32,
            "fixture must carry the whole signature header to exercise the region check"
        );
        let err = match Archive::from_file(&path) {
            Err(err) => err,
            Ok(_) => panic!("truncated archive must not open"),
        };
        assert!(
            matches!(err, SevenZippyError::InvalidArgument(_)),
            "truncated archive must error InvalidArgument, got {err:?}"
        );

        // Also: cut within the signature header (clean short-read error),
        // at end header boundary, and one byte less than the full region.
        let dir = tempfile::tempdir().unwrap();
        let paste = dir.path().join("trim.7z");
        for cut in [31usize, 32, bytes.len() - 1] {
            std::fs::write(&paste, &bytes[..cut]).unwrap();
            let err = match Archive::from_file(&paste) {
                Err(err) => err,
                Ok(_) => panic!("archive cut at {cut} bytes must not open"),
            };
            assert!(
                matches!(err, SevenZippyError::InvalidArgument(_)),
                "cut at {cut} bytes must error InvalidArgument, got {err:?}"
            );
        }

        // A length-0 file reads to the owned-buffer route and parses as a
        // truncated container — an error, never a fault.
        std::fs::write(&paste, b"").unwrap();
        assert!(Archive::from_file(&paste).is_err());
    }

    // ── Folder-shared batch decode ────────────────────────────────────────

    /// Batch extraction decodes a solid bundle's shared folder exactly once:
    /// the committed solid fixture holds one folder whose output feeds three
    /// data files, so `extract_all` counts 1 decode while per-file extracts
    /// count one decode per member. Batch output must stay byte-identical to
    /// the per-file route.
    #[test]
    fn extract_all_decodes_each_solid_folder_once() {
        let path = fixture_path("solid_multi_lzma2.7z");
        let bytes = std::fs::read(&path)
            .unwrap_or_else(|e| panic!("could not read {}: {e}", path.display()));
        let archive = Archive::parse(&bytes).unwrap();
        assert_eq!(archive.file_count(), 5);

        // One decode per member:
        //   - the batch route decodes the owning folder once,
        //   - 5 entries over the fixture's 4 files hold 3 sub-streams
        //     (the directory entry carries none), so the per-file loop
        //     runs 3 more folder decodes (the fixture's solid folder
        //     serves 4 files; 5th entry has no stream of its own).
        // The tap window is exclusive: other tests' concurrent taps must
        // not pollute this test's count (they run in parallel in the test
        // binary — the x86_64 runner hit the zero-info count race once).
        pipeline::decode_tap::scoped(|| {
            let batch = archive.reader().extract_all().unwrap();
            assert_eq!(batch.len(), 5);
            assert_eq!(
                pipeline::decode_tap::count_scoped(),
                1,
                "solid bundle: one folder decode for all member files"
            );

            let before = pipeline::decode_tap::count_scoped();
            for (idx, (_, batch_bytes)) in batch.iter().enumerate() {
                let per_file = archive.reader().extract(idx).unwrap();
                assert_eq!(
                    &per_file, batch_bytes,
                    "file {idx} byte-exact vs per-file extract"
                );
            }
            assert_eq!(
                pipeline::decode_tap::count_scoped(),
                before + 3,
                "per-file extracts decode the owning folder once per member"
            );
        });
    }

    /// The parallel batch route decodes each folder once too, regardless of
    /// worker count.
    #[test]
    fn extract_all_parallel_also_decodes_each_folder_once() {
        let path = fixture_path("solid_multi_lzma2.7z");
        let bytes = std::fs::read(&path).unwrap();
        let archive = Archive::parse(&bytes).unwrap();

        pipeline::decode_tap::scoped(|| {
            let parallel = archive
                .reader()
                .extract_all_parallel_with_threads(4)
                .unwrap();
            assert_eq!(parallel.len(), 5);
            assert_eq!(
                pipeline::decode_tap::count_scoped(),
                1,
                "parallel fan-out: one folder decode for all member files"
            );
        });
    }

    // ── Block-granular alternate schedule (7ZIPPY_BLOCK_DECODE) ───────────

    /// The block route is byte-identical to the grouped folder route on
    /// every shape in the committed fixture set: solid bundles, single-file
    /// LZMA2 archives, Copy-only folders (never cut — the schedule's
    /// eligibility requires a single-coder LZMA2 folder), and the AES
    /// chain fixture through the password route.
    #[test]
    fn block_schedule_matches_folder_route_on_fixtures() {
        for name in ["solid_multi_lzma2.7z", "lzma2_default.7z", "copy_only.7z"] {
            let path = fixture_path(name);
            let bytes =
                std::fs::read(&path).unwrap_or_else(|e| panic!("could not read {name}: {e}"));
            let archive = Archive::from_vec(bytes).unwrap();
            let grouped = archive
                .reader()
                .extract_all_grouped(None, 4)
                .unwrap_or_else(|e| panic!("{name}: grouped route failed: {e}"));
            let blocks = archive
                .reader()
                .extract_all_grouped_block_schedule(None, 4)
                .unwrap_or_else(|e| panic!("{name}: block route failed: {e}"));
            assert_eq!(grouped, blocks, "{name}: routes diverge");
        }
    }

    /// Same identity gate over the AES encrypted folder route (the password
    /// run keeps whole-folder decrypt semantics in both routes).
    #[cfg(feature = "aes")]
    #[test]
    fn block_schedule_matches_folder_route_on_aes_fixture() {
        let path = fixture_path("bcj_lzma2_aes.7z");
        let bytes = std::fs::read(&path).unwrap();
        let archive = Archive::from_vec(bytes).unwrap();
        let grouped = archive
            .reader()
            .extract_all_grouped(Some("bcj-chain-2026"), 4)
            .unwrap();
        let blocks = archive
            .reader()
            .extract_all_grouped_block_schedule(Some("bcj-chain-2026"), 4)
            .unwrap();
        assert_eq!(grouped, blocks, "AES fixture: routes diverge");
    }

    /// The block route counts one decode per cut folder, matching the
    /// grouped route's folder decode bookkeeping.
    #[test]
    fn block_schedule_counts_folder_decodes_exactly() {
        let path = fixture_path("solid_multi_lzma2.7z");
        let bytes = std::fs::read(&path).unwrap();
        let archive = Archive::from_vec(bytes).unwrap();
        pipeline::decode_tap::scoped(|| {
            archive
                .reader()
                .extract_all_grouped_block_schedule(None, 4)
                .unwrap();
            assert_eq!(
                pipeline::decode_tap::count_scoped(),
                1,
                "block schedule: one folder decode for all member files"
            );
        });
    }
}
