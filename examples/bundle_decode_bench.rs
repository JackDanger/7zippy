//! Block-granular bundle-decode schedule — adversarial prototype.
//!
//! Modes:
//!   plain   ours today: `ArchiveReader::extract_all_parallel_with_threads`
//!   blocks  prototype: flat (folder, dict-reset-block) job pool — each
//!           LZMA2 dict-reset block of each single-coder LZMA2 folder is
//!           one decodable unit (independent by LZMA2 semantics: fresh
//!           dict + window position + props at every `0xE0`/`0x01`
//!           chunk), fanned over one worker pool, largest-block-first;
//!           non-LZMA2 folders (BCJ chains, AES, …) decode whole-folder
//!           as today (the generic `decode_folder` route).
//!   check   byte-identity gate: `plain` and `blocks` must agree per
//!           member, and every member with a stored sub-stream CRC must
//!           verify.
//!
//! usage: bundle_decode_bench <archive.7z> <plain|blocks|check> [threads]

use std::sync::atomic::{AtomicUsize, Ordering};

use sevenzippy::container::{MethodId, UnpackedStreams};

#[derive(Debug)]
struct BlockRange {
    /// [start, end) byte span inside the folder's packed LZMA2 stream.
    packed_start: usize,
    packed_end: usize,
    /// Output byte span inside the folder's expected output.
    out_start: usize,
    out_len: usize,
}

#[derive(Debug)]
enum FolderMode {
    /// Single-coder LZMA2 folder with the given dict-reset block spans.
    Blocks(Vec<BlockRange>),
    /// Today's whole-folder decode route.
    Whole,
}

#[derive(Debug)]
struct FolderPlan {
    folder_idx: usize,
    mode: FolderMode,
    /// Per unbound input stream: packed span inside the packed region.
    packed_spans: Vec<(usize, usize)>,
    /// 7z-level LZMA2 props byte (dict size).
    props: Vec<u8>,
    unpack_total: usize,
    /// `(file idx, offset inside folder output, size)` per member file.
    members: Vec<(usize, usize, usize)>,
}

struct Job {
    plan: usize,
    /// `None` = whole-folder fallback, `Some(i)` = block i of the plan.
    block: Option<usize>,
    est_out: usize,
}

fn main() {
    let mut args = std::env::args().skip(1);
    let Some(arc) = args.next() else {
        eprintln!("usage: bundle_decode_bench <archive.7z> <plain|blocks|check> [threads]");
        std::process::exit(2);
    };
    let mode = args.next().unwrap_or_else(|| "check".into());
    let threads: usize = args
        .next()
        .and_then(|t| t.parse().ok())
        .unwrap_or_else(|| std::thread::available_parallelism().map_or(1, |n| n.get()));

    let bytes = std::fs::read(&arc).expect("read archive");
    let archive = sevenzippy::Archive::from_vec(bytes).expect("parse");

    match mode.as_str() {
        "plain" => {
            let t = std::time::Instant::now();
            let out = archive
                .reader()
                .extract_all_parallel_with_threads(threads)
                .expect("plain extract");
            verify_header_crcs(&archive, &out);
            report(mode, t, &out);
        }
        "blocks" => {
            let t = std::time::Instant::now();
            let out = block_schedule(&archive, threads);
            verify_header_crcs(&archive, &out);
            report(mode, t, &out);
        }
        "check" => {
            let plain = archive
                .reader()
                .extract_all_parallel_with_threads(threads)
                .expect("plain extract");
            let blocks = block_schedule(&archive, threads);
            assert_eq!(plain.len(), blocks.len(), "member count mismatch");
            for (i, ((p_name, p_bytes), (b_name, b_bytes))) in
                plain.iter().zip(blocks.iter()).enumerate()
            {
                assert_eq!(p_name, b_name, "name mismatch at member {i}");
                assert_eq!(p_bytes, b_bytes, "byte mismatch at member {i} ({p_name})");
            }
            verify_header_crcs(&archive, &plain);
            println!(
                "check ok: {} members byte-identical (plain == blocks)",
                plain.len()
            );
        }
        other => {
            eprintln!("unknown mode {other}");
            std::process::exit(2);
        }
    }
}

