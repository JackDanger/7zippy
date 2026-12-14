//! AES-256-CBC folder decode/encode support.
//!
//! In 7z the AES coder is the folder's **outer** stage: its input is the
//! folder's packed stream, and its decrypted output feeds the folder's
//! remaining coder graph through a bond. What holds that inner graph decides
//! the decode route:
//!
//! - The 7zz default at `-mx<5` (and 7zippy's own writer) emits the bare
//!   2-coder pair — [`decode_aes_folder`]:
//!
//! ```text
//! Coders (in order):
//!   [0] AES   (1 in, 1 out)  — decrypts the packed stream
//!   [1] LZMA2 (1 in, 1 out)  — decompresses the decrypted stream
//!
//! Bond:
//!   Bond { in_index: 1, out_index: 0 }
//!     → AES output (stream index 0) feeds LZMA2's input (stream index 1)
//!
//! Packed stream:
//!   packed[0] → AES input
//!             → AES decrypts → LZMA2 input
//!                            → LZMA2 decompresses → final output
//! ```
//!
//! - At `-mx≥5` 7zz auto-inserts a filter before the compressor (the BCJ
//!   x86 filter on winexe-like members), so the AES folder wraps a *chain*:
//!   `7zz a -t7z -m0=lzma2 -md=1m -mx=5 -p…` on an x86 PE emits coders
//!   `[AES, LZMA2, BCJ-x86]` with bonds `{(1,0),(2,1)}` and one packed
//!   stream. The parser already models that shape; the folder decodes
//!   through the generic `decode_chain` bond-graph walk with the AES coder
//!   swapped in as a password-carrying decrypt stage
//!   (the `AesDecryptCoder` stage) — the decryption output is one of the folder's
//!   input streams for the inner coder graph, exactly as without AES, and
//!   after decrypt the post-AES chain decodes like any unencrypted chain.
//!
//! ## Password API
//!
//! AES decryption requires a user-supplied password. The password is passed
//! separately from the packed data and is not stored in the archive.

use crate::container::{Coder as CoderMeta, MethodId};
use crate::error::{SevenZippyError, SevenZippyResult};
#[cfg(all(feature = "aes", feature = "lzma2"))]
use crate::pipeline::lzma2::Lzma2Coder;

/// Memoized KDF for the AES folder stages (both decode routes and the
/// encoder). `lockzippy::decrypt::derive_key` costs `2^num_cycles_power`
/// SHA-256 record rounds (~16 ms at the format's default power 19), and
/// 7-Cipher archives write one AES folder per file — a 2000-folder archive
/// paid the full KDF 2000 times (6.36 s vs 7zz's 0.70 s, which amortizes the
/// key across folders). The derivation is deterministic per
/// (password, salt, cycles), so the key bytes are bit-identical however they
/// are memoized. Hygiene (the round-2 audit's notes): the cache is keyed by
/// a SHA-256 digest of the password — the plaintext is never retained — and
/// bounded to 16 entries (clear-plus-replace past that); the lock is held
/// only for lookups and inserts, never across the ~16 ms KDF itself, so a
/// cache miss on one thread never serializes another.
#[cfg(feature = "aes")]
type KdfCache = std::sync::Mutex<std::collections::HashMap<(u8, Vec<u8>, [u8; 32]), [u8; 32]>>;

#[cfg(feature = "aes")]
const KDF_CACHE_CAP: usize = 16;

#[cfg(feature = "aes")]
fn cached_derive_key(password: &str, salt: &[u8], num_cycles_power: u8) -> [u8; 32] {
    use std::sync::{Mutex, OnceLock};
    // The key slot: SHA-256 over the password (same digest family the KDF
    // itself runs; the digest never decodes back to the password).
    let password_key: [u8; 32] = {
        use sha2::{Digest as _, Sha256};
        let mut hasher = Sha256::new();
        hasher.update(salt);
        hasher.update(password.as_bytes());
        hasher.finalize().into()
    };
    static CACHE: OnceLock<KdfCache> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(std::collections::HashMap::new()));
    let cache_key = (num_cycles_power, salt.to_vec(), password_key);
    // Lookup (short lock).
    if let Some(key) = {
        let map = cache.lock().expect("kdf cache poisoned");
        map.get(&cache_key).copied()
    } {
        return key;
    }
    // Miss: the ~16 ms KDF runs OUTSIDE the cache lock (another thread's
    // lookup proceeds; two racers for one slot re-run and both insert the
    // identical bytes — the derivation is deterministic).
    let key = lockzippy::decrypt::derive_key(password, salt, num_cycles_power);
    let mut map = cache.lock().expect("kdf cache poisoned");
    if map.len() >= KDF_CACHE_CAP {
        map.clear();
    }
    map.insert(cache_key, key);
    key
}

