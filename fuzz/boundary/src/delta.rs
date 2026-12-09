//! deltazippy boundary sweep: encode / decode / decode_in_place identity
//! across the distance family — including distances beyond the pipeline's
//! own 1..=256 clamp — over empty, one-byte, and adversarial buffers.
use crate::common::*;

pub fn sweep() -> SectionReport {
    let mut r = Reporter::new("delta");

    let buffers: Vec<(String, Vec<u8>)> = vec![
        ("empty".to_string(), Vec::new()),
        ("one".to_string(), b"A".to_vec()),
        ("seven".to_string(), b"abcdefg".to_vec()),
        ("eq_len".to_string(), vec![0x5Au8; 16]),
        ("ones_256".to_string(), vec![0xFFu8; 256]),
        ("prng_1k".to_string(), xorshift_bytes(1024)),
        ("text_4k".to_string(), text_like(4096)),
    ];

    let distances: Vec<usize> = vec![0, 1, 2, 3, 7, 8, 16, 63, 64, 255, 256, 257, 300, 4096];

    for ( lname, data) in &buffers {
        for d in &distances {
            let id = format!("rt/{lname}/d{d}");
            let packed = catch(&mut r, &id, || deltazippy::encode(data, *d));
            let Some(packed) = packed else { continue };
            let dec = catch(&mut r, &id, || deltazippy::decode(&packed, *d));
            if let Some(out) = dec.as_ref() {
                if *out != *data {
                    r.viol(
                        &id,
                        format!("decode != original: packed_len={} out_len={} fnv={:016x}", packed.len(), out.len(), fnv1a(&out)),
                    );
                }
            }
            // decode_in_place must equal decode exactly.
            let mut ip = packed.clone();
            catch(&mut r, &format!("inplace/{lname}/d{d}"), || {
                deltazippy::decode_in_place(&mut ip, *d);
            });
            if let Some(out) = dec.as_ref() {
                if ip != *out {
                    r.viol(&format!("inplace/{lname}/d{d}"), "decode_in_place != decode");
                }
            }
        }
    }

    // Delta decode is not an involution (re-decoding a decoded buffer is
    // plain wrong input handling), so the only in-place contract to pin is
    // decode_in_place == decode — covered above.

    crate::common::finish(&mut r)
}