fn report(mode: String, t: std::time::Instant, out: &[(String, Vec<u8>)]) {
    let total: usize = out.iter().map(|(_, b)| b.len()).sum();
    eprintln!(
        "[{mode}] {} members, {} MB out in {:.2} ms",
        out.len(),
        total / (1 << 20),
        t.elapsed().as_secs_f64() * 1e3
    );
}

/// CRC gate against the header's stored sub-stream CRCs (exactly what the
/// CLI's `t` command checks: every member with a declared CRC verifies).
fn verify_header_crcs(archive: &sevenzippy::Archive, out: &[(String, Vec<u8>)]) {
    let ms = match archive.header().main_streams.as_ref() {
        Some(ms) => ms,
        None => return,
    };
    let slots = archive
        .header()
        .file_substream_slots()
        .expect("substream slots");
    for (i, (_, content)) in out.iter().enumerate() {
        let expected = slots[i].and_then(|s| ms.unpack_stream_crcs.get(s).copied().flatten());
        if let Some(c) = expected {
            assert_eq!(
                crc32fast::hash(content),
                c,
                "sub-stream CRC mismatch at member {i} ({})",
                out[i].0
            );
        }
    }
}

/// The block-granular schedule: plan per-folder blocks, fan jobs over one
/// pool, assemble folder outputs from block parts, slice members.
fn block_schedule(archive: &sevenzippy::Archive, threads: usize) -> Vec<(String, Vec<u8>)> {
    let header = archive.header();
    let ms = header
        .main_streams
        .as_ref()
        .expect("archive has main streams");

    let pack_pos = header.packed_streams.as_ref().map_or(0, |p| p.pack_pos);
    let pack_sizes: &[u64] = header
        .packed_streams
        .as_ref()
        .map_or(&[], |p| p.pack_sizes.as_slice());
    let region = archive.packed_region().unwrap_or(&[]);

    let slots = header.file_substream_slots().expect("substream slots");

    // Per folder: packed span, mode and member mapping (same fold as
    // read.rs::extract_all_grouped).
    let mut plans: Vec<FolderPlan> = Vec::with_capacity(ms.folders.len());
    let mut stream_start = pack_pos as usize;
    let mut stream_idx_base: usize = 0;
    for (folder_idx, folder) in ms.folders.iter().enumerate() {
        let mut packed_spans: Vec<(usize, usize)> = Vec::new();
        for k in 0..folder.packed_stream_indices.len() {
            let abs = stream_idx_base + k;
            let size = pack_sizes.get(abs).copied().unwrap_or(0);
            let start = stream_start;
            packed_spans.push((start, start + size as usize));
            stream_start += size as usize;
        }
        stream_idx_base += folder.packed_stream_indices.len();
        let packed_total: usize = packed_spans.iter().map(|(s, e)| e - s).sum();
        let (lzma_start, lzma_end) = packed_spans[0];
        let unpack_total: u64 = folder.unpack_sizes.iter().sum();
        let mode = if folder.coders.len() == 1
            && folder.coders[0].method_id == MethodId::lzma2()
            && packed_total > 0
        {
            let blocks =
                scan_dict_reset_blocks(&region[lzma_start..lzma_end], unpack_total as usize);
            if blocks.is_empty() {
                FolderMode::Whole
            } else {
                FolderMode::Blocks(blocks)
            }
        } else {
            FolderMode::Whole
        };
        plans.push(FolderPlan {
            folder_idx,
            mode,
            packed_spans,
            props: folder.coders[0].properties.clone(),
            unpack_total: unpack_total as usize,
            members: folder_members(ms, folder_idx, &slots),
        });
    }

    let mut jobs: Vec<Job> = Vec::new();
    for (pi, plan) in plans.iter().enumerate() {
        match &plan.mode {
            FolderMode::Blocks(blocks) if !blocks.is_empty() => {
                for (bi, b) in blocks.iter().enumerate() {
                    jobs.push(Job {
                        plan: pi,
                        block: Some(bi),
                        est_out: b.out_len,
                    });
                }
            }
            _ => jobs.push(Job {
                plan: pi,
                block: None,
                est_out: plan.unpack_total,
            }),
        }
    }
    let mut order: Vec<usize> = (0..jobs.len()).collect();
    order.sort_by_key(|&j| std::cmp::Reverse(jobs[j].est_out));

    // One pool over all jobs; workers return their own result records and
    // the parent merges (no shared mutation across the join boundary).
    type Outcome = (usize, Option<usize>, Vec<u8>);
    let next = AtomicUsize::new(0);
    let n_workers = threads.max(1).min(jobs.len().max(1));
    let outcomes: Vec<Vec<Outcome>> = std::thread::scope(|scope| {
        let mut handles = Vec::with_capacity(n_workers);
        for _ in 0..n_workers {
            handles.push(scope.spawn(|| {
                let mut done: Vec<Outcome> = Vec::new();
                loop {
                    let claim = next.fetch_add(1, Ordering::Relaxed);
                    let Some(j) = order.get(claim).map(|&o| &jobs[o]) else {
                        break;
                    };
                    let plan = &plans[j.plan];
                    match j.block {
                        Some(bi) => {
                            let FolderMode::Blocks(blocks) = &plan.mode else {
                                unreachable!("block job on a whole-folder plan");
                            };
                            let b = &blocks[bi];
                            let (ps, _pe) = plan.packed_spans[0];
                            // The block's own chunks plus a virtual LZMA2
                            // end marker: decode over the block span only.
                            let bs = ps + b.packed_start;
                            let be = ps + b.packed_end;
                            let data = region[bs..be]
                                .iter()
                                .copied()
                                .chain(std::iter::once(0x00))
                                .collect::<Vec<u8>>();
                            let out =
                                lazippier::decode::decode_7z(&data, &plan.props, b.out_len as u64)
                                    .expect("block decode");
                            assert_eq!(out.len(), b.out_len, "block {bi} output length");
                            done.push((j.plan, Some(bi), out));
                        }
                        None => {
                            let refs: Vec<&[u8]> = plan
                                .packed_spans
                                .iter()
                                .map(|&(s, e)| &region[s..e])
                                .collect();
                            let out = sevenzippy::pipeline::decode_folder(
                                &ms.folders[plan.folder_idx],
                                &refs,
                            )
                            .expect("whole-folder decode");
                            done.push((j.plan, None, out));
                        }
                    }
                }
                done
            }));
        }
        handles
            .into_iter()
            .map(|h| h.join().expect("worker"))
            .collect()
    });

    // Merge and assemble per-plan folder outputs.
    let mut block_parts: Vec<Vec<Option<Vec<u8>>>> = plans
        .iter()
        .map(|p| match &p.mode {
            FolderMode::Blocks(blocks) => vec![None; blocks.len()],
            FolderMode::Whole => Vec::new(),
        })
        .collect();
    let mut whole_parts: Vec<Option<Vec<u8>>> = (0..plans.len()).map(|_| None).collect();
    for out in &outcomes {
        for (plan_idx, block_idx, bytes) in out.clone() {
            match block_idx {
                Some(bi) => block_parts[plan_idx][bi] = Some(bytes),
                None => whole_parts[plan_idx] = Some(bytes),
            }
        }
    }

    let mut folder_out: Vec<Vec<u8>> = Vec::with_capacity(plans.len());
    for (pi, plan) in plans.iter().enumerate() {
        match &plan.mode {
            FolderMode::Blocks(blocks) => {
                let mut out = Vec::with_capacity(plan.unpack_total);
                for (bi, b) in blocks.iter().enumerate() {
                    assert_eq!(
                        b.out_start,
                        out.len(),
                        "block {bi} output offset out of order"
                    );
                    let buf = block_parts[pi][bi].as_ref().expect("missing block decode");
                    assert_eq!(buf.len(), b.out_len, "block {bi} output length");
                    out.extend_from_slice(buf);
                }
                folder_out.push(out);
            }
            FolderMode::Whole => {
                folder_out.push(whole_parts[pi].clone().expect("missing whole decode"));
            }
        }
    }

    // Members in file order (the batch route's slot semantics).
    let files = &header.files;
    let mut member_slots: Vec<Option<Vec<u8>>> = (0..archive.file_count()).map(|_| None).collect();
    for (fi, plan) in plans.iter().enumerate() {
        for &(idx, offset, size) in &plan.members {
            let out = &folder_out[fi];
            let end = offset + size;
            assert!(
                out.len() >= end,
                "folder {fi} shorter than member {idx} needs"
            );
            member_slots[idx] = Some(out[offset..end].to_vec());
        }
    }
    (0..archive.file_count())
        .map(|i| {
            (
                String::from_utf8_lossy(&files[i].name).into_owned(),
                member_slots[i].clone().unwrap_or_default(),
            )
        })
        .collect()
}

