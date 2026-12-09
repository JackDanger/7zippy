//! Scan a .7z archive's folder layout and LZMA2 dict-reset chunk structure.
//!
//! Tells the bundle-decode story per folder:
//!   folders, per-folder packed/unpack sizes, LZMA2 chunk count,
//!   dict-reset block count (= the intra-folder fan-out width LZMA2 block
//!   MT decode can use: Lzma2DecMt parallelizes per dict-reset block
//!   group; per C/Lzma2Dec.c a NEW BLOCK starts at control >= 0xE0 or
//!   uncompressed control == 1),
//!   and the largest dict-reset block's unpack size (the tail bound for
//!   that schedule).

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let Some(path) = args.pop() else {
        eprintln!("usage: bundle_scan <archive.7z>");
        std::process::exit(2);
    };
    let bytes = std::fs::read(&path).expect("read archive");
    let archive = sevenzippy::Archive::from_vec(bytes).expect("parse");
    let hdr = archive.header();

    let pack_pos = hdr
        .packed_streams
        .as_ref()
        .map_or(0usize, |p| p.pack_pos as usize);
    let pack_sizes: &[u64] = hdr
        .packed_streams
        .as_ref()
        .map_or(&[][..], |p| p.pack_sizes.as_slice());

    let ms = match hdr.main_streams.as_ref() {
        Some(ms) => ms,
        None => {
            println!("no main streams ({path})");
            return;
        }
    };

    let region = archive.packed_region().unwrap_or(&[]);
    println!(
        "archive {path}: {} files, {} folders, {} packed streams, packed region {} B",
        archive.file_count(),
        ms.folders.len(),
        pack_sizes.len(),
        region.len()
    );

    let mut stream_start = pack_pos as usize;
    let mut stream_idx_base: usize = 0;
    let mut total_chunks = 0usize;
    let mut total_blocks = 0usize;
    for (fi, folder) in ms.folders.iter().enumerate() {
        // Packed-stream indices are local (0..) per folder in our writer's
        // shape; the global stream is the running base (the same rule
        // read.rs::packed_slices_for_folder applies). Advance a running
        // offset through the pack_sizes table in folder order.
        let local_count = folder.packed_stream_indices.len();
        let mut in_size = 0u64;
        for k in 0..local_count {
            in_size += pack_sizes.get(stream_idx_base + k).copied().unwrap_or(0);
        }
        let un_size: u64 = folder.unpack_sizes.iter().sum();
        if folder.coders.len() != 1 {
            println!(
                "folder {fi}: packed {in_size} B, unpack {un_size} B, {} coders — chunk walk skipped",
                folder.coders.len()
            );
            stream_start += in_size as usize;
            continue;
        }
        let mut st = FolderStats::default();
        st.scan_lzma2(&region[stream_start..(stream_start + in_size as usize).min(region.len())]);
        println!(
            "folder {fi}: packed {in_size} B, unpack {un_size} B, lzma2 chunks {}, \
             dict-reset blocks {}, biggest block unpack {} B",
            st.chunks, st.reset_blocks, st.max_block_unpack
        );
        total_chunks += st.chunks;
        total_blocks += st.reset_blocks;
        stream_start += in_size as usize;
        stream_idx_base += local_count;
    }
    println!("TOTAL: lzma2 chunks {total_chunks}, dict-reset blocks {total_blocks}");
}

#[derive(Default)]
struct FolderStats {
    chunks: usize,
    reset_blocks: usize,
    max_block_unpack: u64,
    block_unpack: u64,
}

/// Walk LZMA2 chunk headers (control byte layout per Lzma2Dec.c
/// `Lzma2Dec_UpdateState`): uncompressed chunk = control < 0x80 followed by
/// 2 B BE unpack-size-1; lzma chunk = control & 0x80 followed by 2 B BE
/// unpack-1, 2 B BE pack-1, props byte iff control & 0x40.
/// Dict-reset boundary = control >= 0xE0 or uncompressed control == 1.
impl FolderStats {
    fn scan_lzma2(&mut self, s: &[u8]) {
        let n = s.len();
        let mut i = 0usize;
        while i < n {
            let c = s[i];
            if c == 0 {
                break;
            }
            if c < 0x80 {
                if i + 2 >= n {
                    break;
                }
                let un = (((s[i + 1] as u64) << 8) | s[i + 2] as u64) + 1;
                i += 3 + un as usize;
                self.chunks += 1;
                if c == 1 {
                    self.reset_blocks += 1;
                    self.block_unpack = 0;
                }
                self.block_unpack += un;
            } else {
                let hdr_len: usize = if c & 0x40 != 0 { 6 } else { 5 };
                if i + hdr_len > n {
                    break;
                }
                let un =
                    ((((c & 0x1F) as u64) << 16) | ((s[i + 1] as u64) << 8) | s[i + 2] as u64) + 1;
                let packed = (((s[i + 3] as u64) << 8) | s[i + 4] as u64) + 1;
                i += hdr_len + packed as usize;
                self.chunks += 1;
                if c >= 0xE0 {
                    self.reset_blocks += 1;
                    self.block_unpack = 0;
                }
                self.block_unpack += un;
            }
            if self.block_unpack > self.max_block_unpack {
                self.max_block_unpack = self.block_unpack;
            }
        }
    }
}
