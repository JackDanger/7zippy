//! Boundary-corpus dump: writes the sweep's adversarial candidates out in
//! the exact input layout each matching fuzz target expects, so a bounded
//! libFuzzer replay (`cargo fuzz run <target> <dir> -- -runs=0`) drives the
//! ASAN-configured public API over every same candidate the sweep checked.

use std::fs;
use std::path::Path;

use crate::common::payloads;

fn write(dir: &str, name: &str, bytes: impl AsRef<[u8]>) {
    let path = Path::new(dir).join(name);
    fs::create_dir_all(path.parent().unwrap()).expect("mkdir");
    fs::write(&path, bytes.as_ref()).expect("write corpus file");
}

/// lazippy raw streams + mutations, in `fuzz_lzma_stream`'s layout
/// (13-byte .lzma header verbatim — the target rebuilds the same shape).
pub fn lzma(out: &str) {
    for (li, (_, data)) in payloads().iter().enumerate() {
        if data.len() > 256 + 1 {
            continue;
        }
        let sized = crate::lzma::encode_for_corpus(data, 3, 0, 2, 8 << 20, Some(data.len() as u64));
        write(out, &format!("lzma_raw/p{li}_sized.lzma"), &sized);
        for t in 0..sized.len().min(64) {
            write(out, &format!("lzma_raw/p{li}_sized_t{t}.lzma"), &sized[..t]);
        }
        let marker = crate::lzma::encode_for_corpus(data, 3, 0, 2, 8 << 20, None);
        write(out, &format!("lzma_raw/p{li}_marker.lzma"), &marker);
        for t in 0..marker.len().min(64) {
            write(out, &format!("lzma_raw/p{li}_marker_t{t}.lzma"), &marker[..t]);
        }
    }
    // One props-byte and header-flip class per position on a fixed fixture.
    let data = vec![0x41u8; 120];
    let sized = crate::lzma::encode_for_corpus(&data, 3, 0, 2, 8 << 20, Some(data.len() as u64));
    for props in [0u8, 1, 40, 60, 90, 92, 94, 150, 224, 255] {
        let mut m = sized.clone();
        m[0] = props;
        write(out, &format!("lzma_raw/props_{props}.lzma"), &m);
    }
    for byte in [0usize, 5] {
        for bit in [0u32, 3, 7] {
            let mut m = sized.clone();
            m[byte] ^= 1 << bit;
            write(out, &format!("lzma_raw/flip_b{byte}x{bit}.lzma"), &m);
        }
    }
}

/// xzippy streams + truncations, in `fuzz_lzma2_chunks`'s layout
/// ([props byte][size LE32][stream]).
pub fn lzma2(out: &str) {
    for (li, (_, data)) in payloads().iter().enumerate() {
        if data.len() > 4096 {
            continue;
        }
        let (props, stream) =
            crate::lzma2::encode_for_corpus(data, 64 * 1024);
        let head = [props.as_slice(), &(data.len() as u32).to_le_bytes()].concat();
        write(out, &format!("lzma2/p{li}.bin"), &[head.as_slice(), stream.as_slice()].concat());
        for t in 0..stream.len().min(48) {
            write(
                out,
                &format!("lzma2/p{li}_t{t}.bin"),
                [head.as_slice(), &stream[..t]].concat(),
            );
        }
        for head_idx in 0..stream.len().min(4) {
            let mut m = stream.clone();
            m[head_idx] ^= 0x10;
            write(out, &format!("lzma2/p{li}_flip{head_idx}.bin"), [head.as_slice(), m.as_slice()].concat());
        }
    }
}

/// The codec surfaces' shared corpus, in `fuzz_codec_streams`'s layout
/// ([surface byte][stream...]) for surfaces ppmd(0) / bzip2(1) /
/// deflate(2) / deflate64(3).
pub fn codecs(out: &str) {
    for (li, (_, data)) in payloads().iter().enumerate() {
        if data.len() > 4096 + 1 {
            continue;
        }
        // ppmd: byte1 props (order 6, mem 1MiB rung), bytes2..6 claimed.
        if let Ok(stream) = pippyzippy::encode(data, 6, 1 << 20) {
            let head = [vec![0u8, 0x86].as_slice(), &(data.len() as u32).to_le_bytes()].concat();
            write(out, &format!("ppmd/p{li}.bin"), [head.as_slice(), stream.as_slice()].concat());
            for t in 0..stream.len().min(32) {
                write(out, &format!("ppmd/p{li}_t{t}.bin"), [head.as_slice(), &stream[..t]].concat());
            }
        }
        if let Ok(stream) = bzippy2::encode(data, 5) {
            write(out, &format!("bzip2/p{li}.bin"), [&[1u8], stream.as_slice()].concat());
            for t in 0..stream.len().min(32) {
                write(out, &format!("bzip2/p{li}_t{t}.bin"), [&[1u8], &stream[..t]].concat());
            }
        }
        if let Ok(stream) = gzippy::compress_raw(data, 6) {
            write(out, &format!("deflate/p{li}.bin"), [&[2u8], stream.as_slice()].concat());
            for t in 0..stream.len().min(32) {
                write(out, &format!("deflate/p{li}_t{t}.bin"), [&[2u8], &stream[..t]].concat());
            }
        }
        if let Ok(stream) = gzippy::compress_deflate64(data) {
            write(out, &format!("deflate64/p{li}.bin"), [&[3u8], stream.as_slice()].concat());
            for t in 0..stream.len().min(32) {
                write(out, &format!("deflate64/p{li}_t{t}.bin"), [&[3u8], &stream[..t]].concat());
            }
        }
    }
}

pub fn all(out: &str) {
    lzma(out);
    lzma2(out);
    codecs(out);
}