/// Members fed by folder `folder_idx` in file order.
fn folder_members(
    ms: &UnpackedStreams,
    folder_idx: usize,
    slots: &[Option<usize>],
) -> Vec<(usize, usize, usize)> {
    let mut members = Vec::new();
    for (file_idx, slot) in slots.iter().enumerate() {
        let Some(slot) = slot else { continue };
        let (f, offset) = ms.folder_offset_for_substream(*slot).expect("slot map");
        if f != folder_idx {
            continue;
        }
        let size = ms.substream_size(*slot).expect("size") as usize;
        members.push((file_idx, offset as usize, size));
    }
    members
}

/// Walk the LZMA2 chunk headers of one folder's packed stream, cutting the
/// byte spans per dict-reset block (`0xE0`/`0x01` — the same reset
/// criterion `decode_chunk_stream` applies). Chunks between resets belong
/// to the preceding block; the trailing `0x00` end marker belongs to none.
///
/// Header layout per Lzma2Dec `UpdateState`: uncompressed chunk =
/// `<1B control><2B BE size-1><payload>`; LZMA chunk =
/// `<1B control><2B BE unpack-1><2B BE pack-1>[1B props]` with props
/// present iff control & 0x40.
fn scan_dict_reset_blocks(stream: &[u8], unpack_total: usize) -> Vec<BlockRange> {
    let mut blocks = Vec::new();
    let n = stream.len();
    let mut i = 0usize;
    let mut open_start: Option<usize> = None;
    let mut out_base = 0usize;
    let mut out_pos = 0usize;
    while i < n {
        let c = stream[i];
        if c == 0x00 {
            break;
        }
        if c >= 0xE0 || c == 0x01 {
            if let Some(s) = open_start.take() {
                blocks.push(BlockRange {
                    packed_start: s,
                    packed_end: i,
                    out_start: out_base,
                    out_len: out_pos - out_base,
                });
            }
            open_start = Some(i);
            out_base = out_pos;
        }
        if c < 0x80 {
            if i + 2 >= n {
                return blocks;
            }
            let size = (((stream[i + 1] as usize) << 8) | stream[i + 2] as usize) + 1;
            out_pos += size;
            i += 3 + size;
        } else {
            let hdr_len: usize = if c & 0x40 != 0 { 6 } else { 5 };
            if i + hdr_len > n {
                return blocks;
            }
            let unpack = ((((c & 0x1F) as usize) << 16)
                | ((stream[i + 1] as usize) << 8)
                | stream[i + 2] as usize)
                + 1;
            let packed = (((stream[i + 3] as usize) << 8) | stream[i + 4] as usize) + 1;
            out_pos += unpack;
            i += hdr_len + packed;
        }
    }
    if let Some(s) = open_start {
        blocks.push(BlockRange {
            packed_start: s,
            packed_end: n,
            out_start: out_base,
            out_len: unpack_total - out_base,
        });
    }
    assert_eq!(out_pos, unpack_total, "chunk-walk output size mismatch");
    blocks
}
