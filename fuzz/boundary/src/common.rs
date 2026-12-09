//! Shared sweep scaffolding: payloads, violation reporting, panic capture.

pub struct Violation {
    pub id: String,
    pub detail: String,
}

pub struct Reporter {
    pub name: String,
    pub created: std::time::Instant,
    pub cases: u64,
    pub total_violations: u64,
    /// First few violation records, for the summary print.
    pub records: Vec<Violation>,
}

impl Reporter {
    pub fn new(name: &str) -> Self {
        Reporter {
            name: name.to_string(),
            created: std::time::Instant::now(),
            cases: 0,
            total_violations: 0,
            records: Vec::new(),
        }
    }

    pub fn viol(&mut self, id: &str, detail: impl Into<String>) {
        let detail: String = detail.into();
        self.total_violations += 1;
        eprintln!("[VIOLATION] {}/{}: {}", self.name, id, detail);
        if self.records.len() < 8 {
            self.records.push(Violation {
                id: id.to_string(),
                detail,
            });
        }
    }

    pub fn note(&self, text: &str) {
        eprintln!("[{} +{:.1}s] {}", self.name, self.created.elapsed().as_secs_f32(), text);
    }
}

pub struct SectionReport {
    pub name: String,
    pub cases: u64,
    pub violations: u64,
    pub records: Vec<Violation>,
}

pub fn finish(r: &mut Reporter) -> SectionReport {
    SectionReport {
        name: std::mem::take(&mut r.name),
        cases: r.cases,
        violations: r.total_violations,
        records: std::mem::take(&mut r.records),
    }
}

/// Run `f` with panic capture: a panic is recorded as a violation (id +
/// payload) and the sweep continues. Dev profile catches arithmetic-overflow
/// panics; release runs with `overflow-checks = true` for the same report.
pub fn catch<R>(r: &mut Reporter, id: &str, f: impl FnOnce() -> R) -> Option<R> {
    r.cases += 1;
    let id_owned = format!("{}/panic", id);
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
        Ok(v) => Some(v),
        Err(e) => {
            r.viol(&id_owned, panic_string(&e));
            None
        }
    }
}

pub fn panic_string(e: &Box<dyn std::any::Any + Send>) -> String {
    if let Some(s) = e.downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = e.downcast_ref::<String>() {
        s.clone()
    } else {
        "<non-string panic payload>".to_string()
    }
}

pub fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

/// Deterministic PRNG byte stream (xorshift64), so adversarial corpora are
/// reproducible without external crates.
pub struct Xorshift(pub u64);

impl Iterator for Xorshift {
    type Item = u8;
    fn next(&mut self) -> Option<u8> {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        Some(((x >> 24) & 0xFF) as u8)
    }
}

pub fn xorshift_bytes(n: usize) -> Vec<u8> {
    Xorshift(0x1234_5678_9abc_def0).take(n).collect()
}

/// The shared adversarial payload corpus: empty, single byte, repeats,
/// all-ones, zeros, pseudo-random, bigger text-like mass. With
/// `BOUNDARY_ONLY_SMALL=1` the >1 KiB shapes drop out (the dev-sweep pass:
/// a 16 KiB dev-profile encode is minutes; the release pass covers all
/// shapes with overflow-checks on).
pub fn payloads() -> Vec<(&'static str, Vec<u8>)> {
    let small_only = std::env::var_os("BOUNDARY_ONLY_SMALL").is_some();
    let all: Vec<(&'static str, Vec<u8>)> = vec![
        ("empty", Vec::new()),
        ("one_a", b"A".to_vec()),
        ("rep_a_120", vec![0x41u8; 120]),
        ("ones_256", vec![0xFFu8; 256]),
        ("zeros_256", vec![0u8; 256]),
        ("prng_1k", xorshift_bytes(1024)),
        ("text_16k", text_like(16 * 1024)),
    ];
    if small_only {
        return all
            .into_iter()
            .filter(|(name, data)| *name != "prng_1k" && *name != "text_16k")
            .collect();
    }
    all
}

/// Pseudo-text: repeated word-shape lines so LZ/PPM cells behave like real
/// members while staying deterministic.
pub fn text_like(n: usize) -> Vec<u8> {
    let word = b"the boundary sweep rides adversarial corpora ";
    let mut out = Vec::with_capacity(n);
    for b in std::iter::repeat(word).flatten() {
        if out.len() >= n {
            break;
        }
        out.push(*b);
    }
    out
}
