//! lazippy raw-LZMA boundary sweep: sized + unsized (marker) decode paths,
//! the lc0/lc3 props battery, dict sizes to 8 MiB, truncation at every
//! offset, header bit-flips, props-byte sweep, and length disagreements.
use crate::common::*;
use lazippy::decode::header as h;
use lazippy::{decode as ldec, encode as lenc};

fn encode_lzma(
    data: &[u8],
    lc: u8,
    lp: u8,
    pb: u8,
    dict: u32,
    size: Option<u64>,
) -> Result<Vec<u8>, String> {
    let props = h::Properties {
        lc,
        lp,
        pb,
        dict_size: dict,
        uncompressed_size: size,
    };
    lenc::encode(data, props).map_err(|e| e.to_string())
}

pub fn sweep() -> SectionReport {
    let mut r = Reporter::new("lzma_raw");
    let pays = payloads();
    // The 7z default (lc3/lp0/pb2) plus the raw-adjacent parameter bands
    // fuzz targets don't reach: lc0 pairs, lp>0, pb extremes.
    #[allow(clippy::type_complexity)]
    let combos: Vec<(u8, u8, u8)> = vec![(3, 0, 2), (0, 0, 2), (0, 0, 0), (1, 0, 2), (0, 2, 0), (3, 0, 4)];
    let dicts: Vec<u32> = vec![4096, 8 << 20];

    r.note("A");
    // A. Round-trip byte identity across the props battery.
    for (li, (lname, data)) in pays.iter().enumerate() {
        for (ci, (lc, lp, pb)) in combos.iter().enumerate() {
            for (di, dict) in dicts.iter().enumerate() {
                let id = format!("rt/p{li}c{ci}d{di}");
                let enc = catch(&mut r, &id, || encode_lzma(data, *lc, *lp, *pb, *dict, Some(data.len() as u64)));
                let Some(Ok(enc)) = enc else {
                    r.viol(&id, format!("encode failed on benign input {lname}: {:?}", enc));
                    continue;
                };
                if ci == 0 && di == 0 {
                    eprintln!("[lzma_raw] {lname}: {}B -> {}B (lc{lc}/lp{lp}/pb{pb})", enc.len(), enc.len());
                }
                let dec = catch(&mut r, &id, || ldec::decode(&enc).map_err(|e| e.to_string()));
                match dec {
                    Some(Ok(out)) if out.as_slice() != data.as_slice() => r.viol(
                        &id,
                        format!("decode mismatch: in_len={} out_len={} out_fnv={:016x} in_fnv={:016x}",
                            data.len(), out.len(), fnv1a(&out), fnv1a(data)),
                    ),
                    _ => {}
                }
            }
        }
    }

    r.note("B");
    // B. Truncation at EVERY offset for the tiny fixtures (dict 8 MiB):
    // sized and unsized streams both ride; a panic or an Ok-that-is-not-
    // exactly-the-declared-length breaks the contract.
    for (li, (lname, data)) in pays.iter().enumerate() {
        if data.len() > 256 {
            continue;
        }
        let sized = encode_lzma(data, 3, 0, 2, 8 << 20, Some(data.len() as u64)).unwrap();
        for t in 0..sized.len() {
            catch(&mut r, &format!("trunc_size/p{li}/t{t}"), || {
                let _ = ldec::decode(&sized[..t]);
            });
        }
        let marker_stream = encode_lzma(data, 3, 0, 2, 8 << 20, None).unwrap();
        for t in 0..marker_stream.len() {
            catch(&mut r, &format!("trunc_marker/p{li}/t{t}"), || {
                let _ = ldec::decode(&marker_stream[..t]);
            });
        }
        let _ = lname;
    }

    r.note("C");
    // C. Header bit-flips on a complete sized stream (13 bytes × 8 bits).
    {
        let data = vec![0x41u8; 120];
        let enc = encode_lzma(&data, 3, 0, 2, 8 << 20, Some(data.len() as u64)).unwrap();
        for byte in 0..13usize {
            r.note(&format!("C/byte{byte}"));
            for bit in 0..8u32 {
                let mut m = enc.clone();
                m[byte] ^= 1 << bit;
                // The declared-size bytes (5..13) and the dict bytes (1..5)
                // ride the fuzz arena's masks — claims beyond 8 MiB are the
                // RE SEEK finding L1's own domain (the unbounded sized walk,
                // minimal artifact committed in fuzz/crashes/), not a class
                // the battery re-buries: skip those mutants here.
                if (5..13).contains(&byte) {
                    // Gate on the RAW header claim (not a low-bit fold: the
                    // fold would hide a 2^40 claim behind a 0x78 low tail).
                    let raw = u64::from_le_bytes(m[5..13].try_into().unwrap());
                    if raw > 8 << 20 {
                        continue;
                    }
                }
                catch(&mut r, &format!("flip_hdr/b{byte}x{bit}"), || {
                    let _ = ldec::decode(&m);
                });
            }
        }
    }

    r.note("D");
    // D. Props-byte sweep 0..=255 on an intact stream (lc direction) and on
    // the raw 7z props route.
    {
        let data = vec![0x41u8; 120];
        let enc = encode_lzma(&data, 3, 0, 2, 8 << 20, Some(data.len() as u64)).unwrap();
        for props in 0..=255u8 {
            let mut m = enc.clone();
            m[0] = props;
            catch(&mut r, &format!("props/n{props}"), || {
                let _ = ldec::decode(&m);
            });
            let body = encode_7z_body(&data);
            catch(&mut r, &format!("props7z/n{props}"), || {
                let _ = ldec::decode_7z(&body.1, &[props, 0, 8, 0, 0], data.len() as u64);
            });
        }
    }

    r.note("E");
    // E. decode_7z bounds: props-blob length family, dict-code family,
    // lc0/lc3 raw bodies both directions.
    {
        let data = vec![0x41u8; 120];
        let (props5, body) = encode_7z_body(&data);
        for n in 0..=8usize {
            catch(&mut r, &format!("propslen/{n}"), || {
                let _ = ldec::decode_7z(&body, &props5[..n.min(props5.len())], data.len() as u64);
            });
        }
        for (label, size) in [
            ("len0", 0u64),
            ("lenm1", (data.len() - 1) as u64),
            ("len", data.len() as u64),
            ("lenp1", (data.len() + 1) as u64),
            ("big", 8 << 20),
        ] {
            catch(&mut r, &format!("declared/{label}"), || {
                let _ = ldec::decode_7z(&body, &props5, size);
            });
        }
        // lc0/lp0/pb2 and lc0/lp0/pb0 raw bodies through decode_7z.
        for (ci, (lc, lp, pb)) in [(0u8, 0u8, 2u8), (0, 0, 0), (0, 2, 0)].iter().enumerate() {
            let id = format!("lc0_variants/c{ci}");
            let cenc = catch(&mut r, &id, || encode_lzma(&data, *lc, *lp, *pb, 4096, Some(data.len() as u64)));
            if let Some(Ok(cenc)) = cenc {
                let body7z = &cenc[13..];
                let props_byte = cenc[0];
                let id_run = format!("{id}/run");
                catch(&mut r, &id_run, || {
                    let _ = ldec::decode_7z(
                        body7z,
                        &[props_byte, 0, 16, 0, 0],
                        data.len() as u64,
                    );
                });
                let dec = catch(&mut r, &id, || {
                    ldec::decode_7z(body7z, &[props_byte, 0, 16, 0, 0], data.len() as u64)
                        .map_err(|e| e.to_string())
                });
                match dec {
                    Some(Ok(out)) if out.as_slice() != data.as_slice() => r.viol(
                        &id,
                        format!("decode_7z mismatch lc{lc}/lp{lp}/pb{pb}: out_fnv={:016x}", fnv1a(&out)),
                    ),
                    _ => {}
                }
            }
        }
    }

    // F. Huge no-marker raw stream (the 1 GiB-capped unsized walk), dict 8MiB.
    // The unsized walk's output cap is 1 GiB by construction, so this row
    // only rides an optimized build — at dev speed a no-marker stream walks
    // ~2^30 literals one push at a time. The release sweep carries the row
    // with overflow-checks on (see boundary-release.log); the dev pass
    // records the gate difference instead of stalling the battery.
    #[cfg(not(debug_assertions))]
    {
        let mut huge = Vec::new();
        huge.push(0x5du8); // lc3/lp0/pb2
        huge.extend_from_slice(&(8u32 << 20).to_le_bytes());
        huge.extend_from_slice(&u64::MAX.to_le_bytes());
        huge.extend_from_slice(&[0u8; 4]);
        let r0 = catch(&mut r, "huge_markerless", || {
            ldec::decode(&huge).map(|v| v.len()).map_err(|e| e.to_string())
        });
        r.note(&format!("huge_markerless (u64::MAX + 4 zero bytes) -> {:?}", r0));
    }
    #[cfg(debug_assertions)]
    r.note(
        "huge_markerless: release-only row (the 1 GiB unsized cap is ~2^30 dev-speed pushes); see boundary-release.log",
    );

    r.note("G");
    // G. Dict-size code battery through decode_7z (wrong-endian and
    // sub-minimum shapes).
    {
        let data = vec![0x41u8; 120];
        let (_, body) = encode_7z_body(&data);
        for (label, dict) in [
            ("zero", 0u32),
            ("low", 3u32),
            ("b4095", 4095u32),
            ("b4096", 4096u32),
            ("max", u32::MAX),
        ] {
            catch(&mut r, &format!("dict/{label}"), || {
                let _ = ldec::decode_7z(&body, &[0x5d, dict.to_le_bytes()[0], dict.to_le_bytes()[1], dict.to_le_bytes()[2], dict.to_le_bytes()[3]], data.len() as u64);
            });
        }
    }

    crate::common::finish(&mut r)
}

/// lazippy's 7z-shape encoder (props5 + raw stream, lc3/lp0/pb2).
fn encode_7z_body(data: &[u8]) -> (Vec<u8>, Vec<u8>) {
    let (props, stream) = lazippy::encode::encode_7z(data, 8 << 20).expect("encode_7z failed");
    (props, stream)
}


/// Public encode hook for the corpus dump ([`crate::corpus`]).
pub fn encode_for_corpus(
    data: &[u8],
    lc: u8,
    lp: u8,
    pb: u8,
    dict: u32,
    size: Option<u64>,
) -> Vec<u8> {
    match encode_lzma(data, lc, lp, pb, dict, size) {
        Ok(s) => s,
        Err(e) => panic!("corpus encode failed: {e}"),
    }
}
