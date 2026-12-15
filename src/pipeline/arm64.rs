//! AA64 (ARM64) BCJ filter — a literal safe-Rust port of 7-Zip's
//! `C/Bra.c` `BranchConv_ARM64` (Igor Pavlov, public domain, 2024-01-20),
//! the converter behind the short 7z method ID `[0x0A]`.
//!
//! The converter rewrites PC-dependent instructions into absolute form so
//! repeating branch targets compress better. Two classes carry the
//! conversion:
//!
//! - `BL` (imm26): `(v - 0x94000000) & 0xFC000000 == 0` — the four top
//!   bytes 0x94..0x97. The 32-bit `B` (0x14..0x17) is deliberately NOT
//!   covered: the 2024 converter tests only the BL spread, and the encoded
//!   word re-flags to 0x94 — decode restores BL rows bit-exact and leaves
//!   untouched `B` words untouched (both 7zz builds' bytes match these
//!   masks row-for-row — measured with the round-24 arm64 probes).
//! - `ADRP` (imm21): `v - 0x90000000` with `(v & 0x9F000000) == 0` — the
//!   top bytes 0x90/0xB0/0xD0/0xF0 (the immlo bit spread of the
//!   `1xx10000` opcode field).
//!
//! Words are scanned as 4-byte little-endian words aligned to the stream
//! start; a trailing partial word (len % 4) is copied verbatim. The
//! transform is self-inverse: `decode(encode(x)) == x` for any `pc`.
//!
//! The starting program counter comes from the coder's optional 4-byte
//! props record (the `start_pos`); absent/empty props = `pc = 0`.

/// Filter the input (encode direction: addresses go absolute).
pub fn encode(input: &[u8], pc: u64) -> Vec<u8> {
    let mut out = input.to_vec();
    conv(&mut out, pc, true);
    out
}

/// Un-filter the packed input (decode direction: addresses go relative).
pub fn decode(packed: &[u8], pc: u64) -> Vec<u8> {
    let mut out = packed.to_vec();
    conv(&mut out, pc, false);
    out
}

/// In-place decode on an owned buffer (the decode-owned route's shape —
/// no full-stream copy).
pub fn decode_in_place(buf: &mut [u8], pc: u64) {
    conv(buf, pc, false);
}

fn conv(data: &mut [u8], ip: u64, encoding: bool) {
    const FLAG: u32 = 1 << 20; // C: (UInt32)1 << (24 - 4)
    const MASK: u32 = 0x00e0_0000; // C: ((UInt32)1 << 24) - (flag << 1)
    let size = data.len() & !3;
    let mut i = 0usize;
    while i < size {
        let mut v = u32::from_le_bytes([data[i], data[i + 1], data[i + 2], data[i + 3]]);
        // The instruction's own address: C runs BR_PC_GET after the 4-byte
        // advance with pc pre-decremented — net `ip + index_of_word`, the
        // u32 wrap folding the u64 sum's truncation.
        let addr = ip.wrapping_add(i as u64) as u32;
        i += 4;
        if (v.wrapping_sub(0x9400_0000)) & 0xfc00_0000 == 0 {
            // BL: the 26-bit word offset goes absolute.
            let c = addr >> 2;
            v = add_sub(v, c, encoding);
            v &= 0x03ff_ffff;
            v |= 0x9400_0000;
            data[i - 4..i].copy_from_slice(&v.to_le_bytes());
            continue;
        }
        v = v.wrapping_sub(0x9000_0000);
        if v & 0x9f00_0000 != 0 {
            continue; // not an ADRP opcode field
        }
        v = v.wrapping_add(FLAG);
        if v & MASK != 0 {
            continue; // outside the converter's ADRP window (the measured 7zz skip)
        }
        // ADRP: reshape imm21 into z and add/sub the aligned 4 KiB-granular pc.
        let mut z = (v & 0xffff_ffe0) | (v >> 26);
        let c = (addr >> (12 - 3)) & !7u32;
        z = add_sub(z, c, encoding);
        let mut out = v & 0x1f; // keep Rd
        out |= 0x9000_0000;
        out |= z << 26;
        out |= 0x00ff_ffe0 & (z & 0x001f_ffff).wrapping_sub(FLAG);
        data[i - 4..i].copy_from_slice(&out.to_le_bytes());
    }
}

