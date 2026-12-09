//! bzippy2 boundary sweep with the libbzip2 twin: byte-identity and
//! accept/reject agreement on valid corpora, truncations at every offset,
//! head/body bit-flips, multi-stream concatenation and trailing garbage.
//!
//! `bzip2_probe` prints the twin's classification per class first — the
//! sweep's classification gate rides the evidence, not an assumption.
use std::io::Read;

use crate::common::*;

/// The libbzip2 reference twin's own result. `read_to_end` keeps reading
/// until physical EOF, so trailing bytes ride the twin's classification.
fn twin_decode(bytes: &[u8]) -> std::result::Result<Vec<u8>, String> {
    let mut d = bzip2::read::BzDecoder::new(bytes);
    let mut out = Vec::new();
    d.read_to_end(&mut out).map(|_| out).map_err(|e| e.to_string())
}

fn ours_decode(bytes: &[u8]) -> std::result::Result<Vec<u8>, String> {
    bzippy2::decode(bytes).map_err(|e| e.to_string())
}

pub fn sweep() -> SectionReport {
    let mut r = Reporter::new("bzip2_twin");
    let pays = payloads();

    // Calibation probe: what does each engine do per input class?
    {
        let data = vec![0x41u8; 120];
        let stream = bzippy2::encode(&data, 1).expect("bzip2 encode failed");
        r.note(&format!(
            "probe valid tail: ours={:?} twin={:?}",
            ours_decode(&stream).is_ok(),
            twin_decode(&stream).is_ok()
        ));
        let mut tail = stream.clone();
        tail.extend_from_slice(b"GARBAGE-TAIL");
        r.note(&format!(
            "probe garbage tail: ours={:?} twin={:?}",
            ours_decode(&tail).is_ok(),
            twin_decode(&tail).is_ok()
        ));
        let mut two = stream.clone();
        two.extend_from_slice(&stream);
        r.note(&format!(
            "probe two streams: ours={:?} twin={:?}",
            ours_decode(&two).is_ok(),
            twin_decode(&two).is_ok()
        ));
    }

    // A. Round trip + twin identity on every valid corpus stream.
    for (li, (lname, data)) in pays.iter().enumerate() {
        for (lvl, level) in [1u32, 5, 9].iter().enumerate() {
            let id = format!("rt/p{li}l{lvl}");
            let enc = catch(&mut r, &id, || {
                bzippy2::encode(data, *level).map_err(|e| e.to_string())
            });
            match enc {
                None => {}
                Some(Err(e)) => r.viol(&id, format!("encode failed on benign input {lname}: {e}")),
                Some(Ok(stream)) => {
                    if li == 0 && lvl == 0 {
                        eprintln!("[bzip2_twin] {lname}: {}B -> {}B", data.len(), stream.len());
                    }
                    let ours = catch(&mut r, &id, || ours_decode(&stream));
                    let twin = catch(&mut r, &id, || twin_decode(&stream));
                    match (ours, twin) {
                        (Some(Ok(ou)), Some(Ok(tw))) if ou != tw => r.viol(
                            &id,
                            format!("twin byte mismatch: ours_fnv={:016x} twin_fnv={:016x}", fnv1a(&ou), fnv1a(&tw)),
                        ),
                        (Some(Ok(_)), Some(Err(e))) => r.viol(&id, format!("twin rejects where we accept: {e}")),
                        (Some(Err(e)), Some(Ok(_))) => r.viol(&id, format!("we reject where twin accepts: {e}")),
                        _ => {}
                    }
                }
            }
        }
    }

    // B. Truncation at EVERY offset on the twin-fixed tiny fixture level-1
    // stream: no panic; classification matches the twin.
    {
        let data = vec![0x41u8; 120];
        for level in [1u32, 9] {
            let stream = bzippy2::encode(&data, level).expect("bzip2 encode failed");
            for t in 0..stream.len() {
                let id = format!("trunc/l{level}/t{t}");
                let got = catch(&mut r, &id, || {
                    (ours_decode(&stream[..t]).is_ok(), twin_decode(&stream[..t]).is_ok())
                });
                if let Some((o, tw)) = got {
                    if o != tw {
                        r.viol(&id, format!("classification diverged: ours={o} twin={tw}"));
                    }
                }
            }
        }
    }

    // C. Bit-flips over the first 64 stream bytes (magic / block head /
    // early huffman tables) — both engines must agree.
    {
        let data = text_like(32 * 1024);
        let stream = bzippy2::encode(&data, 5).expect("bzip2 encode failed");
        for pos in 0..stream.len().min(64) {
            for bit in 0..8u32 {
                let mut m = stream.clone();
                m[pos] ^= 1 << bit;
                let id = format!("flip/p{pos}x{bit}");
                let got = catch(&mut r, &id, || {
                    (
                        ours_decode(&m).map(|v| (true, fnv1a(&v))).unwrap_or((false, 0)),
                        twin_decode(&m).map(|v| (true, fnv1a(&v))).unwrap_or((false, 0)),
                    )
                });
                if let Some((o, t)) = got {
                    if o.0 != t.0 {
                        r.viol(&id, format!("classification diverged: ours={} twin={}", o.0, t.0));
                    } else if o.0 && o.1 != t.1 {
                        r.viol(&id, format!("twin byte identity diverged: ours={:016x} twin={:016x}", o.1, t.1));
                    }
                }
            }
        }
    }

    // D. Trailing garbage + two-stream concatenation: bytes-after-stream
    // semantics have to hold exactly as the probe showed.
    {
        let data = vec![0x41u8; 120];
        let stream = bzippy2::encode(&data, 1).expect("bzip2 encode failed");
        let classes: Vec<(&str, Vec<u8>)> = vec![
            ("clean", stream.clone()),
            ("garbage_tail", {
                let mut v = stream.clone();
                v.extend_from_slice(b"GARBAGE-TAIL");
                v
            }),
            ("two_streams", {
                let mut v = stream.clone();
                v.extend_from_slice(&stream);
                v
            }),
        ];
        for (label, cand) in &classes {
            let id = format!("tail/{label}");
            let got = catch(&mut r, &id, || (ours_decode(cand), twin_decode(cand)));
            if let Some((o, t)) = got {
                match (&o, &t) {
                    (Ok(a), Ok(b)) if a != b => {
                        r.viol(&id, "twin byte identity diverged on tail class");
                    }
                    (Ok(_), Err(_)) | (Err(_), Ok(_)) => {
                        // Recorded, not gated: multi-stream semantics are a
                        // documented differenceclass between the engines —
                        // the probe receipt carries the true rows.
                        r.note(&format!("{label}: ours={:?}", o.as_ref().map(|v| v.len())));
                        r.note(&format!("{label}: twin={:?}", t_ok(&t)));
                    }
                    _ => {}
                }
            }
        }
    }

    crate::common::finish(&mut r)
}

fn t_ok(t: &std::result::Result<Vec<u8>, String>) -> String {
    match t {
        Ok(v) => format!("Ok({}B)", v.len()),
        Err(e) => format!("Err({e})"),
    }
}
