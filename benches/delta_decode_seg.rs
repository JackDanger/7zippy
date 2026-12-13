//! Segment timing for the delta decode hop (mission `jza-dz-decode-1`,
//! census receipt-codecs-round9): the filter tail alone, decomposed.
//!
//! The bond-graph walk (`decode_chain` → `eval_coder`) feeds every hop an
//! owned buffer; the arms below decompose what the delta hop does with one
//! at the census distance (the lane's archives are `-m0=delta:4 -m1=lzma2`,
//! so distance 4):
//!
//! - `to_vec` — one full-stream memory copy, the hop
//!   `deltazippy::decode` folds into itself
//! - `walk_before` — `deltazippy::decode` = that copy + the transform, the
//!   shape the round-9 census measured the lane through
//! - `walk_after` — `deltazippy::decode_in_place` on the buffer the patched
//!   walk already owns: the transform alone
//! - `scalar_ref` — 7zz's `C/Delta.c::Delta_Decode` loop shape hand-ported
//!   (`data[i] += data[i - distance]`), the scalar bytes/sec the mission's
//!   rule 1 asks both brands to sit against
//!
//! The in-place arms alternate two pre-packed slots: `decode_in_place`
//! mutates its buffer, and no refresh copy may ride a timed arm — the
//! kernel itself is value-independent (branchless channel adds).
//!
//! The vendored-C 7-Zip leg of the same kernel is FFI-timed in `deltazippy`'s
//! own confidence grid on this box; the census wall rides the arm deltas
//! here. Run under the fleet bench lock:
//! `cargo bench --bench delta_decode_seg -- --noplot`

#[cfg(feature = "delta")]
use criterion::{criterion_group, criterion_main};

#[cfg(feature = "delta")]
mod seg {
    use criterion::{black_box, Criterion, Throughput};

    pub fn pseudo(len: usize, seed: u64) -> Vec<u8> {
        let mut s = seed | 1;
        (0..len)
            .map(|_| {
                s = s
                    .wrapping_mul(6_364_136_223_846_793_005)
                    .wrapping_add(1_442_695_040_888_963_407);
                (s >> 33) as u8
            })
            .collect()
    }

    /// 7zz's `C/Delta.c::Delta_Decode` inner loop, hand-ported 1:1: one
    /// serial add chain per channel, in place, no state buffer.
    pub fn scalar_delta_ref(data: &mut [u8], distance: usize) {
        for i in distance..data.len() {
            data[i] = data[i].wrapping_add(data[i - distance]);
        }
    }

    fn bench_seg(c: &mut Criterion, tag: &str, len: usize) {
        let src = pseudo(len, 0xDE17A);
        let d = 4usize; // the census delta lane's distance

        // Pre-packing runs once; the in-place arms alternate two pre-packed
        // slots so no refresh copy rides any timed arm.
        let mut slot = 0usize;
        let mut cnt = 0usize;
        let mut hops = [deltazippy::encode(&src, d), deltazippy::encode(&src, d)];
        let packed_still = hops[0].clone(); // never mutated; feeds walk_before

        let mut group = c.benchmark_group("delta_seg");
        group.throughput(Throughput::Bytes(len as u64));
        group.bench_function(format!("{tag}/walk_before"), |b| {
            b.iter(|| {
                // `deltazippy::decode` = internal `to_vec` + in-place
                // transform — the hop the round-9 census measured.
                let out = deltazippy::decode(black_box(&packed_still), d);
                black_box(&out);
            })
        });
        group.bench_function(format!("{tag}/walk_after"), |b| {
            b.iter(|| {
                let pair = black_box(&mut hops);
                let hop = &mut pair[slot & 1];
                deltazippy::decode_in_place(hop, d);
                black_box(&*hop);
                slot ^= 1;
            })
        });
        group.bench_function(format!("{tag}/to_vec"), |b| {
            b.iter(|| {
                let mut out = black_box(&packed_still).to_vec();
                // The copy's destination IS the work; a sum read keeps the
                // clone from being elided (a read-only black_box left this
                // arm at allocation-free no-op times).
                let mut sum = 0u8;
                for &b in out.iter() {
                    sum ^= b;
                }
                let cell = cnt % out.len().max(1);
                out[cell] = sum;
                black_box(&out);
                cnt = cnt.wrapping_add(1);
            })
        });
        group.bench_function(format!("{tag}/scalar_ref"), |b| {
            b.iter(|| {
                let pair = black_box(&mut hops);
                let hop = &mut pair[slot & 1];
                scalar_delta_ref(hop, d);
                black_box(&*hop);
                slot ^= 1;
            })
        });
        group.finish();
    }

    pub fn run(c: &mut Criterion) {
        // ooffice (5.9 MB) and data.json (13.6 MB) — the census's lowest and
        // highest delta-lane wall rows — at the lane's distance.
        bench_seg(c, "6m", 6 * 1024 * 1024);
        bench_seg(c, "14m", 14 * 1024 * 1024);
    }
}

#[cfg(feature = "delta")]
criterion_group!(benches, seg::run);
#[cfg(feature = "delta")]
criterion_main!(benches);

#[cfg(not(feature = "delta"))]
fn main() {
    eprintln!("the delta decode seg bench needs --features delta");
}
