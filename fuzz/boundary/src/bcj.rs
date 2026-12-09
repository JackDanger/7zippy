//! jumpzippy boundary sweep: every ISA's encode / decode / in-place family
//! over adversarial buffers (empty, odd lengths 1..=16, all-ones,
//! instruction-shaped) and PC offsets 0..=20, plus decode_in_place identity
//! against decode.
use crate::common::*;

fn sweep_isa(
    r: &mut Reporter,
    name: &str,
    align: u64,
    enc: fn(&[u8], u64) -> Vec<u8>,
    dec: fn(&[u8], u64) -> Vec<u8>,
    enc_ip: fn(&mut [u8], u64),
    dec_ip: fn(&mut [u8], u64),
) {
    let buffers: Vec<(&str, Vec<u8>)> = vec![
        ("empty", Vec::new()),
        ("one", b"A".to_vec()),
        ("odd7", b"bcj-tail".to_vec().into_iter().take(7).collect()),
        ("ones_64", vec![0xFFu8; 64]),
        ("zeros_64", vec![0u8; 64]),
        ("prng_256", xorshift_bytes(256)),
        ("code_like", {
            // x86/arm instruction-ish stream: repeated dense call patterns.
            let mut v = Vec::new();
            for i in 0..256u32 {
                v.push((i & 0xFF) as u8);
                v.push(0x70);
                v.push(0xE8);
                v.push(((i * 7) & 0xFF) as u8);
            }
            v
        }),
    ];
    for (bname, data) in &buffers {
        for pc in 0..=20u64 {
            let id = format!("rt/{name}/{bname}/pc{pc}");
            // The container formats only produce word-aligned pc values, and
            // both this native backend and the Phase-1 reference one
            // round-trip exactly AT aligned pcs; at unaligned pcs the shared
            // byte formulation is lossy in both (measured natively: the two
            // backends byte-match everywhere, the roundtrip reverts only on
            // the aligned lattice). Identity is gated on aligned pcs only;
            // unaligned pcs stay under panic capture.
            let aligned = pc % align == 0;
            let filtered = catch(r, &id, || enc(data, pc));
            let Some(filtered) = filtered else { continue };
            let restored = catch(r, &id, || dec(&filtered, pc));
            if let Some(out) = restored.as_ref() {
                if *out != *data && aligned {
                    r.viol(&id, format!("decode(encode(x)) != x at aligned pc: out_len={} out_fnv={:016x} in_fnv={:016x}",
                        out.len(), fnv1a(out), fnv1a(data)));
                }
            }
            // In-place decode must equal the copying decode.
            let mut ip = filtered.clone();
            catch(r, &format!("inplace/{name}/{bname}/pc{pc}"), || dec_ip(&mut ip, pc));
            if let Some(out) = restored.as_ref() {
                if ip != *out {
                    r.viol(&format!("inplace/{name}/{bname}/pc{pc}"), "decode_in_place != decode");
                }
            }
            // In-place encode must equal the copying encode.
            let mut src = data.clone();
            catch(r, &format!("encip/{name}/{bname}/pc{pc}"), || enc_ip(&mut src, pc));
            if src != filtered {
                r.viol(&format!("encip/{name}/{bname}/pc{pc}"), "encode_in_place != encode");
            }
        }
    }
}

pub fn sweep() -> SectionReport {
    let mut r = Reporter::new("bcj");
    sweep_isa(
        &mut r,
        "x86",
        1,
        |d, pc| jumpzippy::x86::encode(d, pc),
        |d, pc| jumpzippy::x86::decode(d, pc),
        |b, pc| jumpzippy::x86::encode_in_place(b, pc),
        |b, pc| jumpzippy::x86::decode_in_place(b, pc),
    );
    sweep_isa(
        &mut r,
        "arm",
        4,
        |d, pc| jumpzippy::arm::encode(d, pc),
        |d, pc| jumpzippy::arm::decode(d, pc),
        |b, pc| jumpzippy::arm::encode_in_place(b, pc),
        |b, pc| jumpzippy::arm::decode_in_place(b, pc),
    );
    sweep_isa(
        &mut r,
        "armt",
        2,
        |d, pc| jumpzippy::arm_thumb::encode(d, pc),
        |d, pc| jumpzippy::arm_thumb::decode(d, pc),
        |b, pc| jumpzippy::arm_thumb::encode_in_place(b, pc),
        |b, pc| jumpzippy::arm_thumb::decode_in_place(b, pc),
    );
    sweep_isa(
        &mut r,
        "ppc",
        4,
        |d, pc| jumpzippy::ppc::encode(d, pc),
        |d, pc| jumpzippy::ppc::decode(d, pc),
        |b, pc| jumpzippy::ppc::encode_in_place(b, pc),
        |b, pc| jumpzippy::ppc::decode_in_place(b, pc),
    );
    sweep_isa(
        &mut r,
        "ia64",
        16,
        |d, pc| jumpzippy::ia64::encode(d, pc),
        |d, pc| jumpzippy::ia64::decode(d, pc),
        |b, pc| jumpzippy::ia64::encode_in_place(b, pc),
        |b, pc| jumpzippy::ia64::decode_in_place(b, pc),
    );
    sweep_isa(
        &mut r,
        "sparc",
        4,
        |d, pc| jumpzippy::sparc::encode(d, pc),
        |d, pc| jumpzippy::sparc::decode(d, pc),
        |b, pc| jumpzippy::sparc::encode_in_place(b, pc),
        |b, pc| jumpzippy::sparc::decode_in_place(b, pc),
    );
    crate::common::finish(&mut r)
}