#[inline]
fn add_sub(v: u32, c: u32, encoding: bool) -> u32 {
    if encoding {
        v.wrapping_add(c)
    } else {
        v.wrapping_sub(c)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A word of genuinely ARM64-shaped code: BL/ADRP/B rows with assorted
    /// immediates, plus non-branch filler — the classes the converter's
    /// masks cover. Symmetric encode/decode round-trips.
    fn branchy() -> Vec<u8> {
        let mut w = Vec::new();
        for (op, imm) in [
            (0x9400_0000u32, 0x12u32),               // BL +
            (0x9400_0000, 0x3ff_ffff), // BL imm26 full (wraps on encode sign? — round-trip only)
            (0x9400_0000, 0),          // BL 0
            (0x9400_0000, 0x3fe_0000), // BL near-full
            (0x1400_0000, 0x40),       // B (must pass through)
            (0x9000_0000, 0),          // ADRP immlo=0
            (0x9000_0000 | (0b01 << 29), 0x1f << 5), // ADRP immlo=01 + immhi bit-space
            (0xF000_0000, 0x1_ffff << 5), // ADRP immlo=11 max immhi
            (0x9000_0000, 3),          // ADRP + Rd
            (0xDFFF_FFFF, 0),          // non-branch filler (inv opcode)
            (0x1234_5678, 0),          // plain data word
        ] {
            w.extend_from_slice(&((op | imm).to_le_bytes()));
        }
        w
    }

    #[test]
    fn self_inverse_round_trips() {
        let src = branchy();
        let enc = encode(&src, 0);
        assert_ne!(enc, src, "converter must rewrite rows");
        // decode(encode) restores exactly — at the SAME pc only: the
        // filter is pc-dependent (the round-24 measured p4a8 row: a
        // non-zero props start-offset shifts the converter, surfacing as
        // the branch arithmetic's own class, not a refusal).
        for pc in [0u64, 8, 0xfff8_0004] {
            assert_eq!(decode(&encode(&src, pc), pc), src);
        }
        // The pc-shifted face: decode at a different pc is NOT the source.
        assert_ne!(decode(&enc, 8), src);
        // Off-alignment tails survive verbatim.
        let mut odd = branchy();
        odd.extend_from_slice(b"tail!");
        let enc2 = encode(&odd, 0);
        assert_eq!(&enc2[odd.len() - 5..], b"tail!");
        assert_eq!(decode(&enc2, 0), odd);
    }

    #[test]
    fn bl_word_offset_moving() {
        // The BL word's imm26 at pc=0 vs pc=4 shifts by the u32 c=addr>>2
        // delta: same-imm words at different addresses encode differently,
        // and each decode inverts only at its own pc (self-inverse).
        let mut a = branchy();
        a[0..4].copy_from_slice(&0x9400_0100u32.to_le_bytes());
        let mut same_later = a.clone();
        same_later[0..4].copy_from_slice(&0x9400_0104u32.to_le_bytes());
        assert_ne!(encode(&a, 0), encode(&same_later, 4));
        assert_eq!(decode(&encode(&a, 0), 0), a);
        assert_eq!(decode(&encode(&same_later, 4), 4), same_later);
    }

    #[test]
    fn b_words_untouched() {
        let src = branchy();
        let enc = encode(&src, 0);
        for (i, w) in src.chunks(4).enumerate() {
            let v = u32::from_le_bytes(w.try_into().unwrap());
            if (v & 0xfc00_0000) == 0x1400_0000 {
                assert_eq!(&enc[i * 4..i * 4 + 4], w, "B stays verbatim");
            }
        }
    }
}