/// 16 bytes of OS entropy for the folder IV (`lockzippy::encrypt::random_iv`
/// is private; this is the same `getrandom` call it makes).
#[cfg(feature = "aes")]
fn random_iv_16() -> SevenZippyResult<[u8; 16]> {
    let mut iv = [0u8; 16];
    getrandom::getrandom(&mut iv).map_err(|e| {
        SevenZippyError::Io(std::io::Error::other(format!(
            "failed to generate random IV: {e}"
        )))
    })?;
    Ok(iv)
}

/// Is this folder coder the AES-256 + SHA-256 coder (`[0x06,0xF1,0x07,0x01]`)?
#[cfg(feature = "aes")]
pub(crate) fn is_aes_coder(coder: &CoderMeta) -> bool {
    coder.method_id == MethodId(vec![0x06, 0xF1, 0x07, 0x01])
}

/// Is this a canonical AES+LZMA2 folder?
///
/// Returns `true` if the folder has:
/// - Exactly 2 coders: AES (`[0x06,0xF1,0x07,0x01]`) then LZMA2 (`[0x21]`)
/// - Exactly 1 bond: in_index=1, out_index=0
/// - Exactly 1 packed stream index
pub fn is_aes_lzma2_folder(folder: &crate::container::Folder) -> bool {
    let lzma2_id = MethodId(vec![0x21]);
    folder.coders.len() == 2
        && folder.bonds.len() == 1
        && folder.packed_stream_indices.len() == 1
        && is_aes_coder(&folder.coders[0])
        && folder.coders[1].method_id == lzma2_id
}

/// Is this any folder encrypted with AES (regardless of the inner coder)?
///
/// Returns `true` if the first coder's method ID is `[0x06,0xF1,0x07,0x01]`.
/// Used by `decode_folder` (reject without password) and
/// `decode_folder_with_password` (route into the generic chain walk with the
/// decrypt stage) to recognize encrypted folders.
pub fn has_aes_coder(folder: &crate::container::Folder) -> bool {
    folder.coders.first().is_some_and(is_aes_coder)
}

/// The AES stage as a [`Coder`] for the generic chain walk: takes the packed
/// (encrypted) bytes, decrypts them, and trims to the header-declared output
/// size. AES-CBC ciphertext is zero-padded out to the 16-byte block; the
/// folder header records the true stream length (both 7zz and our own writer
/// put the pre-encryption size in that stream's unpack size), so the trim
/// restores the exact stream the inner coders expect.
#[cfg(feature = "aes")]
pub(crate) struct AesDecryptCoder {
    props: Vec<u8>,
    method_id: Vec<u8>,
    password: String,
}

#[cfg(feature = "aes")]
impl AesDecryptCoder {
    /// Build the decrypt stage for one folder coder: its properties blob
    /// (NumCyclesPower + IV) and the archive password.
    pub(crate) fn new(coder_meta: &CoderMeta, password: &str) -> Self {
        Self {
            props: coder_meta.properties.clone(),
            method_id: coder_meta.method_id.0.clone(),
            password: password.to_string(),
        }
    }
}

/// The props the round-20 default-key fallback derives when the blob cannot
/// parse at all (absent/zero-length — the band lets it through as the
/// password-flow class): zero cycles, no salt, a zero IV. This is how 7zz
/// reads an unpresentable record (`7zAes.cpp` zero-initialises `AesProps`
/// before the record read), so the decode derives a wrong-but-wellformed key
/// and the verdict rides the wrong-password face instead of a props error.
#[cfg(feature = "aes")]
fn default_aes_props() -> lockzippy::decrypt::AesProperties {
    lockzippy::decrypt::AesProperties {
        num_cycles_power: 0,
        salt: Vec::new(),
        iv: [0u8; 16],
    }
}

