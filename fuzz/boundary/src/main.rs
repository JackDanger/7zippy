//! sevenzippy-boundary — deterministic adversarial boundary sweeps over the
//! sibling codecs' public APIs. Contract per engine: encode on benign
//! corpora must work; decode of valid streams must reproduce the input
//! byte-for-byte (and twin/parallel/IN-PLACE identity where the family
//! claims it); every decode surface must return Ok or a clean Err on any
//! mutation — never a panic (arithmetic overflow included, both dev and the
//! overflow-checks-on release profile).
//!
//! Usage: `cargo run [-q] [--release] [-- <section>...]`
//! Sections: lzma_raw lzma2 ppmd bzip2_twin gzip_blend delta lockzippy bcj
//! with no section list, all run. Exit code 1 iff any violation.

mod bcj;
mod bzip2;
mod corpus;
mod common;
mod delta;
mod gz;
mod lock;
mod lzma;
mod lzma2;
mod ppmd;

use common::SectionReport;

fn main() {
    // Overflow panics are recorded, not aborted; keep the default hook quiet.
    std::panic::set_hook(Box::new(|info| {
        eprintln!("PANIC: {info}");
    }));
    let sections: Vec<(&'static str, fn() -> SectionReport)> = vec![
        ("lzma_raw", lzma::sweep),
        ("lzma2", lzma2::sweep),
        ("ppmd", ppmd::sweep),
        ("bzip2_twin", bzip2::sweep),
        ("gzip_blend", gz::sweep),
        ("delta", delta::sweep),
        ("lockzippy", lock::sweep),
        ("bcj", bcj::sweep),
    ];
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(|s| s == "--dump-corpus").unwrap_or(false) {
        let dir = args.get(1).map(|s| s.as_str()).unwrap_or("/tmp/adv-gates/boundary-corpus");
        corpus::all(dir);
        println!("corpus dumped to {dir} ({} files)", std::fs::read_dir(dir).map(|rd| rd.count()).unwrap_or(0));
        return;
    }
    let requested: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
    let t0 = std::time::Instant::now();
    let mut total_cases: u64 = 0;
    let mut total_violations: u64 = 0;
    let mut failure = false;
    for (name, f) in &sections {
        if !requested.is_empty() && !requested.contains(name) {
            continue;
        }
        let report = f();
        total_cases += report.cases;
        total_violations += report.violations;
        if report.violations > 0 {
            failure = true;
        }
        println!(
            "SECTION {:12}: {} cases, {}",
            report.name,
            report.cases,
            if report.violations == 0 {
                "clean".to_string()
            } else {
                format!("{} VIOLATIONS", report.violations)
            }
        );
        for v in &report.records {
            println!("  - {}/{}: {}", report.name, v.id, v.detail);
        }
    }
    println!(
        "TOTAL: {} cases in {:.1}s, {} violations — {}",
        total_cases,
        t0.elapsed().as_secs_f32(),
        total_violations,
        if failure { "BROKEN" } else { "CLEAN" }
    );
    if failure {
        std::process::exit(1);
    }
}
