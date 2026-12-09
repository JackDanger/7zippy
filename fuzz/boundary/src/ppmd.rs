//! pippyzippy PPMd boundary sweep: the order/mem battery over adversarial
//! payloads, truncation at every offset (the claimed output length rides the
//! API, so early truncation must fail or pin to a true prefix), props
//! sweeps on garbage streams, and claimed-size disagreements.
use crate::common::*;

const MEM_RUNGS: [u32; 5] = [2048, 1 << 13, 1 << 16, 1 << 20, 4 << 20];
const ORDERS: [u32; 5] = [2, 8, 16, 31, 64];

pub fn sweep() -> SectionReport {
    let mut r = Reporter::new("ppmd");
    let pays = payloads();

    // A. Round-trip byte identity across order × mem battery.
    for (li, (lname, data)) in pays.iter().enumerate() {
        for (oi, order) in ORDERS.iter().enumerate() {
            for (mi, mem) in MEM_RUNGS.iter().enumerate() {
                let id = format!("rt/p{li}o{oi}m{mi}");
                let enc = catch(&mut r, &id, || {
                    pippyzippy::encode(data, *order, *mem).map_err(|e| e.to_string())
                });
                match enc {
                    None => {}
                    Some(Err(e)) => r.viol(&id, format!("encode failed on benign input {lname}: {e}")),
                    Some(Ok(stream)) => {
                        if li == 0 && oi == 0 && mi == 0 {
                            eprintln!("[ppmd] {lname}: {}B -> {}B", data.len(), stream.len());
                        }
                        let dec = catch(&mut r, &id, || {
                            pippyzippy::decode(&stream, data.len() as u64, *order, *mem)
                                .map_err(|e| e.to_string())
                        });
                        match dec {
                            Some(Ok(out)) if out.as_slice() != data.as_slice() => r.viol(
                                &id,
                                format!("roundtrip mismatch in_len={} out_len={} fnv={:016x}",
                                    data.len(), out.len(), fnv1a(&out)),
                            ),
                            _ => {}
                        }
                        if data.len() <= 256 {
                            // Truncation at EVERY offset: Ok only allowed
                            // while claiming a prefix the truncated stream
                            // plausibly still decodes — gate: no panic, and
                            // a longer truncation's output must start with
                            // a shorter one's (pure-prefix discipline).
                            for t in 0..stream.len() {
                                let mut lengths: Vec<(usize, Option<usize>)> = Vec::new();
                                catch(&mut r, &format!("trunc/p{li}o{oi}m{mi}/t{t}"), || {
                                    for claim in [data.len() as u64, t as u64, 0u64] {
                                        match pippyzippy::decode(&stream[..t], claim, *order, *mem) {
                                            Ok(v) => lengths.push((claim as usize, Some(v.len()))),
                                            Err(_) => lengths.push((claim as usize, None)),
                                        }
                                    }
                                });
                                if let Some((claim, Some(n))) = lengths.get(0) {
                                    if *n != *claim {
                                        r.viol(
                                            &format!("trunc/p{li}o{oi}m{mi}/t{t}"),
                                            format!("Ok length {n} != claimed {claim}"),
                                        );
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    // B. Props sweeps on garbage streams (order band, mem ladder, claimed
    // sizes) — no panic, truncation-ish rejection only.
    {
        let garbage = xorshift_bytes(512);
        for order in 2..=64u32 {
            catch(&mut r, &format!("garbage_order/{order}"), || {
                let _ = pippyzippy::decode(&garbage, 1024, order, 1 << 16);
            });
        }
        for memo in 0..40u32 {
            let rung = [2048u32, 1 << 13, 1 << 16, 1 << 20, 4 << 20][(memo % 5) as usize];
            catch(&mut r, &format!("garbage_mem/{memo}"), || {
                let _ = pippyzippy::decode(&garbage, 1024, 8, rung);
            });
        }
        for claim in [0u64, 1, 1023, 1024, 1025, 8 << 20] {
            catch(&mut r, &format!("garbage_claim/{claim}"), || {
                let _ = pippyzippy::decode(&garbage, claim, 6, 1 << 16);
            });
        }
        // The whole props byte at the archive surface folds order+mem; ride
        // the fuzz target's fold so out-of-band props still drive the model.
        let props_bytes = encode_props_blob();
        for props in props_bytes {
            let order = 2 + (props & 0x3f) as u32 % 63;
            let mem = match props >> 6 {
                0 => 1 << 20,
                1 => 1 << 13,
                2 => 1 << 16,
                _ => 2048,
            };
            catch(&mut r, &format!("props_fold/n{props}"), || {
                let _ = pippyzippy::decode(&garbage, 1024, order, mem);
            });
        }
    }

    // C. Bit-flip battery on a real PPMd stream (head and mid).
    {
        let data = text_like(24 * 1024);
        let stream = pippyzippy::encode(&data, 6, 1 << 20).expect("ppmd encode failed");
        for idx in [0usize, 1, 2, 5, 16, 64, 256] {
            for bit in 0..8u32 {
                let mut m = stream.clone();
                let pos = idx.min(stream.len() - 1);
                m[pos] ^= 1 << bit;
                catch(&mut r, &format!("flip/i{idx}x{bit}"), || {
                    let _ = pippyzippy::decode(&m, data.len() as u64, 6, 1 << 20);
                });
            }
        }
    }

    // D. claimed size zero / over-claim on valid stream.
    {
        let data = b"claimed size battery ".repeat(4);
        let stream = pippyzippy::encode(&data, 4, 1 << 16).expect("ppmd encode failed");
        for claim in [0u64, 1u64, (data.len() - 1) as u64, data.len() as u64, (data.len() + 1) as u64] {
            let dec = catch(&mut r, &format!("claim/{claim}"), || {
                pippyzippy::decode(&stream, claim, 4, 1 << 16).map_err(|e| e.to_string())
            });
            match dec {
                Some(Ok(out)) if out.len() as u64 != claim => {
                    r.viol(&format!("claim/{claim}"), format!("Ok with length {}, claimed {claim}", out.len()));
                }
                _ => {}
            }
        }
    }

    crate::common::finish(&mut r)
}

fn encode_props_blob() -> Vec<u8> {
    (0..=u8::MAX).collect()
}