/// The decode-side props gate: parse-or-default per the round-20 face, then
/// the cycles band in 7zz's class. The band law (round-22, the a2 grid vs
/// both builds): cycles 25..0x3e = Unsupported on both builds (the parse
/// succeeds on those shapes, so the refusal must NOT ride the default
/// fallback); cycles == 0x3f is 7zz's parse-order exception — its no-KDF
/// mode rides the decrypt face on both builds (the flagged 0x3f rows land
/// the wrong-password class), so the zero-iteration key derives the same
/// class without running an unreachable 2^63 KDF (the L3-DoS band keeps
/// its rows). The unpresentable-record face stays the round-20 default-key
/// flow (the wrong-password verdict, never "invalid AES properties
/// length").
#[cfg(feature = "aes")]
fn decode_aes_props(
    coder: &AesDecryptCoder,
) -> SevenZippyResult<lockzippy::decrypt::AesProperties> {
    let mut aes_props = lockzippy::decrypt::AesProperties::parse(&coder.props)
        .unwrap_or_else(|_| default_aes_props());
    let cycles = aes_props.num_cycles_power;
    if cycles > 24 && cycles != 0x3f {
        return Err(SevenZippyError::unsupported_method(coder.method_id.clone()));
    }
    if cycles == 0x3f {
        // The no-KDF mode: the key law beyond the 2^24 band is an upstream
        // question — both builds measured on the wrong-flow class — so the
        // zero-iteration derivation keeps the decrypt face without the
        // DoS rounds.
        aes_props.num_cycles_power = 0;
    }
    Ok(aes_props)
}

#[cfg(feature = "aes")]
impl crate::pipeline::Coder for AesDecryptCoder {
    fn decode(&self, packed: &[u8], unpacked_size: u64) -> SevenZippyResult<Vec<u8>> {
        // The KDF cycle band: the 7z format's supported shape is
        // `num_cycles_power <= 24` (7-Zip's `k_NumCyclesPower_Supported_MAX`,
        // `7zAes.cpp:278` — `E_NOTIMPL` beyond it). Without this guard a
        // crafted props blob with out-of-band cycles runs lockzippy's KDF
        // for 2^cycles rounds —(hours of pure CPU per decode; finding L3 in
        // study/adversarial-gates.md, quarantined artifact + the layer8 row
        // pin the rejection). The refusal carries 7zz's Unsupported class
        // (the round-20 sweep: 7zz classes >24 cycles Unsupported both
        // builds).
        let aes_props = decode_aes_props(self)?;
        let key = cached_derive_key(&self.password, &aes_props.salt, aes_props.num_cycles_power);
        let mut decrypted = lockzippy::decrypt::decrypt_aes256_cbc(packed, &key, &aes_props.iv)
            .map_err(|e| SevenZippyError::Coder(Box::new(e)))?;
        let declared = unpacked_size as usize;
        if decrypted.len() < declared {
            return Err(SevenZippyError::invalid_header(format!(
                "AES stream decrypts to {} bytes, header declares {unpacked_size}",
                decrypted.len()
            )));
        }
        // Everything past the declared length is the CBC block padding.
        decrypted.truncate(declared);
        Ok(decrypted)
    }

    fn decode_owned(&self, packed: Vec<u8>, unpacked_size: u64) -> SevenZippyResult<Vec<u8>> {
        // The cached-KDF + in-place decrypt route: the caller owns the
        // ciphertext buffer (the bond-graph walk hands the sole-consumer
        // stream over), so the decrypt lands in it directly — no fresh
        // output allocation, no per-folder KDF. Byte-identical to
        // [`Coder::decode`]: the same key bytes, the same CBC treatment, the
        // same declared-size truncation. Ordering matters: the KDF-band
        // rejection (the DoS gate) fires before any shape checks, exactly as
        // in [`Coder::decode`].
        let aes_props = decode_aes_props(self)?;
        let mut buf = packed;
        if !buf.len().is_multiple_of(16) {
            return Err(SevenZippyError::truncated(format!(
                "AES ciphertext length {} is not a CBC block multiple",
                buf.len()
            )));
        }
        let key = cached_derive_key(&self.password, &aes_props.salt, aes_props.num_cycles_power);
        lockzippy::decrypt::decrypt_aes256_cbc_in_place(&mut buf, &key, &aes_props.iv)
            .map_err(|e| SevenZippyError::Coder(Box::new(e)))?;
        let declared = unpacked_size as usize;
        if buf.len() < declared {
            return Err(SevenZippyError::invalid_header(format!(
                "AES stream decrypts to {} bytes, header declares {unpacked_size}",
                buf.len()
            )));
        }
        buf.truncate(declared);
        Ok(buf)
    }

