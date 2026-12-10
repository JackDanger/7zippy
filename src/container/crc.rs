//! CRC-32 helpers used for 7z header validation.

/// Compute the CRC-32 of `bytes` using the standard IEEE polynomial (same as
/// `crc32fast`).
pub(crate) fn crc32(bytes: &[u8]) -> u32 {
    let mut h = crc32fast::Hasher::new();
    h.update(bytes);
    h.finalize()
}

/// Combine two CRC-32s computed over disjoint consecutive byte spans:
/// `crc32_combine(crc_a, crc_b, len_b) == crc32(a ++ b)` for any `a` followed
/// by `b` of `len_b` bytes.
///
/// This is the zlib `crc32_combine` algebra (GF(2) matrix exponentiation by
/// squaring over the CRC-32 polynomial). Block-granular decode workers
/// produce a member's bytes as out-of-order output-disjoint fragments, so
/// the `t` route verifies against the header CRC by folding fragment CRCs
/// instead of holding every member's bytes to hash them whole.
pub(crate) fn crc32_combine(crc_a: u32, crc_b: u32, len_b: u64) -> u32 {
    if len_b == 0 {
        return crc_a;
    }
    let bit = {
        let mut m = [0u32; 32];
        m[0] = 0xEDB8_8320; // the CRC-32 polynomial
        let mut row: u32 = 1;
        for slot in m.iter_mut().skip(1) {
            *slot = row;
            row <<= 1;
        }
        m
    };

    // square up to the one-zero-byte operator: 1 → 2 → 4 → 8 bits
    let mut cur = gf2_square(&gf2_square(&bit)); // four bits
    cur = gf2_square(&cur); // eight bits — one zero byte

    let mut crc = crc_a;
    let mut len = len_b;
    loop {
        if len & 1 == 1 {
            crc = gf2_times(&cur, crc);
        }
        len >>= 1;
        if len == 0 {
            break;
        }
        cur = gf2_square(&cur); // two bytes, four, … per length bit
    }
    crc ^ crc_b
}

/// GF(2) matrix-vector step (zlib `gf2_matrix_times` on a 32×32 bit matrix).
fn gf2_times(mat: &[u32; 32], vec: u32) -> u32 {
    let mut sum = 0u32;
    for (n, v) in mat.iter().enumerate() {
        if (vec >> n) & 1 == 1 {
            sum ^= *v;
        }
    }
    sum
}

/// GF(2) matrix squaring (zlib `gf2_matrix_square`); returns the squared
/// operator so power sequences read left-to-right.
fn gf2_square(mat: &[u32; 32]) -> [u32; 32] {
    let mut square = [0u32; 32];
    for n in 0..32 {
        square[n] = gf2_times(mat, mat[n]);
    }
    square
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_vector() {
        // CRC32 of empty is 0x00000000
        assert_eq!(crc32(b""), 0x0000_0000);
        // CRC32 of b"123456789" is the well-known check value
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }

    /// The combine algebra must equal the whole-span CRC at every split
    /// point: fold fragment CRCs left-to-right over disjoint consecutive
    /// spans and compare against `crc32` of the joined bytes.
    #[test]
    fn combine_matches_whole_at_every_split() {
        let buf: Vec<u8> = (0..4096u32).map(|i| ((i * 37 + 11) % 251) as u8).collect();
        let whole = crc32(&buf);
        for k in [0usize, 1, 2, 3, 7, 15, 63, 100, 511, 2048, 4095, 4096] {
            let (a, b) = buf.split_at(k);
            assert_eq!(
                crc32_combine(crc32(a), crc32(b), b.len() as u64),
                whole,
                "split at {k}"
            );
        }
        // degenerate: an empty right fragment keeps the left value
        assert_eq!(crc32_combine(whole, crc32(&[]), 0), whole);
        // an empty left fragment with crc=0 over any len is the right value
        let crc_b = crc32(&buf[..100]);
        assert_eq!(crc32_combine(crc32(&[]), crc_b, 100), crc_b);
    }

    /// Many fragments (the block fan-out's real shape) fold associatively
    /// regardless of a fixed fragment size.
    #[test]
    fn combine_folds_many_fragments() {
        let buf: Vec<u8> = (0..16_384u32).map(|i| ((i * 13 + 5) % 241) as u8).collect();
        let whole = crc32(&buf);
        for frag in [1usize, 3, 64, 1000, 17_000] {
            let mut folded = crc32(&[]);
            let mut pos = 0;
            while pos < buf.len() {
                let end = (pos + frag).min(buf.len());
                let piece = crc32(&buf[pos..end]);
                folded = crc32_combine(folded, piece, (end - pos) as u64);
                pos = end;
            }
            assert_eq!(folded, whole, "frag {frag}");
        }
        // a single fragment is the identity fold
        let mut folded = crc32(&[]);
        for (start, piece_len) in [(0usize, 100usize), (100, buf.len() - 100)] {
            let piece = crc32(&buf[start..start + piece_len]);
            folded = crc32_combine(folded, piece, piece_len as u64);
        }
        assert_eq!(folded, whole);
    }
}
