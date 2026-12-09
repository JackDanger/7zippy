//! gzippy boundary sweep: raw-deflate + deflate64 round-trips and mutation
//! batteries, the gzip container decode, and the parallel state-machine
//! decode's byte identity against serial decompress.
use crate::common::*;

pub fn sweep() -> SectionReport {
    let mut r = Reporter::new("gzip_blend");

    // A. Raw deflate round-trips across zlib levels 0..=9 over the corpus.
    for (li, (lname, data)) in payloads().iter().enumerate() {
        for (ci, level) in [0u8, 1, 6, 9].iter().enumerate() {
            let id = format!("deflate/rt/p{li}c{ci}");
            let enc = catch(&mut r, &id, || {
                gzippy::compress_raw(data, *level).map_err(|e| e.to_string())
            });
            match enc {
                None => {}
                Some(Err(e)) => r.viol(&id, format!("compress_raw failed on benign input {lname}: {e}")),
                Some(Ok(stream)) => {
                    if li == 0 && ci == 0 {
                        eprintln!("[gzip] {lname}: {}B -> {}B", data.len(), stream.len());
                    }
                    let dec = catch(&mut r, &id, || {
                        gzippy::deflate_decode(&stream).map_err(|e| e.to_string())
                    });
                    match dec {
                        Some(Ok(out)) if out.as_slice() != data.as_slice() => r.viol(
                            &id,
                            format!("roundtrip mismatch in_fnv={:016x} out_fnv={:016x}", fnv1a(data), fnv1a(&out)),
                        ),
                        _ => {}
                    }
                    // Truncation at EVERY offset for tiny fixtures.
                    if data.len() <= 256 {
                        for t in 0..stream.len() {
                            catch(&mut r, &format!("deflate/trunc/p{li}/t{t}"), || {
                                let _ = gzippy::deflate_decode(&stream[..t]);
                            });
                        }
                    }
                }
            }
        }
    }

    // B. Deflate64 round-trips + truncation + bit-flip batteries.
    {
        for (li, (name, data)) in payloads().iter().enumerate() {
            let id = format!("deflate64/rt/p{li}");
            let enc = catch(&mut r, &id, || {
                gzippy::compress_deflate64(data).map_err(|e| e.to_string())
            });
            match enc {
                None => {}
                Some(Err(e)) => r.viol(&id, format!("compress_deflate64 failed on {name}: {e}")),
                Some(Ok(stream)) => {
                    if li == 0 {
                        eprintln!("[gzip] {name} deflate64: {}B -> {}B", data.len(), stream.len());
                    }
                    let dec = catch(&mut r, &id, || {
                        gzippy::decompress_deflate64(&stream).map_err(|e| e.to_string())
                    });
                    match dec {
                        Some(Ok(out)) if out.as_slice() != data.as_slice() => r.viol(
                            &id,
                            format!("deflate64 roundtrip mismatch in_fnv={:016x} out_fnv={:016x}", fnv1a(data), fnv1a(&out)),
                        ),
                        _ => {}
                    }
                }
            }
        }
        let data = text_like(24 * 1024);
        let stream = gzippy::compress_deflate64(&data).expect("deflate64 encode failed");
        for pos in 0..stream.len().min(64) {
            for bit in 0..8u32 {
                let mut m = stream.clone();
                m[pos] ^= 1 << bit;
                catch(&mut r, &format!("deflate64/flip/p{pos}x{bit}"), || {
                    let _ = gzippy::decompress_deflate64(&m);
                });
            }
        }
        let small = gzippy::compress_deflate64(b"flatten64 truncation corpus").expect("deflate64 encode failed");
        for t in 0..small.len() {
            catch(&mut r, &format!("deflate64/trunc/t{t}"), || {
                let _ = gzippy::decompress_deflate64(&small[..t]);
            });
        }
    }

    // C. gzip container: serial vs parallel state-machine identity on valid
    // streams (threads 1/2/4/8), truncation batteries on the container.
    {
        for (li, (name, data)) in payloads().iter().enumerate() {
            for level in [1u8, 6] {
                let id = format!("gzpar/p{li}c{level}");
                let enc = catch(&mut r, &id, || {
                    gzippy::compress(data, level).map_err(|e| e.to_string())
                });
                let Some(Ok(stream)) = enc else {
                    continue;
                };
                let ser = catch(&mut r, &id, || {
                    gzippy::decompress(&stream).map(|v| (true, v)).unwrap_or((false, Vec::new()))
                });
                if let Some((ok, base)) = ser {
                    if !ok {
                        r.viol(&id, format!("serial decompress rejected its own container ({name})"));
                        continue;
                    }
                    for threads in [2usize, 4, 8] {
                        let par = catch(&mut r, &id, || {
                            gzippy::decompress_with_threads(&stream, threads)
                                .map_err(|e| e.to_string())
                        });
                        match par {
                            Some(Ok(out)) if out != base => r.viol(
                                &id,
                                format!(
                                    "parallel({threads}) != serial: par_fnv={:016x} ser_fnv={:016x}",
                                    fnv1a(&out),
                                    fnv1a(&base)
                                ),
                            ),
                            _ => {}
                        }
                    }
                }
            }
        }
        // Container truncations + head bit-flips on a compact stream.
        let data = b"parallel decode identity corpus for the state machine ".repeat(4);
        let stream = gzippy::compress(&data, 6).expect("compress failed");
        for t in 0..stream.len() {
            catch(&mut r, &format!("container/trunc/t{t}"), || {
                let _ = gzippy::decompress(&stream[..t]);
            });
        }
        for pos in 0..stream.len().min(32) {
            for bit in 0..8u32 {
                let mut m = stream.clone();
                m[pos] ^= 1 << bit;
                catch(&mut r, &format!("container/flip/p{pos}x{bit}"), || {
                    let _ = gzippy::decompress(&m);
                });
            }
        }
    }

    crate::common::finish(&mut r)
}