    fn encode(&self, _unpacked: &[u8]) -> SevenZippyResult<Vec<u8>> {
        Err(SevenZippyError::not_yet_implemented(
            "AES decode stage (encryption rides encode_aes_folder)",
        ))
    }

    fn method_id(&self) -> MethodId {
        MethodId::aes_sha256()
    }

    fn properties(&self) -> Vec<u8> {
        self.props.clone()
    }
}

/// Result of encoding an AES+LZMA2 folder.
///
/// The caller stores `ciphertext` as the single packed stream and uses
/// `aes_props` for the AES coder's properties entry in the 7z container.
#[cfg(feature = "aes")]
pub struct AesFolderEncodeResult {
    /// The LZMA2-compressed then AES-256-CBC-encrypted bytes.
    pub ciphertext: Vec<u8>,
    /// AES codec properties (18 bytes: NumCyclesPower, ivSize byte, 16-byte IV).
    pub aes_props: Vec<u8>,
    /// LZMA2 codec properties (1-byte props byte).
    pub lzma2_props: Vec<u8>,
    /// Uncompressed size (before LZMA2 compression).
    pub unpacked_size: u64,
    /// LZMA2-compressed size (before AES encryption, before zero-padding).
    pub lzma2_compressed_size: u64,
}

/// Encode plaintext as an AES+LZMA2 folder (compress with LZMA2, then encrypt with AES).
///
/// # Arguments
///
/// - `plaintext`: the uncompressed file bytes
/// - `password`: the archive password (UTF-8)
///
/// # Returns
///
/// An [`AesFolderEncodeResult`] containing the ciphertext and properties needed
/// to write the 7z folder header. The folder topology is:
///
/// ```text
/// Coders: [AES, LZMA2]   Bond: AES-output → LZMA2-input
///   Bond { in_index: 1, out_index: 0 }: coder 1 (LZMA2) reads its input
///   from coder 0 (AES) output — decryption happens first, then
///   decompression on the plaintext.
/// Packed stream: ciphertext
/// ```
///
/// # Errors
///
/// - `NotYetImplemented` if the `lzma2` feature is not enabled
/// - Propagates LZMA2 compression errors and lockzippy encrypt errors
#[cfg(feature = "aes")]
pub fn encode_aes_folder(
    plaintext: &[u8],
    password: &str,
) -> crate::error::SevenZippyResult<AesFolderEncodeResult> {
    #[cfg(not(feature = "lzma2"))]
    {
        let _ = (plaintext, password);
        return Err(crate::error::SevenZippyError::not_yet_implemented(
            "AES+LZMA2 encoding requires the lzma2 feature",
        ));
    }

    #[cfg(feature = "lzma2")]
    encode_aes_folder_with_coder(plaintext, password, &Lzma2Coder::default())
}

