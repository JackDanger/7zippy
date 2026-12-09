//! Byte-swap pre-filters — 7z method IDs `2 3 2` (Swap2) and `2 3 4` (Swap4).
//!
//! 7zz writes these half-word / full-word byte-order filters ahead of a
//! compressor (`7zz a -m0=Swap2 -m1=LZMA2`); the decoder undoes the swap on
//! the way out. The filters are self-inverse: decode and encode are the same
//! permutation, so the decode route never needs a second code path.

use crate::container::MethodId;
use crate::error::{SevenZippyError, SevenZippyResult};
use crate::pipeline::Coder;

/// The Swap2 / Swap4 byte-order filter (self-inverse word permutation).
#[derive(Clone, Copy, Debug)]
pub struct SwapCoder {
    word: usize,
}

impl SwapCoder {
    pub const fn new(word: usize) -> Self {
        SwapCoder { word }
    }

    pub fn method_id_id(&self) -> Vec<u8> {
        match self.word {
            2 => vec![0x02, 0x03, 0x02],
            4 => vec![0x02, 0x03, 0x04],
            _ => unreachable!("SwapCoder is 2 or 4"),
        }
    }

    fn swapped(&self, data: Vec<u8>) -> Vec<u8> {
        let mut out = data;
        let chunks = out.len() / self.word;
        for i in 0..chunks {
            let base = i * self.word;
            out[base..base + self.word].reverse();
        }
        out
    }
}

impl Coder for SwapCoder {
    fn decode(&self, packed: &[u8], unpacked_size: u64) -> SevenZippyResult<Vec<u8>> {
        if packed.len() as u64 != unpacked_size {
            return Err(SevenZippyError::truncated(format!(
                "swap{} coder: packed size {} != unpacked size {}",
                self.word,
                packed.len(),
                unpacked_size
            )));
        }
        Ok(self.swapped(packed.to_vec()))
    }

    fn encode(&self, unpacked: &[u8]) -> SevenZippyResult<Vec<u8>> {
        Ok(self.swapped(unpacked.to_vec()))
    }

    fn method_id(&self) -> MethodId {
        MethodId(match self.word {
            2 => vec![0x02, 0x03, 0x02],
            4 => vec![0x02, 0x03, 0x04],
            _ => unreachable!("SwapCoder is 2 or 4"),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn swap2_pairs() {
        let c = SwapCoder::new(2);
        assert_eq!(c.encode(&[1, 2, 3, 4, 5]).unwrap(), [2, 1, 4, 3, 5]);
        // self-inverse
        let enc = c.encode(&[1, 2, 3, 4, 5]).unwrap();
        assert_eq!(c.decode(&enc, 5).unwrap(), [1, 2, 3, 4, 5]);
    }

    #[test]
    fn swap4_quads() {
        let c = SwapCoder::new(4);
        // trailing partial group is untouched
        assert_eq!(c.encode(&[1, 2, 3, 4, 5, 6]).unwrap(), [4, 3, 2, 1, 5, 6]);
    }
}
