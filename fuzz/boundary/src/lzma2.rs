//! xzippy LZMA2 chunk-walk boundary sweep: round-trips over real chunk
//! streams, the four-decoder differential (native / ring-window /
//! single-bit-chain / lazippy-fanout — all promised byte-identical),
//! truncation at every offset, chunk-head bit-flips, the props byte sweep,
//! and declared-length disagreements.
use crate::common::*;

pub fn sweep() -> SectionReport {
    let mut r = Reporter::new("lzma2");
    let pays = payloads();
    let dicts: Vec<u32> = vec![64 * 1024, 1 << 20, 8 << 20];

    // A. Round-trip byte identity + backend differential on valid streams.
    for (li, (lname, data)) in pays.iter().enumerate() {
        for (di, dict) in dicts.iter().enumerate() {
            let id = format!("rt/p{li}d{di}");
            let enc = catch(&mut r, &id, || encode_lzma2(data, *dict));
            let Some((Ok(props), Ok(stream))) = enc.map(|e| (e.0.map_err(|e| e.to_string()), e.1.map_err(|e| e.to_string()))) else {
                r.viol(&id, format!("encode failed on benign input {lname}"));
                continue;
            };
            if li == 2 && di == 0 {
                eprintln!("[lzma2] {lname}: {}B -> {}B chunks", data.len(), stream.len());
            }
            for (name, f) in backends() {
                let dec = catch(&mut r, &id, || f(&stream, &props, data.len() as u64).map_err(|e| e.to_string()));
                match dec {
                    Some(Ok(out)) if out.as_slice() != data.as_slice() => r.viol(
                        &id,
                        format!("backend {name} mismatch: out_len={} fnv={:016x} in_fnv={:016x}",
                            out.len(), fnv1a(&out), fnv1a(data)),
                    ),
                    _ => {}
                }
            }
        }
    }

    // B. Differential on the truncated family (must agree across backends).
    {
        let data = b"the differential corpus rides offsets ".repeat(8);
        let (props, stream) = encode_lzma2_expect(&data, 64 * 1024);
        for t in 0..stream.len() {
            let mut agree = true;
            let mut first: Option<bool> = None;
            catch(&mut r, &format!("diff_trunc/t{t}"), || {
                for f in backends().iter().map(|(_, f)| f) {
                    let ok = f(&stream[..t], &props, data.len() as u64).is_ok();
                    if let Some(p) = first {
                        agree &= p == ok;
                    } else {
                        first = Some(ok);
                    }
                }
            });
            if !agree {
                r.viol(
                    &format!("diff_trunc/t{t}"),
                    "backend Ok/Err classification diverged on truncated stream",
                );
            }
        }
    }

    // C. Differential on chunk-head bit-flips (LZMA2 declares its control
    // bytes; the walker validates them) — classification AND both-Ok bytes.
    {
        let data = b"chunk head bit flips and the walkers behind them ".repeat(6);
        let (props, stream) = encode_lzma2_expect(&data, 64 * 1024);
        for head in 0..stream.len().min(16) {
            for bit in 0..8u32 {
                let mut m = stream.clone();
                m[head] ^= 1 << bit;
                let id = format!("diff_flip/h{head}x{bit}");
                let mut results: Vec<(String, bool, Option<Vec<u8>>)> = Vec::new();
                catch(&mut r, &id, || {
                    for (name, f) in backends() {
                        match f(&m, &props, data.len() as u64) {
                            Ok(v) => results.push((name, true, Some(v))),
                            Err(_) => results.push((name, false, None)),
                        }
                    }
                });
                if results.len() == 4 {
                    let (ok0, out0) = (results[0].1, results[0].2.clone());
                    for (name, ok, out) in results.clone() {
                        if ok0 != ok {
                            r.viol(&format!("{id}/{name}"), "Ok/Err classification diverged across backends");
                        } else if ok {
                            if out.as_ref().unwrap().as_slice() != out0.as_ref().unwrap().as_slice() {
                                r.viol(&format!("{id}/{name}"), "decoded bytes diverged across backends");
                            }
                        }
                    }
                }
            }
        }
    }

    // D. Props byte sweep 0..=255 (invalid >40 reject; the flat window backs
    // its dictionary with the output buffer, so walk allocations ride the
    // decoded size — bounded at 128 KiB here).
    {
        let data = b"props byte sweep corpus ".repeat(6);
        let (_, stream) = encode_lzma2_expect(&data, 64 * 1024);
        for props in 0..=255u8 {
            catch(&mut r, &format!("props/n{props}"), || {
                let _ = lazippier::decode::decode_7z(&stream, &[props], 2048);
            });
        }
    }

    // E. Declared length disagreements on a valid stream.
    {
        let data = b"declared length disagree battery ".repeat(4);
        let (props, stream) = encode_lzma2_expect(&data, 64 * 1024);
        for (label, size) in [
            ("zero", 0u64),
            ("m1", (data.len() - 1) as u64),
            ("exact", data.len() as u64),
            ("p1", (data.len() + 1) as u64),
            ("big", 8 << 20),
        ] {
            catch(&mut r, &format!("declared/{label}"), || {
                let _ = lazippier::decode::decode_7z(&stream, &props, size);
            });
        }
    }

    // F. Uncompressed-chunk shape: encode_7z only produces LZMA chunks, so
    // craft the stored chunk by hand: control 0x01 (dict-reset +
    // uncompressed), 2-byte LE size, raw payload, then the 0x00 end marker.
    {
        let mut stored = Vec::new();
        let payload = vec![0xFFu8; 128];
        stored.push(0x01); // uncompressed chunk, dict reset
        stored.extend_from_slice(&128u16.to_le_bytes());
        stored.extend_from_slice(&payload);
        stored.push(0x00); // end marker
        for (name, f) in backends() {
            let dec = catch(&mut r, &format!("stored/{name}"), || {
                f(&stored, &[22], 128).map_err(|e| e.to_string())
            });
            match dec {
                Some(Ok(out)) if out != payload => {
                    r.viol(&format!("stored/{name}"), "hand-built uncompressed chunk decodes wrong");
                }
                _ => {}
            }
        }
    }

    crate::common::finish(&mut r)
}