/// `encode_aes_folder` with an explicit LZMA2 coder dict (the CLI's
/// `-p` + `-mlzma2:<dict>` shape; the census's AES lane). Same
/// LZMA2-then-AES pipeline and folder topology, one caller-chosen dict.
#[cfg(feature = "aes")]
pub fn encode_aes_folder_with_coder(
    plaintext: &[u8],
    password: &str,
    lzma2: &Lzma2Coder,
) -> crate::error::SevenZippyResult<AesFolderEncodeResult> {
    #[cfg(not(feature = "lzma2"))]
    {
        let _ = (plaintext, password);
        return Err(crate::error::SevenZippyError::not_yet_implemented(
            "AES+LZMA2 encoding requires the lzma2 feature",
        ));
    }

    #[cfg(feature = "lzma2")]
    {
        use crate::pipeline::Coder;

        // Step 1: LZMA2 compress.
        let mut compressed = lzma2.encode(plaintext)?;
        let lzma2_props = lzma2.properties();
        let lzma2_compressed_size = compressed.len() as u64;

        // Step 2: AES-256-CBC encrypt (random IV; NumCyclesPower = 19, the
        // 7z format default lockzippy's encode ships) — on the folded hot
        // path: the LZMA2 output buffer is owned here, `encrypt_padded_in_place`
        // zero-pads the tail and encrypts in place, so the route allocates no
        // second stream and runs the near-cycle-bound OpenSSL-shape loop
        // (study/confidence-audit-lockzippy.md grid3: 1.406–1.415 GB/s vs the
        // shipped Vec path's 0.956–0.975). Ciphertext bytes are bit-identical
        // to the shipped API for the same (key, iv) — the lockzippy hot tests
        // pin it (NIST F.2.5 + odd lengths); the props blob here replicates
        // `lockzippy::encrypt`'s `build_props` byte-for-byte.
        const AES_NUM_CYCLES_POWER_DEFAULT: u8 = 19; // lockzippy::encrypt's shipper default
        let iv = random_iv_16()?;
        let key = cached_derive_key(password, &[], AES_NUM_CYCLES_POWER_DEFAULT);
        // Zero-pad the tail to the CBC block edge first (`encrypt_7z`'s
        // shipped encrypt_aes256_cbc pads with zeros — the 7z convention);
        // then encrypt the whole padded buffer in place.
        let compressed_len = compressed.len();
        let padded_len = compressed_len.div_ceil(16) * 16;
        compressed.resize(padded_len, 0);
        let mut ciphertext = compressed;
        lockzippy::encrypt::encrypt_aes256_cbc_in_place_hot(
            &mut ciphertext,
            compressed_len,
            &key,
            &iv,
        )
        .map_err(|e| crate::error::SevenZippyError::Coder(Box::new(e)))?;
        let mut aes_props = Vec::with_capacity(2 + iv.len());
        aes_props.push(AES_NUM_CYCLES_POWER_DEFAULT | 0x40); // has_iv=1, has_salt=0
        aes_props.push(0x0F); // ivSize = 0x0F + 1 = 16
        aes_props.extend_from_slice(&iv);

        Ok(AesFolderEncodeResult {
            ciphertext,
            aes_props,
            lzma2_props,
            unpacked_size: plaintext.len() as u64,
            lzma2_compressed_size,
        })
    }
}

/// Decode the canonical AES+LZMA2 folder from a single packed stream byte slice.
///
/// This is the bare 2-coder pair route (`-mx<5` 7zz default, our own
/// writer): decrypt the packed stream, then LZMA2-decompress it directly.
/// AES folders whose inner coder graph is a *chain* (7zz's `-mx≥5`
/// auto-filter on winexe-like members, e.g. BCJ→LZMA2 under AES) decode via
/// `pipeline::decode_folder_with_password`, which substitutes the
/// `AesDecryptCoder` stage into the generic bond-graph walk instead of
/// coming here.
///
/// # Arguments
///
/// - `folder`: the folder metadata (coders + bonds + unpack_sizes)
/// - `packed`: the single packed (encrypted) byte stream
/// - `password`: the archive password (UTF-8)
///
/// # Errors
///
/// - `NotYetImplemented` if the folder is not the AES+LZMA2 topology
/// - `InvalidArgument` if the password is empty and the archive is encrypted
/// - Propagates decrypt errors from lockzippy and decompress errors from lazippier
#[cfg(feature = "aes")]
pub fn decode_aes_folder(
    folder: &crate::container::Folder,
    packed: &[u8],
    password: &str,
) -> SevenZippyResult<Vec<u8>> {
    if !is_aes_lzma2_folder(folder) {
        return Err(SevenZippyError::not_yet_implemented(
            "AES folder with non-LZMA2 inner coder",
        ));
    }

    // Step 1: AES-256-CBC decrypt (cached KDF — see `cached_derive_key`).
    // folder.coders[0] = AES; its properties contain NumCyclesPower + IV.
    let aes_coder = &folder.coders[0];
    let aes_props = lockzippy::decrypt::AesProperties::parse(&aes_coder.properties)
        .map_err(|e| SevenZippyError::Coder(Box::new(e)))?;
    if aes_props.num_cycles_power > 24 {
        return Err(SevenZippyError::invalid_argument(format!(
            "AES props num_cycles_power {} beyond the supported band (<= 24; 7zz rejects E_NOTIMPL)",
            aes_props.num_cycles_power
        )));
    }
    let key = cached_derive_key(password, &aes_props.salt, aes_props.num_cycles_power);
    let decrypted = lockzippy::decrypt::decrypt_aes256_cbc(packed, &key, &aes_props.iv)
        .map_err(|e| SevenZippyError::Coder(Box::new(e)))?;

    // Step 2: LZMA2 decompress.
    // folder.coders[1] = LZMA2; its properties contain the props byte.
    // unpack_sizes[1] is the LZMA2 output size (= final uncompressed size).
    let lzma2_coder = &folder.coders[1];
    let unpack_size = folder.unpack_sizes.last().copied().unwrap_or(0);

    use crate::pipeline::lzma2::Lzma2Coder;
    use crate::pipeline::Coder;
    let lzma2 = Lzma2Coder::with_props(lzma2_coder.properties.clone())?;
    lzma2.decode(&decrypted, unpack_size)
}

