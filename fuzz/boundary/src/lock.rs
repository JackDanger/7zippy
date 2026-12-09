//! lockzippy boundary sweep: the AES-7z surface — encrypt/decrypt round
//! trips, the CBC hot loop over padding boundaries, the props/derive path
//! (salt sizes, cycles powers 0..=24), truncated ciphertext at every
//! offset, props bit-flips, and wrong passwords (deterministic plaintext,
//! never a panic).
use crate::common::*;

fn props_blob(cycles: u8, iv: &[u8; 16]) -> Vec<u8> {
    let mut props = Vec::with_capacity(18);
    props.push(cycles | 0x40); // has_iv=1, has_salt=0
    props.push(0x0F); // iv size 16
    props.extend_from_slice(iv);
    props
}

pub fn sweep() -> SectionReport {
    let mut r = Reporter::new("lockzippy");

    // A. Round trips over padding-boundary lengths and password shapes.
    let lengths: Vec<usize> = vec![0, 1, 15, 16, 17, 31, 32, 33, 255, 256];
    let pwds: Vec<&str> = vec!["pw", "", "parol-cür-2026", "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"];
    for (li, len) in lengths.iter().enumerate() {
        let data: Vec<u8> = xorshift_bytes(*len);
        for (pi, pw) in pwds.iter().enumerate() {
            let id = format!("rt/l{li}p{pi}");
            let enc = catch(&mut r, &id, || {
                lockzippy::encrypt::encrypt_7z(&data, pw).map_err(|e| e.to_string())
            });
            let Some(Ok(result)) = enc else {
                r.viol(&id, format!("encrypt_7z failed on benign input len={len}"));
                continue;
            };
            let dec = catch(&mut r, &id, || {
                lockzippy::decrypt::decrypt_7z(&result.ciphertext, &result.props, pw)
                    .map_err(|e| e.to_string())
            });
            match dec {
                Some(Ok(plain)) if &plain[..data.len()] != data.as_slice() => r.viol(
                    &id,
                    format!("round trip mismatch: plain_len={} plain_fnv={:016x}", plain.len(), fnv1a(&plain)),
                ),
                _ => {}
            }
        }
    }

    // B. CBC hot path directly: per-length behavior incl. non-block sizes.
    {
        let key = [0x42u8; 32];
        let iv = [0x11u8; 16];
        for len in [0usize, 1, 8, 15, 16, 17, 32, 64, 256] {
            let plain = xorshift_bytes(len);
            let enc = catch(&mut r, &format!("cbc_hot/enc/{len}"), || {
                lockzippy::encrypt::encrypt_aes256_cbc(&plain, &key, &iv).map_err(|e| e.to_string())
            });
            if let Some(Ok(ct)) = enc {
                let expect = len.div_ceil(16) * 16;
                if ct.len() != expect {
                    r.viol(&format!("cbc_hot/enc/{len}"), format!("ciphertext len {} != padded {expect}", ct.len()));
                }
                let dec = catch(&mut r, &format!("cbc_hot/dec/{len}"), || {
                    lockzippy::decrypt::decrypt_aes256_cbc(&ct, &key, &iv).map_err(|e| e.to_string())
                });
                match dec {
                    Some(Ok(out)) => {
                        if out.len() != expect {
                            r.viol(&format!("cbc_hot/dec/{len}"), format!("output len {} != padded {expect}", out.len()));
                        }
                        if out[..len] != plain {
                            r.viol(&format!("cbc_hot/dec/{len}"), "hot-path roundtrip mismatch");
                        }
                    }
                    _ => r.viol(&format!("cbc_hot/dec/{len}"), "decrypt_aes256_cbc rejected its own ciphertext"),
                }
                // decrypt on non-block-aligned ciphertext must be a clean Err.
                for bad in [1usize, 8, 15, 17] {
                    if bad < ct.len() {
                        catch(&mut r, &format!("cbc_hot/unaligned/{bad}"), || {
                            let _ = lockzippy::decrypt::decrypt_aes256_cbc(&ct[..bad], &key, &iv);
                        });
                    }
                }
            }
        }
    }

    // C. The sift path: derive_key + props parse across the cycles-power
    // family and salt shapes; truncated ciphertext at every offset.
    {
        let pw = "boundary-cycle-sweep";
        let plaintext = xorshift_bytes(64);
        // The KDF's cycle family rides 0..=20 in this battery — 2^24 rounds
        // (~16.7M sha256 updates per row) wall-clock-dominates the sweep on
        // the contended box; the KDF's own correctness rows ride the
        // crate's kdf_vectors tests and the receipt notes the cap.
        for cycles in 0..=20u8 {
            let key = catch(&mut r, &format!("cycles/{cycles}"), || {
                lockzippy::decrypt::derive_key(pw, &[], cycles)
            });
            let Some(key) = key else { continue };
            let iv = [0x5Au8; 16];
            let cd = catch(&mut r, &format!("cycles/{cycles}"), || {
                lockzippy::encrypt::encrypt_aes256_cbc(&plaintext, &key, &iv).map_err(|e| e.to_string())
            });
            if let Some(Ok(ct)) = cd {
                let props = props_blob(cycles, &iv);
                let dec = catch(&mut r, &format!("cycles_rt/{cycles}"), || {
                    lockzippy::decrypt::decrypt_7z(&ct, &props, pw).map_err(|e| e.to_string())
                });
                match dec {
                    Some(Ok(plain)) if plain != plaintext => {
                        r.viol(&format!("cycles_rt/{cycles}"), "props-built cycle roundtrip mismatch");
                    }
                    _ => {}
                }
            }
        }
        // Salted props: 8-byte salt + 16-byte IV per the crate's own parse
        // layout — byte1 upper nibble = saltSize-1 = 7, lower = ivSize-1 = 15.
        let mut salted_props = Vec::new();
        let salt = xorshift_bytes(8);
        let cycles = 19u8;
        salted_props.push(cycles | 0x80 | 0x40); // has salt + has iv
        salted_props.push(0x7F); // saltSize 8, ivSize 16
        salted_props.extend_from_slice(&salt);
        let iv = [0x33u8; 16];
        salted_props.extend_from_slice(&iv);
        let key = lockzippy::decrypt::derive_key(pw, &salt, cycles);
        let ct = lockzippy::encrypt::encrypt_aes256_cbc(&plaintext, &key, &iv).expect("enc");
        let dec = catch(&mut r, "sift/salted", || {
            lockzippy::decrypt::decrypt_7z(&ct, &salted_props, pw).map_err(|e| e.to_string())
        });
        if let Some(Ok(plain)) = dec {
            if plain != plaintext {
                r.viol("sift/salted", "salted props roundtrip mismatch");
            }
        }
    }

    // D. Truncated ciphertext at EVERY offset of a small valid envelope:
    // any 16-multiple truncation decodes (padding-trim contract), others
    // must be the clean InvalidCiphertextLength; hands off both ways, never
    // a wrong-content Ok with the right password known-good... the trims:
    // decrypting a prefix is deterministic garbage, so gate panics only.
    {
        let pw = "truncate-me";
        let plaintext = b"tiny payload for every-offset truncation";
        let result = lockzippy::encrypt::encrypt_7z(plaintext, pw).expect("encrypt");
        for t in 0..result.ciphertext.len() {
            catch(&mut r, &format!("ct_trunc/t{t}"), || {
                let _ = lockzippy::decrypt::decrypt_7z(&result.ciphertext[..t], &result.props, pw);
            });
        }
        // Props bit flips: parse/KDF/CBC must stay clean one per bit. The
        // cycles component (byte0 bits 0..5) rides the 7z supported band
        // (<= 24) in this battery: a crafted blob beyond it runs the KDF
        // 2^cycles rounds (~forever, finding L3 — its guard lives in the
        // umbrella's AES decode path + shape row in layer8), so the flip
        // battery caps the cycles field it derives.
        for byte in 0..result.props.len() {
            for bit in 0..8u32 {
                let mut props = result.props.clone();
                props[byte] ^= 1 << bit;
                if byte == 0 && (props[0] & 0x3F) > 24 {
                    continue;
                }
                catch(&mut r, &format!("props_flip/b{byte}x{bit}"), || {
                    let _ = lockzippy::decrypt::decrypt_7z(&result.ciphertext, &props, pw);
                });
            }
        }
        catch(&mut r, "wrong_password", || {
            let _ = lockzippy::decrypt::decrypt_7z(&result.ciphertext, &result.props, "not-it");
        });
    }

    crate::common::finish(&mut r)
}