fn encode_lzma2_expect(data: &[u8], dict: u32) -> (Vec<u8>, Vec<u8>) {
    match lazippier::encode::encode_7z(data, dict) {
        Ok(pair) => pair,
        Err(e) => panic!("encode_7z failed on benign input: {e}"),
    }
}

fn encode_lzma2(data: &[u8], dict: u32) -> (Result<Vec<u8>, String>, Result<Vec<u8>, String>) {
    match lazippier::encode::encode_7z(data, dict) {
        Ok((props, stream)) => (Ok(props), Ok(stream)),
        Err(e) => (Err(e.to_string()), Err(e.to_string())),
    }
}

type Backend = fn(&[u8], &[u8], u64) -> Result<Vec<u8>, std::string::String>;

fn backends() -> Vec<(String, Backend)> {
    // Wrappers stringifying errors, so the differential can compare classes.
    vec![
        ("native".into(), |i, p, u| {
            lazippier::decode::decode_7z(i, p, u).map_err(|e| e.to_string())
        }),
        ("ring".into(), |i, p, u| {
            lazippier::decode::decode_7z_ring_window(i, p, u).map_err(|e| e.to_string())
        }),
        ("chain".into(), |i, p, u| {
            lazippier::decode::decode_7z_single_bit_chain(i, p, u).map_err(|e| e.to_string())
        }),
        ("fanout".into(), |i, p, u| {
            lazippier::decode::decode_7z_lazippy_fanout(i, p, u).map_err(|e| e.to_string())
        }),
    ]
}

/// Public encode hook for the corpus dump ([`crate::corpus`]).
pub fn encode_for_corpus(data: &[u8], dict: u32) -> (Vec<u8>, Vec<u8>) {
    match lazippier::encode::encode_7z(data, dict) {
        Ok(pair) => pair,
        Err(e) => panic!("corpus encode failed: {e}"),
    }
}