// ── Unit tests ────────────────────────────────────────────────────────────────

#[cfg(all(test, feature = "aes", feature = "lzma2"))]
mod tests {
    use super::*;
    use crate::container::{Bond, Coder as CoderMeta, Folder, MethodId};

    /// Build a fake AES+LZMA2 folder metadata from encode results for decode testing.
    fn folder_from_encode(result: &AesFolderEncodeResult) -> Folder {
        Folder {
            coders: vec![
                // AES coder (index 0: outer, reads packed stream)
                CoderMeta {
                    method_id: MethodId(vec![0x06, 0xF1, 0x07, 0x01]),
                    num_in_streams: 1,
                    num_out_streams: 1,
                    properties: result.aes_props.clone(),
                },
                // LZMA2 coder (index 1: inner, reads AES output)
                CoderMeta {
                    method_id: MethodId(vec![0x21]),
                    num_in_streams: 1,
                    num_out_streams: 1,
                    properties: result.lzma2_props.clone(),
                },
            ],
            bonds: vec![Bond {
                // AES output (stream index 0) feeds LZMA2 input (stream index 1)
                in_index: 1,
                out_index: 0,
            }],
            packed_stream_indices: vec![0],
            unpack_sizes: vec![result.lzma2_compressed_size, result.unpacked_size],
            unpack_crc: None,
        }
    }

    #[test]
    fn encode_then_decode_round_trip() {
        let plaintext = b"Hello, AES+LZMA2 round-trip test in 7zippy!".repeat(10);
        let password = "test1234";

        let encoded = encode_aes_folder(&plaintext, password).expect("encode_aes_folder failed");
        let folder = folder_from_encode(&encoded);
        let decoded =
            decode_aes_folder(&folder, &encoded.ciphertext, password).expect("decode failed");

        assert_eq!(decoded, plaintext, "encode+decode round-trip mismatch");
    }

    #[test]
    fn wrong_password_fails_or_produces_garbage() {
        let plaintext = b"secret data for encryption";
        let encoded = encode_aes_folder(plaintext, "correct").expect("encode failed");
        let folder = folder_from_encode(&encoded);
        // With wrong password, decode either errors (LZMA2 rejects garbage)
        // or produces wrong output — garbage that the archive layer's
        // decode-complete CRC gate (read.rs `verify_substream_crcs`, 7zz's
        // "CRC Failed in encrypted file. Wrong password?" class) refuses, so
        // it never reaches an `Ok` at the API surface.
        let result = decode_aes_folder(&folder, &encoded.ciphertext, "wrong");
        match result {
            Err(_) => {} // Expected: LZMA2 rejects garbage
            Ok(decrypted) => {
                assert_ne!(
                    decrypted, plaintext,
                    "wrong password must not decrypt correctly"
                );
            }
        }
    }
}
