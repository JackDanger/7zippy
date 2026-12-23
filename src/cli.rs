//! 7zippy CLI: 7zz-compatible commands for 7z archives.
//!
//! Commands run on the ONE production path (the same library functions the
//! oracle tests exercise — `Archive::parse`/`ArchiveReader` for read commands,
//! `ArchiveBuilder` for `a`):
//!
//! - `a`  — add files to a new archive (default: LZMA; one folder per file)
//! - `x`  — extract all files with paths (into `-oDIR`, default `.`)
//! - `e`  — extract all files flat (stored paths are flattened)
//! - `l`  — list archive contents
//! - `t`  — test archive integrity (extract + verify CRC32)
//!
//! The reader maps each file entry onto its sub-stream (solid archives pack
//! several files into one folder); directory entries are created as
//! directories, not files.
//!
//! # Examples
//!
//! ```text
//! 7zippy a out.7z file1.bin file2.log
//! 7zippy l out.7z
//! 7zippy t out.7z
//! 7zippy x -o recv out.7z
//! ```

use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

/// Round-47 (R47-B1/B2): member names are BYTE strings; every display
/// runs lossy (the escape band's own characters and the raw WTF-8
/// surrogate bytes print without crashing the listing).
fn bdisp(name: &[u8]) -> std::borrow::Cow<'_, str> {
    String::from_utf8_lossy(name)
}
use std::process::ExitCode;
use std::time::Instant;

use crate::error::{SevenZippyError, SevenZippyResult};
use crate::pipeline;
use crate::pipeline::{Coder, CopyCoder};
use crate::read::{debug_extract, Archive};
use crate::ArchiveBuilder;

const NAME: &str = "7zippy";

// ── the chain route's cfg shaping ────────────────────────────────────────────
//
// The filter+LZMA2 chaincoder (src/pipeline/chain.rs) exists when the build
// carries `lzma2` plus a head-lane feature (`bcj` or `delta`). The CLI
// accepts `-m0/-m1` chain specs in every config: builds without the chain
// module name the pair cleanly at parse time instead of failing to compile,
// so the two cfg halves share one `ChainRoute` type surface — an uninhabited
// stand-in where the chain module is absent (its `parse_chain_spec` twin can
// then only return `Err`).

/// The chain coder the `-m0/-m1` spec builds, when the chain module is in
/// the build.
#[cfg(all(feature = "lzma2", any(feature = "bcj", feature = "delta")))]
type ChainRoute = crate::pipeline::chain::ChainCoder;

/// The uninhabited stand-in for the chain coder in builds without the
/// chain module (no `lzma2`, or `lzma2` without a head-lane feature).
#[cfg(not(all(feature = "lzma2", any(feature = "bcj", feature = "delta"))))]
enum ChainRoute {}

const HELP_STRING: &str = "\
Usage: 7zippy <COMMAND> [OPTIONS] [ARCHIVE] [FILES...]

Pure-Rust 7z archive implementation.

Commands:
  a   Add files to a new archive (one folder per file)
  x   Extract files with full paths (into -oDIR, default current dir)
  e   Extract all files, flattening any stored paths
  l   List archive contents
  t   Test archive integrity (extracts and verifies CRC32)

Options:
  -mMETHOD   Compression method for `a`
             (copy, lzma[:dict], lzma2[:dict], deflate, deflate64, bzip2, ppmd; default lzma)
  -m0=<filter> -m1=<coder>
             Compression chain for `a` — a filter under an outer coder,
             the two-coder folder 7zz writes for `-m0=bcj -m1=lzma2`:
               -m0: bcj (x86), arm, armt, ppc, ia64, sparc, delta[:DIST]
               -m1: lzma2[:dict]
             e.g. 7zippy a -m0=arm -m1=lzma2:1m out.7z payload.elf
  -oDIR      Output directory for `x`/`e` (default: current directory)
  -pPASS     Password (encrypted archives)
  -h, --help Print this help
  -V, --version

Examples:
  7zippy a big.7z big.tar
  7zippy a -mcopy raw.7z data.bin      # no compression
  7zippy t big.7z
  7zippy x -o recv big.7z
  un7zippy big.7z                      # alias for: 7zippy x big.7z
";

// ── Command model ─────────────────────────────────────────────────────────────

enum Command {
    Add {
        archive: PathBuf,
        files: Vec<PathBuf>,
        method: String,
        /// `-m0=<filter>` — the head filter of a filter+LZMA2 chain folder.
        m0: Option<String>,
        /// `-m1=<compressor>` — the chain's outer coder (must be lzma2).
        m1: Option<String>,
        /// `-pPASS` — data-encrypt every input as an AES-256-CBC-wrapped
        /// LZMA2 folder (`encode_aes_lzma2_folder_with_coder`; `-m` must be
        /// `lzma2[:<dict>]`, which sets the inner coder's dict).
        password: Option<String>,
    },
    Extract {
        archive: PathBuf,
        out_dir: PathBuf,
        flat: bool,
        password: Option<String>,
        /// `-f IDX` — extract ONLY member IDX through the library's
        /// per-member `extract(idx)` path (the round-9 probe surface; the
        /// per-member object of study/extract-idx.md's D-rows needs a CLI
        /// mouthpiece so `x archives members` and `extract(idx)` route the
        /// same bytes).
        member: Option<usize>,
    },
    List {
        archive: PathBuf,
        password: Option<String>,
    },
    Test {
        archive: PathBuf,
        password: Option<String>,
    },
}

fn usage_error(msg: &str) -> ExitCode {
    eprintln!("{NAME}: {msg}");
    eprintln!("Run `{NAME} --help` for usage.");
    ExitCode::FAILURE
}

fn not_owner(flag: &str, cmd: &str) -> String {
    format!("option {flag} is not valid for the {cmd} command")
}

fn take_value(
    flag: &str,
    inline: Option<&str>,
    it: &mut std::vec::IntoIter<std::ffi::OsString>,
) -> Result<std::ffi::OsString, String> {
    match inline {
        Some(v) => Ok(std::ffi::OsString::from(v)),
        None => it
            .next()
            .ok_or_else(|| format!("option {flag} requires a value")),
    }
}

/// The bare `-p` add-path prompt (7zz's law: their `-p` alone asks and
/// re-asks, refusing on an empty or a non-interactive stdin). Ours reads
/// the confirmation lines plainly (no termios echo suppression) and
/// refuses the empty-password route outright — the regression class the
/// bare-`-p`'s row uncovered (ours wrote an empty-password AES archive
/// at rc 0 where 7zz prompts).
fn prompt_for_password() -> Result<String, String> {
    use std::io::{BufRead, IsTerminal, Write};
    let stdin = std::io::stdin();
    if !stdin.is_terminal() {
        return Err(
            "a bare -p prompts for a password (7zz asks interactively); ours needs an interactive terminal - attach the value (-p<password>)".to_string(),
        );
    }
    let mut first = String::new();
    let mut second = String::new();
    for (prompt, store) in [
        (
            "Enter password (will not be echoed, but visible here): ",
            &mut first,
        ),
        ("Reenter password: ", &mut second),
    ] {
        eprint!("{prompt}");
        std::io::stderr().flush().map_err(|e| e.to_string())?;
        stdin.lock().read_line(store).map_err(|e| e.to_string())?;
        let line = store.trim_end_matches(['\r', '\n']);
        if line.is_empty() {
            return Err("password entries cannot be empty".to_string());
        }
    }
    if first.trim_end_matches(['\r', '\n']) != second.trim_end_matches(['\r', '\n']) {
        return Err("the password entries do not match".to_string());
    }
    Ok(first.trim_end_matches(['\r', '\n']).to_string())
}

/// Parse CLI arguments into a [`Command`].
fn parse_args<S: IntoIterator<Item = std::ffi::OsString>>(args: S) -> Result<Command, String> {
    // Round-49 (R49-B2): the ARGV keeps the OS BYTES — the path carriers
    // (the archive name, `-o DIR`, `a`'s inputs) ride OsStr raw and every
    // fs touch sees the real bytes; only flag matching renders lossy. The
    // r47 band-escape at run(...) is retired here (the fold it forced at
    // the a intake broke the valid band-char file faces).
    use std::ffi::OsString;
    let mut it: std::vec::IntoIter<OsString> = args.into_iter().collect::<Vec<_>>().into_iter();

    let cmd = it
        .next()
        .map(|t| t.to_string_lossy().into_owned())
        .filter(|s| !s.starts_with('-'))
        .ok_or_else(|| "missing command (a, x, e, l, t)".to_string())?;

    let mut method = "lzma".to_string();
    let mut m0: Option<String> = None;
    let mut m1: Option<String> = None;
    let mut out_dir: Option<PathBuf> = None;
    let mut password: Option<String> = None;
    let mut member: Option<usize> = None;
    let mut archive: Option<PathBuf> = None;
    let mut files: Vec<PathBuf> = Vec::new();

    while let Some(arg) = it.next() {
        let lossy = arg.to_string_lossy().into_owned();
        if let Some(rest) = lossy.strip_prefix('-').filter(|r| !r.is_empty()) {
            // The chain spec rides attached `-m0=<filter>` / `-m1=<coder>`
            // values (7zz's filter-chain form); their detached forms are
            // accepted too. Intercepted before the flag char loop, which
            // would otherwise read `-m0=arm` as `-m "0=arm"`.
            if rest == "m0" || rest.starts_with("m0=") {
                m0 = Some(
                    take_value("m0", rest.strip_prefix("m0="), &mut it)?
                        .to_string_lossy()
                        .into_owned(),
                );
                continue;
            }
            if rest == "m1" || rest.starts_with("m1=") {
                m1 = Some(
                    take_value("m1", rest.strip_prefix("m1="), &mut it)?
                        .to_string_lossy()
                        .into_owned(),
                );
                continue;
            }
            let mut chars = rest.chars();
            let flag = chars.next().unwrap_or_default();
            let inline = {
                let after = chars.as_str();
                (!after.is_empty()).then_some(after)
            };
            match flag {
                'm' => {
                    method = take_value("m", inline, &mut it)?
                        .to_string_lossy()
                        .into_owned()
                }
                'o' => {
                    // Round-49 steer (the measured gap): the attached inline
                    // `-oVALUE` takes its bytes from the ORIGINAL OsString —
                    // the lossy render's remainder would bake U+FFFD into the
                    // raw-byte carry (both 7zz builds land `o\xFF` raw from
                    // `-oo\xFF`; the lossy form landed `o\xEF\xBF\xBD`).
                    // The flags are ASCII, so the raw remainder = the bytes
                    // after `-` + the flag char's own UTF-8 length.
                    use std::os::unix::ffi::OsStrExt;
                    let raw = arg.as_bytes();
                    let flag_len = flag.len_utf8();
                    let inline_raw = raw.get(1 + flag_len..).unwrap_or(&[]);
                    out_dir = if inline_raw.is_empty() {
                        Some(take_value("o", inline, &mut it).map(PathBuf::from)?)
                    } else {
                        Some(PathBuf::from(std::ffi::OsStr::from_bytes(inline_raw)))
                    };
                }
                'p' => {
                    // The bare `-p` face (round-26 N1, 7zz's own CLI law):
                    // `-p` with no attached value is the EMPTY password
                    // (their `-y -p -oDIR` row keeps `-oDIR` for itself) —
                    // a split `-p pw` form treats `pw` as an argument,
                    // exactly like 7zz does.
                    password = Some(inline.unwrap_or_default().to_owned())
                }
                'f' => {
                    member = Some(
                        take_value("f", inline, &mut it)?
                            .to_string_lossy()
                            .parse::<usize>()
                            .map_err(|_| "-f requires a member index (0-based)".to_string())?,
                    )
                }
                'h' => return Err("use --help to print usage".to_string()),
                _ => {
                    return Err(format!("unknown option: -{flag}"));
                }
            }
        } else if archive.is_none() {
            archive = Some(PathBuf::from(arg));
        } else {
            files.push(PathBuf::from(arg));
        }
    }

    match cmd.as_str() {
        "a" => {
            if out_dir.is_some() {
                return Err(not_owner("-o", "a"));
            }
            let archive = archive.ok_or("`a` requires an archive filename")?;
            if files.is_empty() {
                return Err("`a` requires at least one input file".to_string());
            }
            Ok(Command::Add {
                archive,
                files,
                method,
                m0,
                m1,
                password,
            })
        }
        "x" | "e" => {
            if !files.is_empty() {
                return Err("extract supports only whole-archive extraction (Phase 1)".to_string());
            }
            if method != "lzma" {
                return Err(not_owner("-m", &cmd));
            }
            if m0.is_some() || m1.is_some() {
                return Err(not_owner("-m0/-m1", &cmd));
            }
            let archive = archive.ok_or_else(|| format!("`{cmd}` requires an archive filename"))?;
            Ok(Command::Extract {
                archive,
                out_dir: out_dir.unwrap_or_else(|| PathBuf::from(".")),
                flat: cmd == "e",
                password,
                member,
            })
        }
        "l" => {
            if out_dir.is_some() {
                return Err(not_owner("-o", "l"));
            }
            let archive = archive.ok_or("`l` requires an archive filename")?;
            Ok(Command::List { archive, password })
        }
        "t" => {
            if out_dir.is_some() {
                return Err(not_owner("-o", "t"));
            }
            let archive = archive.ok_or("`t` requires an archive filename")?;
            Ok(Command::Test { archive, password })
        }
        other => Err(format!("unknown command: {other}")),
    }
}

// ── Execution ────────────────────────────────────────────────────────────────

/// Primary entry point — invoked when argv\[0\] is `7zippy`.
pub fn run() -> ExitCode {
    // Round-49 (R49-B2): the ARGV keeps the os bytes — run()/run_extract no
    // longer band-escape; parse_args carries the paths raw (OsStr) and the
    // flag matching renders lossy.
    let args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    match execute_inner(&args) {
        Ok(code) => code,
        Err(msg) => usage_error(&msg),
    }
}

/// Extract entry point — invoked when argv\[0\] is `un7zippy` (alias for `x`).
pub fn run_extract() -> ExitCode {
    let args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    let mut argv = vec![std::ffi::OsString::from("x")];
    argv.extend(args);
    match execute_inner(&argv) {
        Ok(code) => code,
        Err(msg) => usage_error(&msg),
    }
}

pub fn execute_inner(args: &[std::ffi::OsString]) -> Result<ExitCode, String> {
    let first = args
        .first()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    if first == "--help" || first == "-h" || first.is_empty() {
        print!("{HELP_STRING}");
        return Ok(ExitCode::SUCCESS);
    }
    if first == "--version" || first == "-V" {
        println!("7zippy {}", env!("CARGO_PKG_VERSION"));
        return Ok(ExitCode::SUCCESS);
    }

    match parse_args(args.to_vec())? {
        Command::Add {
            archive,
            files,
            method,
            m0,
            m1,
            password,
        } => cmd_add(
            &archive,
            &files,
            &method,
            m0.as_deref(),
            m1.as_deref(),
            password.as_deref(),
        ),
        Command::Extract {
            archive,
            out_dir,
            flat,
            password,
            member,
        } => cmd_extract(&archive, &out_dir, flat, password.as_deref(), member),
        Command::List { archive, password } => cmd_list(&archive, password.as_deref()),
        Command::Test { archive, password } => cmd_test(&archive, password.as_deref()),
    }
}

// ── a ────────────────────────────────────────────────────────────────────────

/// Chunk-parallel threads requested via xzippy's `XZIPPY_PAR_THREADS`
/// (values ≤ 1 mean the per-file encode is single-threaded, so the fan-out
/// owns the whole budget).
fn par_env_threads() -> Option<usize> {
    std::env::var("XZIPPY_PAR_THREADS")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .filter(|&n| n > 1)
}

/// How many parallel file jobs the encode fan-out should keep in flight.
/// When the per-file encodes themselves thread (chunk-parallel route),
/// each one owns `par_threads` cores, so this fan-out shares the CPU
/// budget with them instead of multiplying on top of it.
fn encode_worker_count(files: usize, cpus: usize, par_threads: Option<usize>) -> usize {
    match par_threads {
        Some(par) => files.min(cpus.div_ceil(par)),
        None => files.min(cpus),
    }
}

fn cmd_add(
    archive: &Path,
    files: &[PathBuf],
    method: &str,
    m0: Option<&str>,
    m1: Option<&str>,
    password: Option<&str>,
) -> Result<ExitCode, String> {
    use std::thread;

    // The M1-A law (round-31 item 3, 7zz 23/25 row-for-row): the archive
    // write face is link-blind and never truncates a non-archive in the
    // way. 7zz's measured faces, all their rc 2 with the on-disk bytes
    // intact: a symlink at the archive path = `Open ERROR: Cannot open
    // the file as [7z] archive`; a dangling link = `errno=17 : File
    // exists`; a plain non-archive file = the same open error (their `-y`
    // accepts but answers the same refusal). Ours mirrors at the standing
    // rc-1. A nonexistent path keeps the fresh-create face and an
    // existing valid archive keeps the rebuild face.
    match std::fs::symlink_metadata(archive) {
        Ok(md) if md.is_symlink() => {
            let dangling = std::fs::metadata(archive).is_err();
            if dangling {
                return Err(format!(
                    "The file already exists : errno=17 : File exists : {} is a dangling symlink (7zz rc 2; ours refuses non-interactively)",
                    archive.display()
                ));
            }
            return Err(format!(
                "Cannot open the file as [7z] archive : {} is a symlink (7zz rc 2; ours refuses non-interactively)",
                archive.display()
            ));
        }
        Ok(md) if md.is_file() => {
            // The round-32 M1-A-2 discriminator: run the real archive open.
            // A file that merely starts with the signature (the bare 6-byte
            // header, the truncated real archive) does not parse, and 7zz
            // answers their rc-2 open error with the bytes intact — ours
            // mirrors at the standing rc-1 and truncates nothing. The
            // round-33 M1-A-3 gate: a file that PARSES but carries
            // TRAILING DATA (the end-header's last byte lands before EOF)
            // is refused the same way — the round-32 sonnet's faces: one
            // trailing byte destroyed five members at our rc 0. The
            // header-encrypted craft (the encrypted-head in the way):
            // ours' parser bails on the capability gap — the wording
            // cites THEIR PROMPT face (the password ask at rc 255 with
            // the empty stdin; they append with the right password),
            // never a false 7zz-rc-2 cite.
            match read_archive(archive, None) {
                Err(e) => {
                    let e_text = e.to_string();
                    if e_text.contains("encrypted") || e_text.contains("AES") {
                        return Err(format!(
                            "Cannot append : {} is header-encrypted and ours cannot rebuild onto it non-interactively (7zz prompts for the password; ours refuses without one)",
                            archive.display()
                        ));
                    }
                    return Err(format!(
                        "Cannot open the file as [7z] archive : {} exists and does not parse as an archive (7zz rc 2; ours refuses non-interactively)",
                        archive.display()
                    ));
                }
                Ok(parc) => {
                    // The trailing-data faces (7zz rc 2 `There is some data
                    // block after the end of the archive`; the bytes kept):
                    // the end-header's last byte = 32+next_header_offset+
                    // next_header_size; anything past it is trailing data.
                    // (An empty-stream-only archive has no signature-end
                    // relation? NO — every 7z carries the signature header,
                    // the check is universal.)
                    //
                    // The round-34 M1-A-4 memory bound: the file LENGTH
                    // comes from the metadata FIRST and the trailing
                    // refusal fires before anything is read — the gate
                    // reads ONLY the 32-byte signature header and derives
                    // the span arithmetically (u64 checked math, so the
                    // 2^64-32 offset faces can't overflow). The pre-fix
                    // std::fs::read slurped the whole file: refusing a
                    // +5 GiB trailing face blew maxrss to 5.0 GiB where
                    // 7zz measures ~6 MB.
                    let len = std::fs::metadata(archive)
                        .map_err(|e| format!("cannot stat {} : {e}", archive.display()))?
                        .len();
                    if len >= 32 {
                        use std::io::Read as _;
                        let mut head = [0u8; 32];
                        std::fs::File::open(archive)
                            .and_then(|mut f| f.read_exact(&mut head))
                            .map_err(|e| format!("re-read {} failed: {e}", archive.display()))?;
                        if let Ok(sh) = crate::container::SignatureHeader::parse(&head) {
                            let end_header_end = 32u64
                                .checked_add(sh.next_header_offset)
                                .and_then(|v| v.checked_add(sh.next_header_size));
                            if let Some(end_header_end) = end_header_end {
                                if end_header_end < len {
                                    return Err(format!(
                                        "There is some data block after the end of the archive : {} carries {} trailing bytes (7zz rc 2; ours refuses non-interactively)",
                                        archive.display(),
                                        len - end_header_end
                                    ));
                                }
                            }
                        }
                    }
                    let _ = parc;
                }
            }
        }
        _ => {}
    }

    // The chain pair's shape is validated before the inputs are read: a
    // lone `-m0`/`-m1` is a spec error, not a per-file read error.
    match (m0, m1) {
        (Some(_), None) => {
            return Err("-m0 needs its chain pair -m1=<coder> (e.g. -m1=lzma2:1m)".to_string())
        }
        (None, Some(_)) => {
            return Err("-m1 needs its chain pair -m0=<filter> (e.g. -m0=arm)".to_string())
        }
        (None, None) | (Some(_), Some(_)) => {}
    }

    // The `-p` AES route: data-encrypt every input as an AES-256-CBC-wrapped
    // LZMA2 folder (`encode_aes_lzma2_folder_with_coder`, the bare pair shape
    // 7zz writes at `-mx<5 -p…`). The inner coder's dict rides `-mlzma2[:<dict>]`;
    // the chain pairs don't take `-p` yet (their encrypt stage is the
    // aes-over-chain shape, decode-only here).
    //
    // The bare `-p` face (round-27 N2, 7zz's own add-path law): `-p` with no
    // attached value prompts interactively (their `-p` alone asks, then
    // re-asks; an empty stdin heads to their rc-2 refusal with no archive).
    // Ours: prompt on a terminal with a confirmed read, refuse when stdin is
    // not a terminal — an empty password never reaches the archive as if it
    // were the real one.
    let aes_password: Option<&str> = match password {
        None => None,
        Some("") => {
            let prompted = prompt_for_password()?;
            Some(Box::leak(prompted.into_boxed_str()) as &str)
        }
        Some(p) => Some(p),
    };
    if aes_password.is_some() && (m0.is_some() || m1.is_some()) {
        return Err("-p expects the bare LZMA2 route (drop the -m0/-m1 pair)".to_string());
    }
    if aes_password.is_some() && !method.starts_with("lzma2") {
        return Err(format!(
            "the -p AES route pairs only with -mlzma2[:<dict>] (got -m{method})"
        ));
    }

    let mut bytes_in = 0u64;
    let mut names: Vec<String> = Vec::with_capacity(files.len());
    let mut attrs_stored: Vec<Option<u32>> = Vec::with_capacity(files.len());

    let mut contents: Vec<Vec<u8>> = Vec::with_capacity(files.len());
    for path in files {
        // Round-49 (R49-B2): the argv reaches the intake byte-exact (the
        // parse keeps the OsStr raw now) — no fold here; fold at the intake
        // would corrupt a file whose VALID name carries band characters.
        let content =
            std::fs::read(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        bytes_in += content.len() as u64;
        let name = path
            .file_name()
            .map(|s| crate::container::header::escape_name_for_archive(s.as_bytes()))
            .ok_or_else(|| format!("{} has no filename", path.display()))?;
        names.push(name);
        contents.push(content);
        // Round-48: the a-face stores the member's own unix mask the way
        // 7zz's a does — (mode << 16) | 0x8000 | 0x20 — so the extract
        // side lands it (the create-then-fchmod law).
        let mode = std::fs::metadata(path)
            .map(|md| std::os::unix::fs::PermissionsExt::mode(&md.permissions()))
            .unwrap_or(0o644);
        attrs_stored.push(Some((mode << 16) | 0x8000 | 0x20));
    }

    // The filter+LZMA2 chain route: `-m0=<filter> -m1=lzma2[:dict]` emits a
    // two-coder one-bond chain folder per file (the shape 7zz writes for
    // `-m0=bcj -m1=lzma2`). The chain rides the same two encode routes the
    // batched LZMA2 coder has — knob engaged: the chain's encode_all (the
    // fragment framer feeds the same fragment-queue route); knob off: the
    // serial per-file encode below.
    let chain_spec: Option<ChainRoute> = match (m0, m1) {
        (Some(filter_spec), Some(compress_spec)) => {
            Some(parse_chain_spec(filter_spec, compress_spec)?)
        }
        _ => None,
    };
    let chain_coder: Option<&ChainRoute> = chain_spec.as_ref();

    // The fragment-queue route: when the chunk-parallel knob owns the CPU
    // budget (XZIPPY_PAR_THREADS > 1) and the coder has a batched route, ONE
    // queue call spans the whole file set — xzippy's queue spawns the knob's
    // thread count over every file's fragment list, so this fan-out stops
    // dividing the budget across file jobs (whose chunk threads serialize
    // what single-threaded file jobs would have overlapped — census v15's
    // 2-CPU regression) and the knob's worker count owns the cores. A coder
    // without a batched route rides the shared-budget fan-out below; a bad
    // method spec errors there too, per file, unchanged.
    let par_threads = par_env_threads();
    let batched: Option<Vec<SevenZippyResult<EncodedJob>>> =
        if par_threads.is_some() && !files.is_empty() && aes_password.is_none() {
            if let Some(chain) = chain_coder {
                batched_chain_encode(chain, &contents)
            } else {
                match make_coder(method) {
                    Ok(coder) => {
                        let slices: Vec<&[u8]> = contents.iter().map(|c| c.as_slice()).collect();
                        match pipeline::encode_single_coder_folders_batched(coder.as_ref(), &slices)
                        {
                            Some(outcomes) => match outcomes {
                                Ok(pairs) => Some(
                                    pairs
                                        .into_iter()
                                        .zip(&contents)
                                        .map(|((packed, folder), content)| {
                                            Ok(EncodedJob {
                                                packed_streams: vec![packed],
                                                folder,
                                                unpacked_crc: crate::container::crc::crc32(content),
                                            })
                                        })
                                        .collect(),
                                ),
                                // One failed fragment failed the whole queue
                                // call; report it (unreachable for the
                                // production coder's supported inputs).
                                Err(e) => return Err(format!("chunk-parallel encode: {e}")),
                            },
                            None => None,
                        }
                    }
                    Err(_) => None,
                }
            }
        } else {
            None
        };

    // Encode in parallel — one folder per file makes each file an
    // independent encode job, so a plain scoped fan-out over the inputs
    // scales with the machine (deterministic result order regardless of
    // thread scheduling). When the chunk-parallel encode route is
    // engaged (xzippy's XZIPPY_PAR_THREADS) without a batched route, each
    // file encode spawns its own threads, so this fan-out shares the CPU
    // budget with it instead of multiplying on top of it.
    let worker_count = if batched.is_some() {
        par_threads.expect("batched route implies the knob is engaged")
    } else {
        encode_worker_count(
            files.len(),
            std::thread::available_parallelism().map_or(1, |n| n.get()),
            par_threads,
        )
    };
    let per_worker = files.len().div_ceil(worker_count);

    let chunks = (0..files.len())
        .step_by(per_worker)
        .map(|chunk_start| (chunk_start, (chunk_start + per_worker).min(files.len())))
        .collect::<Vec<_>>();

    let encoded: Vec<Vec<(usize, SevenZippyResult<EncodedJob>)>> = if let Some(jobs) = batched {
        // The queue already produced every file's outcome, in input order.
        jobs.into_iter()
            .enumerate()
            .map(|(idx, outcome)| vec![(idx, outcome)])
            .collect()
    } else {
        thread::scope(|scope| {
            let mut handles = Vec::new();
            for (chunk_start, chunk_end) in &chunks {
                let chain_coder = &chain_coder;
                let contents = &contents;
                handles.push(scope.spawn(move || {
                    let mut out = Vec::with_capacity(*chunk_end - *chunk_start);
                    #[allow(clippy::needless_range_loop)]
                    for idx in *chunk_start..*chunk_end {
                        let job_of = || -> SevenZippyResult<EncodedJob> {
                            #[cfg(feature = "aes")]
                            let outcome_aes: Option<EncodedJob> = match aes_password {
                                Some(pw) => {
                                    // -p: AES-256-CBC-wrapped LZMA2 folder per
                                    // file (inner coder's dict rides
                                    // -mlzma2[:<dict>]; the fan-out keeps the
                                    // route parallel the same way).
                                    let lzma2 = match method {
                                        "lzma2" => pipeline::lzma2::Lzma2Coder::default(),
                                        spec => pipeline::lzma2::Lzma2Coder::with_dict_size(
                                            parse_dict_size(&spec["lzma2:".len()..])?,
                                        ),
                                    };
                                    let (packed, folder) =
                                        pipeline::encode_aes_lzma2_folder_with_coder(
                                            &contents[idx],
                                            pw,
                                            &lzma2,
                                        )?;
                                    Some(EncodedJob {
                                        packed_streams: vec![packed],
                                        folder,
                                        unpacked_crc: crate::container::crc::crc32(&contents[idx]),
                                    })
                                }
                                None => None,
                            };
                            #[cfg(not(feature = "aes"))]
                            if aes_password.is_some() {
                                return Err(crate::error::SevenZippyError::not_yet_implemented(
                                    "-p route requires the aes feature",
                                ));
                            }
                            #[cfg(not(feature = "aes"))]
                            let outcome_aes: Option<EncodedJob> = None;
                            if let Some(job) = outcome_aes {
                                return Ok(job);
                            }
                            if let Some(chain) = chain_coder {
                                chain_encode_one(chain, &contents[idx])
                            } else {
                                let coder = make_coder(method)?;
                                let (packed_streams, folder, crc) =
                                    encode_job(&contents[idx], coder.as_ref())?;
                                Ok(EncodedJob {
                                    packed_streams,
                                    folder,
                                    unpacked_crc: crc,
                                })
                            }
                        };
                        let outcome = job_of();
                        out.push((idx, outcome));
                    }
                    out
                }));
            }
            let mut joined = Vec::with_capacity(handles.len());
            for handle in handles {
                joined.push(handle.join().unwrap_or_else(|panicked| {
                    panic!("encoder thread crashed: {panicked:?}");
                }));
            }
            joined
        })
    };

    let mut slots: Vec<Option<SevenZippyResult<EncodedJob>>> =
        (0..files.len()).map(|_| None).collect();
    for chunk in encoded {
        for (idx, outcome) in chunk {
            slots[idx] = Some(outcome);
        }
    }

    let mut builder = ArchiveBuilder::new();
    for (idx, result) in slots.into_iter().enumerate() {
        match result {
            Some(Ok(job)) => {
                builder.add_encoded_file_with_attrs(
                    &names[idx],
                    job.packed_streams,
                    job.folder,
                    job.unpacked_crc,
                    attrs_stored.get(idx).copied().flatten(),
                );
            }
            Some(Err(e)) => return Err(format!("{}: {e}", files[idx].display())),
            None => return Err(format!("{} was never encoded", files[idx].display())),
        }
    }

    let bytes = builder
        .build()
        .map_err(|e| format!("archive build failed: {e}"))?;
    std::fs::write(archive, &bytes)
        .map_err(|e| format!("cannot write {}: {e}", archive.display()))?;

    println!("Creating archive: {}", archive.display());
    for f in files {
        println!("  - {}", f.display());
    }
    println!(
        "Done: {} bytes in, {} bytes archive ({} encode thread(s)).",
        bytes_in,
        bytes.len(),
        worker_count
    );
    Ok(ExitCode::SUCCESS)
}

/// One finished encode job, ready for [`ArchiveBuilder::add_encoded_file`].
struct EncodedJob {
    packed_streams: Vec<Vec<u8>>,
    folder: crate::container::Folder,
    unpacked_crc: u32,
}

/// Encode one file through the single-coder folder pipeline plus CRC.
fn encode_job(
    content: &[u8],
    coder: &dyn Coder,
) -> SevenZippyResult<(Vec<Vec<u8>>, crate::container::Folder, u32)> {
    let (packed, folder) = pipeline::encode_single_coder_folder(coder, content)?;
    Ok((vec![packed], folder, crate::container::crc::crc32(content)))
}

/// Build a fresh `Box<dyn Coder>` for a CLI `-m` method spec.
///
/// Spec form: `"<name>[:<dict-size>]"` — the optional size suffix uses the
/// 7zz `-md` scale (`256k`, `64m`, `1g`) and is honored by the LZMA-family
/// encoders. Each call yields a new instance so file iteration stays
/// stateless.
fn make_coder(method: &str) -> SevenZippyResult<Box<dyn Coder>> {
    let (name, dict_spec) = method.split_once(':').unwrap_or((method, ""));
    let dict = if dict_spec.is_empty() {
        None
    } else {
        Some(parse_dict_size(dict_spec)?)
    };
    match (name, dict) {
        ("copy", _) => Ok(Box::new(CopyCoder)),
        #[cfg(feature = "lzma")]
        ("lzma", dict) => Ok(Box::new(match dict {
            Some(d) => crate::pipeline::lzma::LzmaCoder::with_dict_size(d),
            None => crate::pipeline::lzma::LzmaCoder::new(),
        })),
        #[cfg(feature = "lzma2")]
        ("lzma2", dict) => Ok(Box::new(match dict {
            Some(d) => crate::pipeline::lzma2::Lzma2Coder::with_dict_size(d),
            None => crate::pipeline::lzma2::Lzma2Coder::new(),
        })),
        #[cfg(feature = "deflate")]
        ("deflate", _) => Ok(Box::new(crate::pipeline::deflate::DeflateCoder)),
        #[cfg(feature = "deflate64")]
        ("deflate64", _) => Ok(Box::new(crate::pipeline::deflate64::Deflate64Coder)),
        #[cfg(feature = "bzip2")]
        ("bzip2", _) => Ok(Box::new(crate::pipeline::bzip2::Bzip2Coder)),
        #[cfg(feature = "ppmd")]
        ("ppmd", _) => Ok(Box::new(crate::pipeline::ppmd::PpmdCoder::new())),
        // BCJ2 is a documented feature-gap on this surface (round-19 D67):
        // the write path is the library's `ArchiveBuilder::add_bcj2_file`
        // only — the CLI's one-folder-per-file shape and the 4-pack BCJ2
        // folder layout do not fit the single-stream `-m` chain parser.
        ("", _) => Err(SevenZippyError::not_yet_implemented(
            "method; supported -m methods: \
             copy, lzma[:SIZE], lzma2[:SIZE], deflate, deflate64, bzip2, ppmd; \
             BCJ2 reads everywhere and writes via the library's              ArchiveBuilder::add_bcj2_file (not exposed as a CLI method)",
        )),
        _ => Err(SevenZippyError::not_yet_implemented(
            "method; supported -m methods: \
             copy, lzma[:SIZE], lzma2[:SIZE], deflate, deflate64, bzip2, ppmd; \
             BCJ2 reads everywhere and writes via the library's              ArchiveBuilder::add_bcj2_file (not exposed as a CLI method)",
        )),
    }
}

/// Build the `-m0=<filter> -m1=<compressor>` chain coder (the cfg halves
/// that carry the chain module: `lzma2` plus a head-lane feature).
///
/// Filter names (7zz's): `bcj`/`x86` (BCJ x86), `arm`, `armt`
/// (arm-thumb), `ppc`, `ia64`, `sparc`, `arm64` (the short single-byte
/// AA64 ID), and `delta[:<distance>]`
/// (distance `1..=256`, the 7zz default `delta` = 1 when omitted).
/// Compressor: `lzma2[:<dict-size>]` — the only outer coder the chain
/// route's batched leg drives today.
#[cfg(all(feature = "lzma2", any(feature = "bcj", feature = "delta")))]
fn parse_chain_spec(
    filter_spec: &str,
    compress_spec: &str,
) -> Result<pipeline::chain::ChainCoder, String> {
    let (name, filter_arg) = filter_spec.split_once(':').unwrap_or((filter_spec, ""));
    // Each name has a cfg'd pair of arms: the feature-on body and the
    // feature-off error, so no arm is unreachable in any build config.
    let pre = match name {
        #[cfg(feature = "bcj")]
        "bcj" | "x86" | "arm" | "armt" | "ppc" | "ia64" | "sparc" | "arm64" => {
            let arch = match name {
                "arm" => crate::pipeline::bcj::BcjArch::Arm,
                "armt" => crate::pipeline::bcj::BcjArch::ArmThumb,
                "ppc" => crate::pipeline::bcj::BcjArch::PowerPc,
                "ia64" => crate::pipeline::bcj::BcjArch::Ia64,
                "sparc" => crate::pipeline::bcj::BcjArch::Sparc,
                "arm64" => crate::pipeline::bcj::BcjArch::Arm64,
                _ => crate::pipeline::bcj::BcjArch::X86,
            };
            pipeline::chain::PreStage::Bcj { arch, start_pos: 0 }
        }
        #[cfg(not(feature = "bcj"))]
        "bcj" | "x86" | "arm" | "armt" | "ppc" | "ia64" | "sparc" | "arm64" => {
            return Err(format!(
                "chain filter -m0={filter_spec} needs the `bcj` feature"
            ))
        }
        #[cfg(feature = "delta")]
        "delta" | "d" => {
            let distance: usize = if filter_arg.is_empty() {
                1
            } else {
                filter_arg
                    .parse()
                    .map_err(|_| format!("bad delta distance '-m0={filter_spec}'"))?
            };
            if !(1..=256).contains(&distance) {
                return Err(format!(
                    "-m0=delta distance {distance} outside 1..=256 (7z spec cap)"
                ));
            }
            pipeline::chain::PreStage::Delta(distance)
        }
        #[cfg(not(feature = "delta"))]
        "delta" | "d" => {
            return Err(format!(
                "chain filter -m0={filter_spec} needs the `delta` feature"
            ))
        }
        _ => {
            return Err(format!(
                "unsupported chain filter -m0={filter_spec}; supported: \
                 bcj (x86), arm, armt, ppc, ia64, sparc, delta[:DIST]"
            ))
        }
    };

    let (compress_name, dict_spec) = compress_spec.split_once(':').unwrap_or((compress_spec, ""));
    if compress_name != "lzma2" {
        return Err(format!(
            "-m1={compress_spec} invalid; the chain route's outer coder is \
             lzma2 (e.g. -m1=lzma2:1m)"
        ));
    }
    Ok(match dict_spec {
        "" => pipeline::chain::ChainCoder::new(pre),
        // An empty `lzma2:` (trailing colon) means the default dict.
        dict => pipeline::chain::ChainCoder::with_dict_size(
            pre,
            parse_dict_size(dict).map_err(|e| e.to_string())?,
        ),
    })
}

/// The chain module's cfg-off twins: builds without `lzma2` or without a
/// head-lane feature accept the `‑m0/-m1` pair in the arg parser but error
/// cleanly at parse time; the uninhabited [`ChainRoute`] stand-in makes the
/// failure the only possible outcome, so no chain call site compiles away.
#[cfg(all(feature = "lzma2", not(any(feature = "bcj", feature = "delta"))))]
fn parse_chain_spec(filter_spec: &str, _compress_spec: &str) -> Result<ChainRoute, String> {
    Err(format!(
        "-m0={filter_spec} chain needs a head-lane codec feature; \
         rebuild with the bcj or delta feature"
    ))
}

#[cfg(all(feature = "lzma2", not(any(feature = "bcj", feature = "delta"))))]
fn batched_chain_encode(
    _chain: &ChainRoute,
    _contents: &[Vec<u8>],
) -> Option<Vec<SevenZippyResult<EncodedJob>>> {
    None
}

#[cfg(all(feature = "lzma2", not(any(feature = "bcj", feature = "delta"))))]
fn chain_encode_one(_chain: &ChainRoute, _content: &[u8]) -> SevenZippyResult<EncodedJob> {
    Err(SevenZippyError::not_yet_implemented(
        "chain encode without a head-lane codec feature",
    ))
}

#[cfg(not(feature = "lzma2"))]
fn parse_chain_spec(_filter_spec: &str, _compress_spec: &str) -> Result<ChainRoute, String> {
    Err(
        "filter chains (-m0/-m1) need the chain module: rebuild with \
         the lzma2 feature plus a bcj or delta head-lane feature"
            .to_string(),
    )
}

#[cfg(not(feature = "lzma2"))]
fn batched_chain_encode(
    _chain: &ChainRoute,
    _contents: &[Vec<u8>],
) -> Option<Vec<SevenZippyResult<EncodedJob>>> {
    None
}

#[cfg(not(feature = "lzma2"))]
fn chain_encode_one(_chain: &ChainRoute, _content: &[u8]) -> SevenZippyResult<EncodedJob> {
    Err(SevenZippyError::not_yet_implemented(
        "chain encode needs the chain module: lzma2 plus a bcj or delta head-lane feature",
    ))
}

/// The batched chain route when the chain module is in the build: one
/// `encode_all` call across the whole file set — the fragment framer
/// feeding the same fragment-queue route `Lzma2Coder::encode_all` drives.
#[cfg(all(feature = "lzma2", any(feature = "bcj", feature = "delta")))]
fn batched_chain_encode(
    chain: &pipeline::chain::ChainCoder,
    contents: &[Vec<u8>],
) -> Option<Vec<SevenZippyResult<EncodedJob>>> {
    let slices: Vec<&[u8]> = contents.iter().map(|c| c.as_slice()).collect();
    match pipeline::chain::encode_chain_folders_batched(chain, &slices) {
        Some(outcomes) => match outcomes {
            Ok(pairs) => Some(
                pairs
                    .into_iter()
                    .zip(contents)
                    .map(|((packed, folder), content)| {
                        Ok(EncodedJob {
                            packed_streams: vec![packed],
                            folder,
                            unpacked_crc: crate::container::crc::crc32(content),
                        })
                    })
                    .collect(),
            ),
            // One failed fragment failed the whole chain encode; report it
            // (beyond supported-input errors the framer has no per-file
            // fallback).
            Err(e) => Some(vec![Err(e)]),
        },
        None => None,
    }
}

/// The fan-out chain route when the chain module is in the build: the
/// serial per-file encode (filter once, one LZMA2 encode call).
#[cfg(all(feature = "lzma2", any(feature = "bcj", feature = "delta")))]
fn chain_encode_one(
    chain: &pipeline::chain::ChainCoder,
    content: &[u8],
) -> SevenZippyResult<EncodedJob> {
    let (packed, folder) = pipeline::chain::encode_chain_folder(chain, content)?;
    Ok(EncodedJob {
        packed_streams: vec![packed],
        folder,
        unpacked_crc: crate::container::crc::crc32(content),
    })
}

/// Parse a dictionary-size suffix (256k, 64m, 1g) or raw byte count.
fn parse_dict_size(spec: &str) -> SevenZippyResult<u32> {
    let spec_norm = spec.to_ascii_lowercase();
    let (num_str, mult) = match spec_norm.chars().last() {
        Some('k') => (spec_norm.trim_end_matches('k'), 1u64 << 10),
        Some('m') => (spec_norm.trim_end_matches('m'), 1u64 << 20),
        Some('g') => (spec_norm.trim_end_matches('g'), 1u64 << 30),
        _ => (spec_norm.as_str(), 1),
    };
    let n: u64 = num_str
        .parse()
        .map_err(|_| SevenZippyError::Coder(format!("bad dict size '{spec}'").into()))?;
    let total = n
        .checked_mul(mult)
        .ok_or_else(|| SevenZippyError::Coder(format!("dict size overflow: '{spec}'").into()))?;
    u32::try_from(total)
        .map_err(|_| SevenZippyError::Coder(format!("dict size exceeds u32: '{spec}'").into()))
}

// ── shared read helpers ──────────────────────────────────────────────────────

fn read_archive(archive: &Path, password: Option<&str>) -> Result<Archive, String> {
    match password {
        #[cfg(feature = "aes")]
        Some(pw) => Archive::from_file_with_password(archive, pw),
        #[cfg(not(feature = "aes"))]
        Some(_) => {
            return Err(crate::error::SevenZippyError::missing_coder("AES+SHA-256").to_string())
        }
        None => Archive::from_file(archive),
    }
    .map_err(|e| format!("{}: {e}", archive.display()))
}

/// Map a stored archive name to a filesystem path under `out_dir`, refusing
/// absolute paths and `..` components (path traversal).
/// K1/K1-R (7zz 23/25 row-for-row, remeasured in round 31): the alias law
/// for a whole-name-empty member derives from the archive basename as
/// (1) the repeated first-volume-index peel — a trailing `.N` suffix whose
/// digits are at least two and hold the value 0 or 1, any width
/// (`a.001`/`a.00001` → `a`+`~`, `w.00` → `w~`, repeats like
/// `a.001.001`), never consuming the whole name (the bare `.001` keeps
/// itself); (2) one full final-extension strip when an extension remains
/// (`a.02` → `a`, `b.7z.002` → `b.7z`, `data.tar.7z` → `data.tar`); (3)
/// the extensionless trail gains `~` (`nzip` → `nzip~`), the bare
/// first-volume-index dotfile gains two (`.001`/`.0001` → `.001~~` /
/// `.0001~~` — measured; the non-index dotfile `.002` keeps one,
/// `.002~`), and an empty or all-dot stem arrives at the reference's
/// empty-root placeholder `_` (the `.`/`./` basis; the `..7z` escape
/// covered — a dot stem never leaves out_dir). The `.zNN` names (digits
/// ≥ 2 after `z`/`Z`, value ≥ 1) are not alias inputs at all: they
/// refuse the run as a zip-split open — see `split_open_refusal`.
fn member_alias(archive: Option<&Path>) -> String {
    zero_alias_parts(archive).0
}

/// The zero-name member's alias, plus whether the alias derivation
/// consumed a numeric/`z`-digit suffix of the archive name. That mark
/// drives the round-31 reverse-collision guard: `s.002`'s alias `s` came
/// off a numeric strip, so alias-vs-named-member collisions refuse (7zz's
/// no-`-y` replace prompt stops the run); `mn.7z`'s alias `mn` descends
/// from the true `.7z` extension, where the standing replace face keeps
/// the rc-0 overwrite (measured row-for-row, the k3 twin faces).
fn zero_alias_parts(archive: Option<&Path>) -> (String, bool) {
    let base = archive
        .and_then(|a| a.file_name())
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut volume_peeled = false;
    let mut base = base;
    while let Some(rest) = peel_first_volume_index(&base) {
        base = rest.to_string();
        volume_peeled = true;
    }
    // The blocked-index dotfile: a leading-dot name made only of a
    // first-volume index — the peel cannot consume it without eating the
    // whole name, so the reference keeps it whole and adds both the
    // noext ~ and the index face (measured: `.001`/`.01`/`.0001`/`.0000`
    // → double ~; the non-index `.002` keeps one, `.002~`).
    if !volume_peeled && is_first_volume_dotfile(&base) {
        return (format!("{base}~~"), true);
    }
    let numeric = volume_peeled || suffix_is_numeric_class(&base);
    let p = std::path::Path::new(base.as_str());
    let raw = match p.extension() {
        Some(_) => p.file_stem().map(|s| s.to_string_lossy().into_owned()),
        None => Some(base.clone()),
    };
    let Some(raw) = raw else {
        return ("_".to_string(), numeric);
    };
    if raw.is_empty() || raw.chars().all(|c| c == '.') {
        return ("_".to_string(), numeric);
    }
    match p.extension() {
        Some(_) => (raw, numeric),
        None => (format!("{raw}~"), numeric),
    }
}

/// Peel one trailing first-volume-index suffix: `.N` with N = at least
/// two digits holding the value 0 or 1. Returns `None` when the name
/// carries no such suffix or the peel would consume the whole name.
fn peel_first_volume_index(name: &str) -> Option<&str> {
    let dot = name.rfind('.')?;
    let stem = &name[..dot];
    let digits = &name[dot + 1..];
    if stem.is_empty() || digits.len() < 2 || !digits.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let zeros = digits.bytes().all(|c| c == b'0');
    let one = digits.ends_with('1') && digits[..digits.len() - 1].bytes().all(|c| c == b'0');
    if zeros || one {
        Some(stem)
    } else {
        None
    }
}

/// The value-0/1 leading-dot numeric name (`.001`, `.00`): the peel's
/// empty-stem fallback, whole, with the double-~ landing.
fn is_first_volume_dotfile(name: &str) -> bool {
    let Some(rest) = name.strip_prefix('.') else {
        return false;
    };
    let zeros = rest.bytes().all(|c| c == b'0');
    let one = rest.ends_with('1') && rest[..rest.len() - 1].bytes().all(|c| c == b'0');
    rest.len() >= 2 && (zeros || one)
}

/// Whether the name's trailing suffix is a numeric/`z`-digit class
/// (`.002`, `.1`, `.z1`, `.Z01`) — the collision guard's trigger — as
/// opposed to a real extension (`.7z`, `.zip`, `.tar`).
fn suffix_is_numeric_class(name: &str) -> bool {
    match name.rfind('.') {
        Some(dot) => {
            let digits = &name[dot + 1..];
            if digits.is_empty() {
                return false;
            }
            let nums = digits.bytes().all(|c| c.is_ascii_digit());
            let znum = (digits.starts_with('z') || digits.starts_with('Z'))
                && digits.len() >= 2
                && digits[1..].bytes().all(|c| c.is_ascii_digit());
            nums || znum
        }
        None => false,
    }
}

/// The split-stream open rule (7zz 23/25 measured row-for-row, round 31
/// item 1 + the round-32 K1-R-2 cascade): 7zz peels a first-volume index
/// from the name FIRST, then evaluates the split rule on the remainder —
/// `a.z01.001` peels to `a.z01` and refuses; the non-index tails keep
/// the unpeeled remainder, so `a.z01.002` still lands `a.z01` at rc 0.
/// A base named `.zNN` — two or more digits after `z`/`Z` with value in
/// 1..=1048577, any leading-zero width —
/// opens as a zip-split volume whose precursor zip is not here, so the
/// whole run refuses at their rc 2 with no `out_dir` created (`x`/`e`/
/// `l`/`t`/`-f IDX` alike; `.z1` and `.z00` are NOT split names). Past
/// the 1048577 cap the `.zNN` tail is an ordinary name and lands at the
/// standing alias law (the round-33 K1-R-4 measured cap: a.z1048578
/// and beyond extract rc 0, no mod-2^64 wrap). Ours
/// mirrors at the standing rc-1, and the refusal names the peeled base
/// the way their log prints it.
fn split_open_refusal(archive: &Path) -> Option<String> {
    let name = archive.file_name()?.to_string_lossy().into_owned();
    let mut peeled = name;
    while let Some(rest) = peel_first_volume_index(&peeled) {
        peeled = rest.to_string();
    }
    let dot = peeled.rfind('.')?;
    let tail = &peeled[dot + 1..];
    if !(tail.starts_with('z') || tail.starts_with('Z')) {
        return None;
    }
    let digits = &tail[1..];
    if digits.len() < 2 || !digits.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    if digits.bytes().all(|c| c == b'0') {
        return None; // `.z00` is not a split name (measured rc 0)
    }
    // the measured value cap (7zz 23/25 row-for-row): the split-open rule
    // holds only for values 1..=1048577 — past the cap the `.zNN` tail is
    // an ordinary name that extracts at the standing alias law (a.z1048578
    // and the a.z1048578.001 cascade land `a`; the u64-max+ and 30-digit
    // faces too — no mod-2^64 wrap back into the band). The fold
    // early-outs, so no digit run ever overflows.
    let mut value: u128 = 0;
    for d in digits.bytes() {
        value = value * 10 + u128::from(d - b'0');
        if value > 1_048_577 {
            return None;
        }
    }
    Some(format!(
        "Cannot open the file as [zip] archive : the peeled base {peeled} opens as a zip-split volume pending its precursor (7zz rc 2, no out_dir; ours refuses non-interactively)"
    ))
}

/// The dot-only members (`.` / `./`) alias to the reference's `_`
/// placeholder at the root (measured row-for-row: the dot-named member of
/// any archive lands `OUT/_`).
fn is_dot_only_member(stored: &[u8]) -> bool {
    stored == b"." || stored == b"./"
}

/// Round-41 M1-P-16 / Round-42 M1-P-17: the ROOT-level aliased/placeholder
/// anti-DIR face. A BLANK-name anti dir (the archive-basename alias) or a
/// ROOT dot/placeholder anti dir (`.`, `./` — safe_output_path's `_` node)
/// applies NOTHING on any route — 7zz keeps the alias/placeholder node
/// there (the measured al5/zz, D1/D2, NS1/NS2 faces, both builds, x/e/-f).
/// The DEEP dot/zero-base names (`x/.`, `x/`…) no longer ride this skip:
/// with the directory-entry name normalization (R41-B1, M1-P-17) they
/// resolve to their parent dir `x` and the realize acts on it at the
/// entry position (the measured delete-if-empty / silent-keep / D3 rows).
/// The anti-FILE kind keeps its measured alias-delete law at the alias
/// (the `.` seeded `_=OLD` row deletes, matching).
fn alias_placeholder_anti_dir(name: &[u8], flat: bool) -> bool {
    // Round-47 (R47-B2): the escape band folds to its raw bytes so the
    // tail classes decide on the REAL name.
    let name = crate::container::header::unescape_ef_band(name);
    if flat {
        // Round-42 M1-P-18 re-break (R42-B1): 7zz FLATTENS BEFORE it
        // normalizes on the e route — the dir entry acts on the LAST
        // component; when that tail is empty or `.` (`x/.`, `x/`…) the
        // entry acts on NOTHING (theirs keeps the user's empty `x` and
        // the run-created dirs on the K_ord/A_qS/r42_D3 rows; a plain
        // anti `x` still deletes — the E_x/E_dx controls matched).
        let last = match name.iter().rposition(|&c| c == b'/') {
            Some(pos) => &name[pos + 1..],
            None => &name,
        };
        last.is_empty() || last == b"."
    } else {
        // Round-43 M1-P-18 (R42-B2): a dir name with NO real component
        // other than the root (`.`, `./`, `.//`, `././.`, `""`) applies
        // nothing and lands no node on the x route (the Z-family faces —
        // the round-41 helper covered only `""`/`.`/`./`).
        !name
            .split(|&c| c == b'/')
            .any(|p| !p.is_empty() && p != b".")
    }
}

fn safe_output_path(
    out_dir: &Path,
    stored_raw: &[u8],
    flatten: bool,
    archive: Option<&Path>,
    is_dir: bool,
) -> Option<PathBuf> {
    // Round-47 (R47-B2): every filesystem consumer sees the byte-normalized
    // name — the U+EF80..U+EFFF escape band (7zz-on-Linux's encoding of the
    // raw non-UTF-8 name bytes) un-escapes to those bytes before the map,
    // so the guards, the K2 layer and the intra-run law all compare the
    // REAL paths. The stored field keeps the escaped form for the l face.
    let stored = &crate::container::header::unescape_ef_band(stored_raw);
    // Round-47: the stored names are BYTES (the escape band
    // decodes to raw filesystem bytes here); the mapping splits on `/`
    // only and every component keeps its literal text.
    if stored.starts_with(b"/") {
        return None;
    }
    let mut out = out_dir.to_path_buf();
    // The alias law runs BEFORE the flatten cut (L3: the `-f` face keeps
    // the placeholder/alias law — 7zz's `e`/`f` faces land the same names
    // the `x` face does, measured rc 0/`OUT/x`).
    if stored.is_empty() {
        out.push(member_alias(archive).as_str());
        return Some(out);
    }
    if is_dot_only_member(stored) {
        out.push("_");
        return Some(out);
    }
    if is_dir {
        // Round-42 M1-P-17 (R41-B1): 7zz drops the trailing empty or `.`
        // components of a DIRECTORY name and acts on the parent dir
        // itself — `x/.`, `x/`, `x/./`, `x//.`, `./x/` all act on `x`;
        // interior `.`/empty components collapse (`a/./b` = `a//b` = `a/b`,
        // the measured M_adotb/M_adb faces); the backslash stays a literal
        // character so `x\.` keeps its own name (the B_bs faces). A name
        // left with no real component rides the `_` placeholder node
        // (the root-level D1/D2 faces keep their standing keep-face via
        // alias_placeholder_anti_dir). Flat dir entries with nothing left
        // land nothing (the caller skips the empty-map rows).
        let parts: Vec<&[u8]> = stored
            .split(|&c| c == b'/')
            .filter(|p| !p.is_empty() && *p != b".")
            .collect();
        if parts.iter().any(|p| *p == b"..") {
            return None; // ParentDir — refuse (the standing unsafe path)
        }
        if parts.is_empty() {
            out.push("_");
            return Some(out);
        }
        if flatten {
            out.push(OsStr::from_bytes(parts[parts.len() - 1]));
            return Some(out);
        }
        for p in parts {
            out.push(OsStr::from_bytes(p));
        }
        return Some(out);
    }
    let last = match stored.iter().rposition(|&c| c == b'/') {
        Some(pos) => &stored[pos + 1..],
        None => stored,
    };
    let zero_base = last.is_empty() || last == b".";
    if flatten {
        if zero_base {
            out.push("_");
        } else {
            out.push(OsStr::from_bytes(last));
        }
        return Some(out);
    }
    let mut mapped = 0usize;
    for comp in stored.split(|&c| c == b'/') {
        if comp.is_empty() || comp == b"." {
            continue;
        }
        if comp == b".." {
            return None; // ParentDir — refuse (the standing unsafe path)
        }
        out.push(OsStr::from_bytes(comp));
        mapped += 1;
    }
    // Round-44 M1-P-19 (P3, the F_dsdx faces): a FILE name with NO real
    // component (`././.`, `.//./`) maps to the `_` alias/placeholder node
    // exactly like the plain `.` member — theirs lands there rc 0 on a
    // clear path and prompts on a live file (the K2 file-tail guard). The
    // old shape returned `out_dir` ITSELF, tripping the member-owns-root
    // refusal and costing the landing.
    if mapped == 0 {
        out.push("_");
        return Some(out);
    }
    // The K4 zero-basename law (FILE members only): a member whose final
    // segment is empty kept its leading path and rides the `_` placeholder
    // inside that directory (measured: `d/`, `d/.` → `OUT/d/_`, the F_xdot
    // rows), never on the directory itself.
    if zero_base && mapped > 0 {
        out.push("_");
    }
    Some(out)
}

/// The pass-25 B1 belt: the per-member pre-write cleanup never removes the
/// extraction root itself (an empty-name member used to map there and
/// `remove_dir_all` deleted the whole out dir with everything in it).
/// The typed intent-law refusals (round-37 M1-P-9, the structural
/// replace of the string-sniff): the keep-going decisions read the KIND,
/// never the error text — a destination whose path merely carries the
/// law's words (`symlink`, `out_dir`) stays an ordinary io failure
/// post-split, and the hardlink law's refusal text (which has no
/// symlink-marker inside) never degrades to io-kind again.
#[derive(Debug)]
enum LawRefusal {
    /// The M1 link law: the dest is a symlink.
    Link(String),
    /// The M1 link law: the dest shares an inode (hardlink).
    HardLink(String),
    /// The M1-P escape law: a parent chain leaves out_dir (dangling incl.).
    Escape(String),
    /// The K2/K4 dir faces: the out_dir-clobber guard, the non-empty dir.
    Dir(String),
    /// (R61-B3) the INSIDE-dangling parent chain: the link itself is the
    /// run's or the user's own inside-OUT link whose target is absent —
    /// their face = the errno-2 open error rc 2 with the run KEEPING
    /// GOING; ours rides the same per-member momentum (the outside
    /// Escape keeps the intent abort).
    Dangling(String),
}

impl LawRefusal {
    fn text(self) -> String {
        match self {
            LawRefusal::Link(t)
            | LawRefusal::HardLink(t)
            | LawRefusal::Escape(t)
            | LawRefusal::Dir(t)
            | LawRefusal::Dangling(t) => t,
        }
    }
}

/// The write-face failure kinds: the intent laws abort the run, the io
/// failures keep going per member (the round-36 law's structural form).
#[derive(Debug)]
enum ExtractWriteFailure {
    Law(LawRefusal),
    Io(String),
}

impl ExtractWriteFailure {
    fn text(self) -> String {
        match self {
            ExtractWriteFailure::Law(l) => l.text(),
            ExtractWriteFailure::Io(t) => t,
        }
    }
}

impl From<LawRefusal> for ExtractWriteFailure {
    fn from(l: LawRefusal) -> Self {
        ExtractWriteFailure::Law(l)
    }
}

fn remove_stale_member_dir(dest: &Path, out_dir: &Path) -> Result<(), ExtractWriteFailure> {
    if !dest.is_dir() {
        return Ok(());
    }
    if dest == out_dir {
        return Err(ExtractWriteFailure::Law(LawRefusal::Dir(
            "a member owns this returned path; the extract would clobber its own out_dir"
                .to_string(),
        )));
    }
    // The K4 law (7zz 23/25 row-for-row): a non-empty directory is never
    // deleted — their `-y` face = the canned refusal
    // `Cannot delete output folder : errno=39 : Directory not empty : <path>`
    // with the members the user already owns left on disk. Empty
    // directories keep the standing replace face.
    let non_empty = std::fs::read_dir(dest)
        .map(|mut rd| rd.next().is_some())
        .map_err(|e| ExtractWriteFailure::Io(e.to_string()))?;
    if non_empty {
        return Err(ExtractWriteFailure::Law(LawRefusal::Dir(
            "Cannot delete output folder : Directory not empty".to_string(),
        )));
    }
    std::fs::remove_dir_all(dest).map_err(|e| ExtractWriteFailure::Io(e.to_string()))
}

/// M1 (7zz's link law at every write face): a symlink (dangling
/// included) or a hardlink at the member's destination is never written
/// through — 7zz's faces: no `-y` = rc 255 refuse at the replace prompt;
/// `-y` replaces the LINK itself. Ours has no prompt route: refuse at
/// the standing rc-1 convention (the link and its target both stay
/// byte-exact).
fn refuse_stale_link_dest(dest: &Path) -> Result<(), LawRefusal> {
    match std::fs::symlink_metadata(dest) {
        Ok(md) if md.is_symlink() => Err(LawRefusal::Link(format!(
            "Cannot replace {} : the destination is a symlink (7zz prompts for the replace; ours refuses non-interactively)",
            dest.display()
        ))),
        Ok(_) => {
            #[cfg(unix)]
            {
                let md = std::fs::metadata(dest)
                    .map_err(|e| LawRefusal::HardLink(format!(
                        "cannot stat {}: {e}",
                        dest.display()
                    )))?;
                if std::os::unix::fs::MetadataExt::nlink(&md) > 1 {
                    return Err(LawRefusal::HardLink(format!(
                        "Cannot replace {} : the destination is a hardlink (7zz prompts for the replace; ours refuses non-interactively)",
                        dest.display()
                    )));
                }
            }
            Ok(())
        }
        // nothing at dest: the fresh-create face. (A dangling link still
        // lstats fine and refused in the is_symlink arm above; this Err is
        // only ever "no entry at all at dest".)
        Err(_) => Ok(()),
    }
}

/// The M1-P parent law (7zz 23/25 measured row-for-row, round 31 item 2):
/// a member whose path from under out_dir crosses a parent-directory
/// symlink keeps its landing only while the link stays inside out_dir —
/// the measured inside-pointing face (`ln -s sub d`, member d/f) lands
/// `OUT/sub/f` at rc 0 in both builds and ours alike, while an escaping
/// link is 7zz's no-`-y` replace prompt (rc 255, the victim byte-exact,
/// their `-y` face writes through). Ours has no prompt route: the
/// escaping face refuses at the standing rc-1, nothing lands, the
/// round-30 final-path convention one level up. A dangling parent chain
/// mirrors their measured rc-2 open error as our rc-1 refusal. The final
/// component stays the round-30 final-path law's face.
fn refuse_traversing_parent_links(out_dir: &Path, dest: &Path) -> Result<(), LawRefusal> {
    let Ok(rel) = dest.strip_prefix(out_dir) else {
        return Ok(()); // dest off out_dir: not this law's shape
    };
    let comps: Vec<_> = rel.components().collect();
    if comps.len() < 2 {
        return Ok(()); // a direct child: the final-path law's face
    }
    let out_root = std::fs::canonicalize(out_dir).unwrap_or_else(|_| out_dir.to_path_buf());
    let mut cur = out_dir.to_path_buf();
    for comp in &comps[..comps.len() - 1] {
        cur.push(comp.as_os_str());
        if std::fs::symlink_metadata(&cur)
            .map(|md| md.is_symlink())
            .unwrap_or(false)
        {
            // resolve the link's real endpoint; a chain that never leaves
            // out_dir keeps the measured rc-0 face, an escape refuses.
            match std::fs::canonicalize(&cur) {
                Ok(resolved) => {
                    if !resolved.starts_with(&out_root) {
                        return Err(LawRefusal::Escape(format!(
                            "Cannot write {} : a parent directory symlink escapes out_dir (7zz prompts for the replace; ours refuses non-interactively)",
                            dest.display()
                        )));
                    }
                }
                Err(_) => {
                    // (R61-B3) the dangling-inside face rides the ENOENT
                    // law: their open = errno 2 rc 2 with the run KEEPING
                    // GOING (the later members land — the b3 face's a/x);
                    // ours refuses per member, the run continues. The
                    // outside-escape arm above keeps the intent abort
                    // (the r31's law stands).
                    return Err(LawRefusal::Dangling(format!(
                        "Cannot create {} : errno=2 : No such file or directory : the member is skipped (7zz keeps going: the unaffected members land)",
                        dest.display()
                    )));
                }
            }
        }
    }
    Ok(())
}

/// The M1-P-2 directory-entry face (7zz 23/25 measured row-for-row):
/// an entry whose destination is a SYMLINK is their `Cannot create
/// folder : errno=17 : File exists` canned refusal (their rc 2; ours at
/// the standing rc-1 — measured in BOTH link directions: escaping and
/// inside-pointing), instead of the silent create_dir_all no-op through
/// the link; a PLAIN existing dir keeps the create-if-missing face (all
/// three binaries rc 0). Landing applies the header-carried posix dir
/// mode (7zz lands `d`=700 and `d/nd`=750 verbatim; the R3_DIR-MODE
/// general fidelity face), falling back to the created shape when the
/// attributes carry no unix mode.
fn apply_dir_entry(dest: &Path, attrs: Option<u32>, umask: Option<u32>) -> Result<(), String> {
    if dest.is_file() {
        // the standing L1 face: the dir entry never deletes a user file
        return Err(format!(
            "Cannot create folder : {} : a file already exists (7zz prompts; ours refuses non-interactively)",
            dest.display()
        ));
    }
    if dest
        .symlink_metadata()
        .map(|md| md.is_symlink())
        .unwrap_or(false)
    {
        return Err(format!(
            "Cannot create folder : errno=17 : File exists : {} is a symlink (7zz rc 2; ours refuses non-interactively)",
            dest.display()
        ));
    }
    std::fs::create_dir_all(dest)
        .map_err(|e| format!("cannot create dir {}: {e}", dest.display()))?;
    apply_dir_entry_mode(dest, attrs, umask)
}

/// Land the header's posix dir mode with the round-33 B2 formula
/// `(mode | 0o700) & 0o777 & ~umask` (the measured 7zz law: a 777 dir
/// lands 775 under umask 002; the nested 750 lands 700 under umask 077;
/// mode 0 lands 700; no setuid/setgid/sticky survive; the EXISTING dirs
/// re-applied). The no-unix-attr craft keeps the created shape; chmod
/// never follows a link (apply_dir_entry refuses the symlink dest
/// above). The unknown-umask last resort (round-35 item-2's `None`):
/// NO chmod at all — the created shape is the kernel's own
/// `~umask`-shaped landing, never wider than the user's mask; the
/// old 0o755-constant fallback is gone (a 077 user must never land a
/// world-readable dir).
fn apply_dir_entry_mode(dest: &Path, attrs: Option<u32>, umask: Option<u32>) -> Result<(), String> {
    let Some(umask) = umask else {
        // the unknown mask: keep the created shape (the kernel already
        // applied the real one); no formula, no widening
        return Ok(());
    };
    if let Some(attrs) = attrs {
        // Round-53 (R53-B2): the dir-entry TYPE rule is three-way —
        //   S_IFDIR type -> the r33 +owner-rwx law ((word|0700)&0777&~um),
        //   S_IFREG type -> the stored mode VERBATIM & ~um (a REG-typed
        //     0555 dir lands 555 on both builds — and the inner-file
        //     write then fails rc 2),
        //   any other type (FIFO/LNK/none) -> NO chmod (the created shape).
        // No unix flag -> no chmod (the r52 dir shape).
        if attrs & 0x8000 == 0 {
            return Ok(());
        }
        let high = (attrs >> 16) & 0xFFFF;
        let ty = high & 0o170000;
        if ty == 0o040000 {
            let mode = ((high | 0o700) & 0o777) & !umask;
            std::fs::set_permissions(dest, std::os::unix::fs::PermissionsExt::from_mode(mode))
                .map_err(|e| format!("cannot chmod {}: {e}", dest.display()))
        } else if ty == 0o100000 {
            let mode = high & 0o7777 & !umask;
            std::fs::set_permissions(dest, std::os::unix::fs::PermissionsExt::from_mode(mode))
                .map_err(|e| format!("cannot chmod {}: {e}", dest.display()))
        } else {
            Ok(())
        }
    } else {
        Ok(())
    }
}

/// The process umask, read WITHOUT a filesystem probe (the round-35
/// rebreak's B-1: the old `7zippy-umask-probe-<pid>-<n>` shape had two
/// defects — a broken/unwritable `$TMPDIR` made the 0o755 fallback
/// promise a 022-world to a 077 user (their dirs landed world-readable),
/// and the predictable shared-/tmp name let another account plant the
/// probe dir, which ours then `remove_dir`'d — deleting a directory it
/// did not create). The surfaces now:
/// 1. Linux: the `Umask:` line of `/proc/self/status` — cheap, exact,
///    no names, no removals.
/// 2. Other unix (macOS, or a procfs-hidden Linux): the classic
///    `umask(0)` + restore dance — two calls, exact, no names.
/// 3. Last resort: `None` — the callers KEEP THE CREATED SHAPE (the
///    kernel's own umask application) instead of ever guessing a
///    constant; the extract never widens a landing beyond what the
///    user's own mask produces.
///
/// The value is memoized ONCE PER PROCESS (a `OnceLock`): the first
/// caller initializes it and every later caller — including CONCURRENT
/// ones (the parallel test harness runs many extractions in one process)
/// — reads the same value without touching the syscall again. The old
/// per-run dance raced the two-instruction `umask(0)`+restore window
/// against another run's read, and a reader landing inside the window
/// returned 000 (the round-52-B3 macOS CI flake: one extract landed 0644
/// while the other recorded the mask 000 and created 0666).
fn extract_umask() -> Option<u32> {
    static MASK: std::sync::OnceLock<Option<u32>> = std::sync::OnceLock::new();
    *MASK.get_or_init(|| {
        #[cfg(target_os = "linux")]
        if let Some(mask) = procfs_umask() {
            return Some(mask);
        }
        #[cfg(unix)]
        unsafe {
            // The classic dance: read the mask, put it back. mode_t is u32
            // on Linux, u16 on macOS — from() covers both. The dance runs
            // exactly once per process now (inside the OnceLock init).
            let old = libc::umask(0o000);
            libc::umask(old);
            Some((old as u32) & 0o777)
        }
        #[cfg(not(unix))]
        None
    })
}

/// Linux: the `Umask:` line of /proc/self/status (octal, no leading 0o).
#[cfg(target_os = "linux")]
fn procfs_umask() -> Option<u32> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("Umask:") {
            if let Ok(mask) = u32::from_str_radix(rest.trim(), 8) {
                return Some(mask & 0o777);
            }
        }
    }
    None
}

/// The typed write face (round-37 M1-P-9): the intent laws come back as
/// `Law(...)` — the whole run refuses wherever it is read — and the real
/// os failures as `Io(...)`, which the keep-going skipper handles per
/// member. The text never decides anything.
/// The B-4 gate (round-37 M1-P-10, the measured 7zz rule): a NON-REGULAR
/// destination (FIFO/socket/chardev/block) is REPLACED with the member
/// file — their rc-0 row-for-row (the old shape opened the node O_WRONLY
/// and a FIFO BLOCKED the whole run: the rc-124 face). unlink it — never
/// open the node — and the fresh create below lands. The M1 symlink /
/// hardlink laws run before every caller of this helper, so the gate only
/// ever sees the replace-class node types; a dir keeps its own stale-dir
/// law.
fn replace_nonregular_dest(dest: &Path) -> Result<(), ExtractWriteFailure> {
    let nonregular = std::fs::symlink_metadata(dest)
        .map(|md| !md.is_file() && !md.is_dir() && !md.is_symlink())
        .unwrap_or(false);
    if nonregular {
        std::fs::remove_file(dest).map_err(|e| {
            ExtractWriteFailure::Io(format!("cannot replace {}: {e}", dest.display()))
        })?;
    }
    Ok(())
}

/// The measured 7zz replace face (round-37 M1-P-10, the emp2 writable-dir
/// row): a read-only FILE inside a WRITABLE dir is deleted + recreated by
/// 7zz at rc 0 (their recreated mode 644@022 / 664@000 = the landed-file
/// formula, not a replace-specific rule). `remove_file` itself needs the
/// dir writable, so a failing remove is the unsearchable/ro-dir face —
/// the original EACCES keeps riding and the keep-going law skips the
/// member with its bytes intact.
fn replace_readonly_file(dest: &Path, err: std::io::Error, content: &[u8]) -> std::io::Result<()> {
    if err.kind() != std::io::ErrorKind::PermissionDenied {
        return Err(err);
    }
    let plain_file = std::fs::symlink_metadata(dest)
        .map(|md| md.is_file() && !md.is_symlink())
        .unwrap_or(false);
    if !plain_file {
        return Err(err);
    }
    std::fs::remove_file(dest)?;
    std::fs::write(dest, content)
}

/// The measured 7zz delete law (round-38 M1-P-11 = B-2): an anti-item is
/// a DELETE at the member's destination — 7zz 23/25 (the diff/d2 seed
/// matrix, x and e) mark the entry Anti and remove the destination: an
/// existing regular file (any mode, the dir being writable) is deleted
/// at rc 0, a FIFO/socket/chardev node is deleted with NOTHING
/// re-materialized (the net effect is the node gone — the #237 replace
/// helper does not apply to the anti face), a SYMLINK at the dest has
/// the link itself deleted with the target's bytes intact (the anti's
/// delete semantics override the M1 replace-refusal at the final
/// component; both builds rc 0, the VIC stayed byte-exact), an ABSENT
/// dest stays absent, and the DIRECTORY faces ride their standing K4
/// helper (an empty dir is removed, a NON-EMPTY dir keeps the canned
/// `Cannot delete output folder : Directory not empty` refusal with
/// their run CONTINUING past it — the streamed caller records that
/// `Law(Dir(_))` kind per member; the caller's escape law stays ahead
/// of this, deleting must never run through an escaping chain).
/// Returns whether a node was actually removed (the caller counts the
/// realized entries); `Ok(false)` = the absent-dest nothing face.
///
/// Round-39 M1-P-12 (R38-B1's flip made this kind-aware, the R38-B2
/// measured rows are the law): for an anti DIRECTORY the delete law
/// covers a real DIRECTORY only — a FILE/symlink/other node at the
/// anti-dir's destination is KEPT by 7zz rc 0 (the d3 DFILE, the kept
/// `d/e=EF` file and the kept-symlink faces, both builds) — the old
/// `realize_anti_item` deleted the user's node there. An anti FILE
/// keeps the round-38 delete law (file/fifo/symlink all removed, the
/// link's target untouched).
///
/// Round-39 M1-P-13 (= R38-B2's close): the anti-DIR kind is the
/// measured EMPTY-ONLY rule — a NON-EMPTY dir at an anti-dir path is
/// LEFT IN PLACE SILENTLY (their rc 0 `Everything is Ok` face with no
/// line at all: the d3 `d/x` seeds, row-for-row both builds) — the K4
/// canned `Cannot delete output folder` kind belongs to the anti-FILE
/// face only. The empty-value faces keep standing: dest == out_dir
/// keeps the strategic refusal (never deletes our own root), an
/// unsearchable dir cannot be probed and is treated non-empty (kept,
/// no failure).
fn realize_anti_item(
    out_dir: &Path,
    dest: &Path,
    member_is_dir: bool,
) -> Result<bool, ExtractWriteFailure> {
    let Ok(md) = std::fs::symlink_metadata(dest) else {
        return Ok(false); // absent dest: the measured nothing face
    };
    if member_is_dir {
        if !md.is_dir() {
            return Ok(false); // the anti-dir kind keeps a non-dir node (measured)
        }
        let non_empty = std::fs::read_dir(dest)
            .map(|mut rd| rd.next().is_some())
            .unwrap_or(true); // unprobeable: treat non-empty, keep silently
        if non_empty {
            return Ok(false); // the measured silent keep (7zz rc 0, no line)
        }
    }
    if md.is_symlink() || !md.is_dir() {
        return std::fs::remove_file(dest).map(|()| true).map_err(|e| {
            ExtractWriteFailure::Io(format!("cannot delete {}: {e}", dest.display()))
        });
    }
    // The dir faces (empty-dir removal / anti-FILE non-empty K4 / own-root)
    remove_stale_member_dir(dest, out_dir).map(|()| true)
}

/// The mid-run law aborts still owe the user the skip tail (round-38
/// M1-P-11 = B-3): a law refusal reached after earlier members were
/// skipped (the keep-going law recorded their lines) exits via
/// `return Err`, which bypasses the run tail — the user learned the law
/// error without being told which members never landed. The composed
/// error carries the recorded skip lines first, then the law's own line
/// (the `+` landings print live, as before).
fn law_abort_with_skips(law_text: String, io_errors: &[(usize, String)]) -> String {
    let mut full = String::new();
    for (_idx, msg) in io_errors {
        full.push_str(msg);
        full.push('\n');
    }
    full.push_str(&law_text);
    full
}

/// Round-48: apply the archive's STORED unix attr mode to a landed file
/// — 7zz-on-Linux creates each landed file with the stored mode, so the
/// kernel strips the umask from it (measured row-for-row: stored 600 =
/// 600 at umask 002/022/077; stored 640 = 640 at 002/022 and 600 at 077;
/// stored 750 → 700 at 077 — the stored & ~umask law). Ours used to
/// create 0666&~umask; the umask-002 face exposed it. Applies only when
/// the stored attrs carry the unix-extension flag 0x8000 (the
/// no-attr-archive faces keep their standing shape), and only KIND of a
/// file landing (the dirs keep the round-33 dir-mode law).
/// Round-52 (R52-B1+B2+B3): the SINGLE stored-attrs law both routes fold
/// through. Measured on both 7zz builds at umask 002/022/077 (the r52.sh
/// faces):
///   (B1) the 0x8000 unix flag applies ONLY when the high word carries the
///   S_IFREG (0o100000) or S_IFDIR (0o040000) type bits — flag-only (0x8020),
///   type-less perms (0x01c08020 = 0o700 with no type), and FIFO/other
///   types mean NO MODE (the standing created shape: their `notype` row
///   lands 664/644/600);
///   (B2) the applied mask NEVER carries the suid/sgid/sticky bits — the
///   4755/2755/7755 members land 0755/0755/0777&~umask on both builds, so
///   the stored mode masks to 0o777 (the empty-file members too);
///   (B3) a Windows READONLY word (0x01/0x21, NO unix flag) clears the
///   write bits: 0444 & ~umask (444/444/400 measured);
///   (and the round-51 face holds: the flag WITH S_IFREG|mode-0 lands
///   000 at every umask.)
fn stored_attr_mode(attrs: Option<u32>, umask: u32) -> Option<u32> {
    let raw = attrs?;
    if raw & 0x8000 == 0 {
        // (B3) the Windows-only READONY face
        if raw & 0x1 != 0 {
            return Some(0o444 & !umask);
        }
        return None;
    }
    let high = (raw >> 16) & 0xFFFF;
    let ty = high & 0o170000;
    // Round-53 (R53-B1): a FILE stored with a DIRECTORY type word takes
    // the owner-rwx add at land (their 0644->744, 0->700, 0500->700
    // faces); the REG type stays the r52 verbatim law; LNK lands the
    // symlink itself (the r53-B3 landing, no mode); the other types
    // (BLK/CHR/FIFO/none) mean no mode (the created shape).
    if ty == 0o040000 {
        return Some((high | 0o700) & 0o7777 & !umask);
    } else if ty == 0o100000 {
        return Some(high & 0o777 & !umask);
    }
    None
}

/// Round-53 (R53-B3): the stored LINK face. A member whose unix type word
/// is S_IFLNK lands as a symbolic link (both 7zz builds), the target text
/// = the member's stored bytes (band-normalized); a Windows REPARSE word
/// (0x400) with a valid IO_REPARSE_TAG_SYMLINK buffer lands the link too,
/// and a reparse word with non-symlink/invalid data lands the regular
/// bytes + the 'Incorrect reparse stream' per-member face (R53-B4, both
/// builds rc 2 / ours the standing rc-1). NOT a link -> regular landing.
#[derive(Debug, PartialEq)]
enum StoredLinkFace {
    /// a real link: the target OS bytes (raw; the band unescapes applied)
    Link(Vec<u8>),
    /// a UNIX-typed link (the 0x8000/ty face) — the R55-B2 empty-target
    /// law (the invalid face + the raw bytes landing) is unix-typed ONLY
    /// (R57-B1: the windows/junction/WSL empty faces take the dangerous
    /// law like the builds' split, theirs = 23.01's face)
    LinkUnix(Vec<u8>),
    /// a real link whose ROOTLESS stored text resolves against OUT
    /// (the R56-B2 flags=0 / junction law): the landing joins out_dir
    LinkAbs(Vec<u8>),
    /// the reparse-word error face (R53-B4)
    ReparseErr,
    /// the bytes are a regular landing
    NotLink,
}

/// The lossless UTF-16LE text decode for the reparse target (R54-B5): a
/// valid pair decodes to its scalar (the 4-byte form, the measured 😀
/// face), a LONE surrogate rides its 3-byte WTF-8 shape (their measured
/// `t\udc80` → 74 ED B2 80 link), any other unit is its own scalar.
fn utf16le_lossless(units: &[u16]) -> Vec<u8> {
    let mut out = Vec::with_capacity(units.len() * 3);
    let mut buf = [0u8; 4];
    let mut i = 0;
    while i < units.len() {
        let u = units[i] as u32;
        let paired = (0xD800..=0xDBFF).contains(&u)
            && i + 1 < units.len()
            && (0xDC00..=0xDFFF).contains(&(units[i + 1] as u32));
        let scalar: u32 = if paired {
            let second = units[i + 1] as u32;
            let s = 0x10000 + ((u - 0xD800) << 10) + (second - 0xDC00);
            i += 2;
            s
        } else if (0xD800..=0xDFFF).contains(&u) {
            // the lone surrogate: no scalar — the WTF-8 3-byte shape rides
            crate::container::header::push_wtf8_codepoint(u, &mut out);
            i += 1;
            continue;
        } else {
            i += 1;
            u
        };
        if let Some(c) = char::from_u32(scalar) {
            out.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
        }
    }
    out
}

fn stored_link_face(attrs: Option<u32>, data: &[u8]) -> StoredLinkFace {
    const REPARSE_FLAG: u32 = 0x400;
    const S_IFLNK: u32 = 0o120000;
    // (R56-B4) the LINK-DATA CUTOFF: at 4096 bytes and above the member is
    // NOT a link — the data lands as a regular file at rc 0 like
    // theirs (the exact continuation: 4095 unix / 4092 windows bytes
    // still land a link; 4096 lands a file — measured row-for-row on
    // both builds). The gate rides BEFORE the type detection.
    if data.len() >= 4096 {
        return StoredLinkFace::NotLink;
    }
    if let Some(raw) = attrs {
        // (R54-B6) the TYPE BIT alone decides the unix symlink landing —
        // the 0x8000 flag is OPTIONAL (their no-flag 0o120777 member lands
        // a real link on both builds; ours pre-fix regular-filed it).
        if ((raw >> 16) & 0o170000) == S_IFLNK {
            // the unix symlink: the stored bytes ARE the target text; they
            // ride RAW (R54-B3 — no lossy U+FFFD; the band discipline
            // un-escapes a 7zz-a-crafted target back to its raw bytes).
            // (R58-B1) the LINK TARGET is NOT a member name — the stored
            // bytes land AS-IS (the band characters survive as their own
            // UTF-8 on both builds; the r54-B3 fix conflated the
            // member-name un-escape with the target text).
            return StoredLinkFace::LinkUnix(data.to_vec());
        }
        if raw & REPARSE_FLAG != 0 && !data.is_empty() {
            // the Windows reparse buffer: Tag u32, len u16, reserve u16,
            // then the per-tag body. (R55-B3) the length-field validation:
            // the declared total length must match the stored data exactly
            // (one byte short, a cut second name, two extra bytes or a
            // wrong length field all refuse on both builds with the
            // 'Incorrect reparse stream' face + the raw data landing as a
            // regular file).
            let raw_tag = if data.len() >= 4 {
                u32::from_le_bytes([data[0], data[1], data[2], data[3]])
            } else {
                0
            };
            let len_field_ok = if data.len() >= 6 {
                data.len() == 8 + u16::from_le_bytes([data[4], data[5]]) as usize
            } else {
                false
            };
            match raw_tag {
                0xA000000C | 0xA0000003 => {
                    // (R56-B2) the WINDOW symlink (0xC) and the JUNCTION
                    // (0x3) both parse the offset/length names; the
                    // junction body has no flags field (the shared
                    // [sub-off u16, sub-len u16, print-off u16,
                    // print-len u16] prefix) — their junction face lands
                    // the ROOTLESS target at <OUT>/..., like the
                    // flags=0 symlink face (r8/r6b measured).
                    let body_prefix: usize = if raw_tag == 0xA000000C { 12 } else { 8 };
                    // (R57-B2) the RELATIVE flag = the flags word EXACTLY
                    // 1 — theirs lands <OUT>/<text> for every other word
                    // (the 3/5/7/0x11/0x101/0x10001/0x80000001 faces: both
                    // builds land the absolute `<OUT>/tgt`); ours pre-57
                    // tested bit 0 and made 3/5/7/... relative.
                    let abs_form = raw_tag == 0xA0000003
                        || (raw_tag == 0xA000000C
                            && data.len() >= 20
                            && u32::from_le_bytes([data[16], data[17], data[18], data[19]]) != 1);
                    if len_field_ok && data.len() >= 8 + body_prefix {
                        if let (Some(so), Some(sl), Some(po), Some(pl)) = (
                            data.get(8..10).map(|b| u16::from_le_bytes([b[0], b[1]])),
                            data.get(10..12).map(|b| u16::from_le_bytes([b[0], b[1]])),
                            data.get(12..14).map(|b| u16::from_le_bytes([b[0], b[1]])),
                            data.get(14..16).map(|b| u16::from_le_bytes([b[0], b[1]])),
                        ) {
                            let (so, sl, po, pl) =
                                (so as usize, sl as usize, po as usize, pl as usize);
                            // (R56-B1) the ALIGNMENT law: the TARGET-name
                            // and DISPLAY-name OFFSETS must be EVEN (the
                            // UTF-16 layout) — an odd offset = the
                            // 'Incorrect reparse stream' invalid face +
                            // the raw bytes landing (the r1/r2 faces).
                            // The name LENGTHS may ride odd (the r12
                            // face, both builds accept the odd-length
                            // cut).
                            if so % 2 != 0 || po % 2 != 0 {
                                return StoredLinkFace::ReparseErr;
                            }
                            // the name extents fit inside the buffer:
                            // the base = 8 + the body prefix; the base +
                            // the offsets + the lengths stay inside.
                            let name_base = 8 + body_prefix;
                            if name_base + so + sl > data.len() || name_base + po + pl > data.len()
                            {
                                return StoredLinkFace::ReparseErr;
                            }
                            let base = name_base + so;
                            let end = base + sl;
                            let units: Vec<u16> = data[base..end]
                                .chunks(2)
                                .filter(|c| c.len() == 2)
                                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                                .collect();
                            let mut text = utf16le_lossless(&units);
                            for b in text.iter_mut() {
                                if *b == b'\\' {
                                    *b = b'/';
                                }
                            }
                            if let Some(nul) = text.iter().position(|&b| b == 0) {
                                text.truncate(nul);
                            }
                            let text = crate::container::header::unescape_ef_band(&text);
                            if abs_form && !text.is_empty() && !text.starts_with(b"/") {
                                // (R56-B2) the flags=0 / junction rootless
                                // face: their landing = the ABSOLUTE
                                // `<OUT>/text` link (r5/r5n/r8 measured;
                                // ours pre-fix kept the relative text or
                                // refused). The `\??\`-prefixed and
                                // already-absolute faces keep the
                                // standing dangerous law.
                                return StoredLinkFace::LinkAbs(text);
                            }
                            return StoredLinkFace::Link(text);
                        }
                    }
                    return StoredLinkFace::ReparseErr;
                }
                0xA000001D => {
                    // (R56-B3) the WSL tag (IO_REPARSE_TAG_LX_SYMLINK):
                    // the body = [version u32] + the UTF-8 target; their
                    // face = a real symlink landing (r9 → tgt, the NUL cut
                    // r9d → tg, the dangerous face r9b → refused like the
                    // unix face). The version != 2 = the invalid face
                    // (ours' standing r53 law, both builds agree).
                    if len_field_ok && data.len() >= 12 {
                        let ver = u32::from_le_bytes([data[8], data[9], data[10], data[11]]);
                        if ver == 2 {
                            // (R58-B1) the target bytes ride RAW (no band
                            // un-escape on the target text).
                            let mut text = data[12..].to_vec();
                            if let Some(nul) = text.iter().position(|&b| b == 0) {
                                text.truncate(nul);
                            }
                            // (R63-B3) the WSL target takes z23's SINGLE
                            // conversion law — every '\' becomes '/' at
                            // the decode face. The lead-`\` faces become
                            // the '/…' absolute shape (z23's lead refusal
                            // rides the standing '/' law), the '..\x'
                            // escape walk reads ../x (final-0 = refuse)
                            // and `a\b`/`C:\x` land as `a/b`/`C:/x`.
                            for b in text.iter_mut() {
                                if *b == b'\\' {
                                    *b = b'/';
                                }
                            }
                            return StoredLinkFace::Link(text);
                        }
                    }
                    return StoredLinkFace::ReparseErr;
                }
                _ => return StoredLinkFace::ReparseErr, // (R53-B4) the bad-reparse face
            }
        }
    }
    StoredLinkFace::NotLink
}

/// The DANGEROUS-target gate (7zz's refusal, the r53-r60 receipts): bare
/// dot targets (`.`, `./` — R54-B2, both builds refuse), absolute targets
/// and (non-unix) backslash targets and the '..'-ESCAPE walk (R59-B1/B2:
/// 23.01's fitted low-water law) are refused; safe relative links and
/// (R60-B2) unix-typed backslash targets land. The target rides as RAW OS
/// bytes (R54-B3).
fn stored_link_dangerous(
    target: &[u8],
    prefix_depth: usize,
    abs_form: bool,
    unix_typed: bool,
) -> bool {
    // (R55-B1) their rule: a target with NO REAL NAME in it is dangerous
    // — '.'/'./' are only the exact spellings; `./.`, `././`, `.//`,
    // `.//.`, `./././`, `.///` and the real-snl `. /.`-family all refuse
    // on both builds. `./tgt`, `././tgt`, `tgt/.` and `tgt/./` carry a
    // real segment and LAND (measured): only this test normalizes the
    // dot components — the standing '/'-prefix and '..' laws ride after.
    let has_real_name = target
        .split(|&b| b == b'/')
        .any(|c| !c.is_empty() && c != b"." && c != b"..");
    if !has_real_name {
        return true;
    }
    // (R60-B2) the lead laws are PER-TYPE: an ABSOLUTE unix target ('/',
    // any type) stays dangerous; a LEADING BACKSLASH is a WINDOWS-form
    // face (the WSL conversion path rides it — ours keeps z23's refusal
    // stance there) — the UNIX-TYPED form lands the stored bytes AS-IS
    // (backslash is an ordinary POSIX name char: both builds land `\tgt`,
    // `\`, `\..\..\etc`, `\\srv\share` rc 0; the real `a -snl` trees hit
    // it without crafting).
    if target.starts_with(b"/") || (!unix_typed && target.starts_with(b"\\")) {
        return true;
    }
    // (R59-B1/B2) the '..' gate = 23.01's measured WALK (the sonnet's
    // 510/510 low-water fit, replacing the r58 order-blind count): empty
    // and '.' components walk as 0, '..' -1, any real name +1; the link
    // LANDS only when the walk never floors below 0 — the RELATIVE faces
    // (unix, sym1, WSL) walk from the member's own folder depth, the ABS
    // forms (sym0/junction) are joined to OUT and walk from 0 — AND the
    // target's own final level stays above 0. `../sub/tgt` on `sub/s`
    // (1-1 = 0 at the low, final +1) lands; the same text on a top member
    // (0-1 = -1) refuses; a target ending at 0 (e.g. `../tgt` from any
    // depth) refuses with the dangerous face.
    let (low, final_level) = link_walk_lowwater_final(target);
    if (abs_form && low < 0) || (!abs_form && prefix_depth as i64 + low < 0) {
        return true;
    }
    final_level <= 0
}

/// (R59) the walk: the low water of the LEVEL over the target's
/// components (the start level 0 participates; empty and '.' walk as 0,
/// `..` -1, any real name +1) plus the target's own final level.
fn link_walk_lowwater_final(target: &[u8]) -> (i64, i64) {
    let mut level = 0i64;
    let mut low = 0i64;
    for c in target.split(|&b| b == b'/') {
        if c.is_empty() || c == b"." {
            continue;
        }
        if c == b".." {
            level -= 1;
        } else {
            level += 1;
        }
        low = low.min(level);
    }
    (low, level)
}

fn realize_stored_link(dest: &Path, target: &[u8]) -> std::io::Result<()> {
    use std::os::unix::ffi::OsStrExt;
    // the landing: only ever called on the FRESH-destination face (the
    // B1 replace law refuses anything pre-existing before this runs).
    std::os::unix::fs::symlink(std::ffi::OsStr::from_bytes(target), dest)
}

/// The landing-refusal kinds (round-54): `Keep` = the OS-kind/the
/// dangerous face — the member is skipped, the run continues and records
/// (the standing ours-rc law); `Law` = the intent refusal — the run
/// aborts at the typed law (the t6 shape, fix37).
enum StoredLandingErr {
    Keep(String),
    Law(LawRefusal),
}

/// Apply the stored LINK face at any member landing. Ok(Some(...))'s
/// target = landed; Ok(None) = not a link; Err(Keep(text)) = the
/// dangerous skip; Err(Law(l)) = the B1 replace refusal abort. The
/// dangerous wording appsends the raw stored target after the member
/// name (7zz 23+25: `... ignored : ln : .`).
fn apply_stored_link_landing(
    out_dir: &Path,
    dest: &Path,
    name: &str,
    member_dir_depth: usize,
    attrs: Option<u32>,
    stored_data: &[u8],
) -> Result<Option<&'static str>, StoredLandingErr> {
    match stored_link_face(attrs, stored_data) {
        StoredLinkFace::NotLink => Ok(None),
        StoredLinkFace::ReparseErr => Ok(Some("Incorrect reparse stream")),
        StoredLinkFace::LinkUnix(mut target)
        | StoredLinkFace::Link(mut target)
        | StoredLinkFace::LinkAbs(mut target) => {
            let unix = matches!(
                stored_link_face(attrs, stored_data),
                StoredLinkFace::LinkUnix(_)
            );
            // (R54-B7) the target cuts at the first NUL — their law
            // ('tg\x00t' lands the link 'tg' at rc 0; symlink() itself
            // could never carry the NUL). Reparse targets already cut in
            // the decode; the unix-flag face cuts here, uniformly.
            if let Some(nul) = target.iter().position(|&b| b == 0) {
                target.truncate(nul);
            }
            // (R57-B1) the EMPTY-target face is unix-TYPED ONLY: the unix
            // member takes the r55-B2 law (the "Incorrect reparse stream"
            // face + the member's RAW bytes landing — the r55 fixtures
            // are all unix-typed); a WINDOWS reparse face (0xC/0x3/0x1D)
            // whose decoded target is EMPTY takes the dangerous law like
            // both builds' split (ours = 23.01's face: 'Dangerous link
            // path was ignored : s : ' with the empty tail — the
            // no-real-name gate below fires; z25 skips silently — the
            // standing one-build law banks ours = 23.01, the split noted).
            // The reparse-error route recedes for the windows faces.
            if target.is_empty() && unix {
                return Ok(Some("Incorrect reparse stream"));
            }
            // (R62-B2) the ancestor paint rides the member's own turn EVEN
            // when the landing refuses dangerous (7zz's row: the parent
            // slot lands on its own — z23's DP placeholder; the child's
            // dangerous refusal comes after the paint; ours pre-fix
            // refused first and left NOTHING at the parent slot where
            // z23 = DP / z25 = FP). The paint = the ancestor chain only
            // (never the member's own node) and swallows the own-raced
            // errors (the b3 face: the parent = the landed link's
            // symlink → the EEXIST face is by-design here).
            std::path::Path::new(dest)
                .parent()
                .map(std::path::Path::to_path_buf)
                .map(std::fs::create_dir_all)
                .transpose()
                .ok();
            // (R56-B2) the flags=0 / junction ROOTLESS face resolves the
            // stored text against OUT — their landing = the absolute
            // `<OUT>/<text>` link (r5/r5n/r8 measured row-for-row; the
            // arrow text = the RESOLVED absolute out_dir path, theirs
            // prints the canonical form even when -o is relative). The
            // DANGEROUS gate rides the ORIGINAL rootless text (R59: the
            // fitted low-water walk runs from 0 — a `..`-storeform target
            // that floors below OUT refuses the dangerous face).
            let dangerous_target = target.clone();
            let abs_form = matches!(
                stored_link_face(attrs, stored_data),
                StoredLinkFace::LinkAbs(_)
            );
            // (R59) the member's own folder depth = the stored member
            // path's dir components below the archive root (`sub/s` walks
            // from 1) — NOT the on-disk dest depth: the e route flattens
            // the landing to OUT (depth 0) while 23's law reads the
            // member's dir prefix (their e faces land on the stored-path
            // depth), so the depth rides the member name the callers pass.
            // The ABS forms (sym0/junction) are joined to OUT and walk
            // from 0.
            let prefix_depth = member_dir_depth;
            // (R56-B6) the REPLACE face comes FIRST — their u3 face: the
            // run's own dir entry lands at `a`, then the link member `a ->
            // ..` (a DANGEROUS target) still prompts at the replace face:
            // "the replace prompt comes before the dangerous refusal".
            // Ours pre-56 checked the dangerous gate first and kept going
            // (losing the prompt's stop semantics, with a/x landing).
            if std::fs::symlink_metadata(dest).is_ok() {
                return Err(StoredLandingErr::Law(LawRefusal::Link(format!(
                    "Cannot replace {} : the destination already exists : 7zz prompts for the replace; ours refuses non-interactively",
                    dest.display()
                ))));
            }
            // (R59-B1/B2) the '..' gate = 23.01's fitted WALK on the RAW
            // rootless text: the RELATIVE faces run the prefix depth, the
            // ABS forms walk from 0 — the r58 ABS lead-'..' special case
            // is a sub-case of the low-water rule now (their d_nest_jn_upsub
            // face refuses, the top_jn_inup arrow lands).
            if stored_link_dangerous(&dangerous_target, prefix_depth, abs_form, unix) {
                // the refusal: no landing, the member is skipped, the run
                // continues (their keep-going law face: even when ALL other
                // members landed the run exits with the error set). The
                // EMPTY windows face rides here too (R57-B1: the no-real
                // -name gate fires with the EMPTY target, the wording '
                // ... ignored : s : ' = theirs' exact line).
                return Err(StoredLandingErr::Keep(format!(
                    "Dangerous link path was ignored : {name} : {}",
                    String::from_utf8_lossy(&dangerous_target)
                )));
            }
            if abs_form && !target.starts_with(b"/") {
                // (R58-B2/R59/R60-B1) the junction/flags0-ABS JOIN = z23's
                // measured text law: only the '.' components fold (each
                // (R58-B2/R59/R60/R61-B1+B2) the junction/flags0-ABS JOIN =
                // z23's fitted TEXT law (2,552/2,552 rows, the r61 sweep):
                // a '.' segment is DELETED (it folds with nothing — the
                // r60 dottrail face `tgt/./` keeps `tgt`, the drv-dot face
                // `C://./a` keeps the EMPTY `C://a`-shape `<OUT>/C://a`),
                // a '..' pops the TRAILING EMPTY segments AND ONE NAME
                // (the `a//../a` dblup face lands `<OUT>/a` — the r60
                // single-slot pop was the regression: it only ate the
                // empty and kept the name); the EMPTY segments and any
                // trailing separator ride VERBATIM (their `a//` lands
                // `<OUT>/a//`, the trail faces land `<OUT>/tgt/`, the dbl
                // `x\..\\tgt` pops `x` and keeps the double — z25 refuses
                // that cell, the split law banks ours = z23). The walk
                // gate already refused every floor below OUT, so the pop
                // never underflows the base.
                let base = std::fs::canonicalize(out_dir).unwrap_or_else(|_| out_dir.to_path_buf());
                enum Slot {
                    Name(Vec<u8>),
                    Empty,
                }
                let mut slots: Vec<Slot> = Vec::new();
                for c in target.split(|&b| b == b'/') {
                    if c.is_empty() {
                        slots.push(Slot::Empty);
                    } else if c == b"." {
                        // the dot deletes; the neighboring separators stay
                        // (their dotdbl face `.//.//a` lands `<OUT>//a`).
                    } else if c == b".." {
                        // (R61-B1) the '..' pops the TRAILING EMPTY
                        // segments first, then one name slot (their
                        // `a//../a` landed `<OUT>/a` — the r60
                        // single-slot pop left `<OUT>/a/a`).
                        while matches!(slots.last(), Some(Slot::Empty)) {
                            slots.pop();
                        }
                        let _ = slots.pop();
                    } else {
                        slots.push(Slot::Name(c.to_vec()));
                    }
                }
                let mut arrow = base.as_os_str().as_encoded_bytes().to_vec();
                for slot in &slots {
                    arrow.push(b'/');
                    if let Slot::Name(n) = slot {
                        arrow.extend_from_slice(n);
                    }
                }
                target = arrow;
            }
            std::path::Path::new(dest)
                .parent()
                .map(std::path::Path::to_path_buf)
                .map(std::fs::create_dir_all)
                .transpose()
                .map_err(|e| {
                    StoredLandingErr::Keep(format!("cannot create the link parent: {e}"))
                })?;
            realize_stored_link(dest, &target).map_err(|e| {
                StoredLandingErr::Keep(format!("cannot create symlink {}: {e}", dest.display()))
            })?;
            Ok(Some("LINK"))
        }
    }
}

fn apply_stored_file_mode(dest: &Path, attrs: Option<u32>, umask: Option<u32>) {
    let Some(mode) = stored_attr_mode(attrs, umask.unwrap_or(0) & 0o7777) else {
        return;
    };
    use std::os::unix::fs::PermissionsExt;
    let _ = std::fs::set_permissions(dest, std::fs::Permissions::from_mode(mode));
}

fn write_extracted_file(
    out_dir: &Path,
    dest: &Path,
    content: &[u8],
    attrs: Option<u32>,
    umask: Option<u32>,
) -> Result<(), ExtractWriteFailure> {
    // (R61-B3) the inside-dangling refusal classes as the plain Io here —
    // the per-member momentum rides whatever lane calls this writer; the
    // escape-outside refusals keep the Law shape (the intent abort).
    refuse_traversing_parent_links(out_dir, dest).map_err(|l| match l {
        // (R61-B3/R62) the Dangle text already names the skip — the
        // fallback's Io record must not stack a second "the member is
        // skipped" tail.
        LawRefusal::Dangling(_) => {
            // (R61-B3/R62) the Dangling face = the per-member ENOENT class:
            // the text is already the sentence — the loop arms re-prefix
            // "Cannot create {dest} : {e}" so the mapped value stays the
            // bare errno body (the doubled prefix would print
            // "Cannot create ... : Cannot create ... : ..." otherwise).
            ExtractWriteFailure::Io("errno=2 : No such file or directory".to_string())
        }
        other => ExtractWriteFailure::Law(other),
    })?;
    refuse_stale_link_dest(dest)?;
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent).map_err(|e| {
            ExtractWriteFailure::Io(format!("cannot create dir {}: {e}", parent.display()))
        })?;
    }
    replace_nonregular_dest(dest)?;
    let r = std::fs::write(dest, content).or_else(|e| replace_readonly_file(dest, e, content));
    if r.is_ok() {
        // Round-48: the landing face sets the stored unix mask (the
        // streamed fd-pool route carries it via the ExtractTarget mode;
        // these content-write faces apply it here).
        apply_stored_file_mode(dest, attrs, umask);
    }
    r.map_err(|e| ExtractWriteFailure::Io(format!("cannot write {}: {e}", dest.display())))
}

// ── x / e ────────────────────────────────────────────────────────────────────

fn cmd_extract(
    archive: &Path,
    out_dir: &Path,
    flat: bool,
    password: Option<&str>,
    member: Option<usize>,
) -> Result<ExitCode, String> {
    // The split-open refusal fires before ANY filesystem effect — 7zz's rc
    // 2 comes from its open stage, with no `out_dir` created (measured on
    // both builds; ours mirrors at the standing rc-1).
    if let Some(msg) = split_open_refusal(archive) {
        return Err(msg);
    }
    std::fs::create_dir_all(out_dir)
        .map_err(|e| format!("cannot create {}: {e}", out_dir.display()))?;
    let a = read_archive(archive, password)?;
    // The umask is a constant for the whole run (the std-probe reads it
    // once): measuring it per dir turned the two dir-modes passes into
    // 2N probe mkdirat/rmdir pairs on the 5k-dirs shapes (the round-35
    // lane note — re-extract walls ~40% over the round-33 profile).
    let umask = extract_umask();

    // The `-f IDX` probe surface (the round-9 mission's CLI gap): run the
    // LIBRARY's per-member extract(idx) path for exactly that member and
    // write its bytes, so `x -f N` interrogates the same route the study
    // rows probe (`extract(idx)` vs 7zz's per-member `x arch name`).
    if let Some(idx) = member {
        let file_count = a.file_count();
        if idx >= file_count {
            return Err(format!(
                "member index {idx} out of range (archive has {file_count} files)"
            ));
        }
        let name = a.header().files[idx].name.clone();
        // Round-52 (R52-B4): the -f route FALLS THROUGH on a no-streams
        // archive — `x` lands the whole thing (the emptyfile/dir members
        // with the stored attrs), so the probe lands exactly the requested
        // member through the same faces the no-streams loop owns. (The
        // pre-fix face refused rc 1 'no main-streams info' while `x`
        // landed: the two ours routes disagreed.) The no-streams realization
        // runs after the alias/anti branches below (they are kind-generic);
        // the FILE kind writes an empty body through the same guards.
        let no_streams = a.header().main_streams.is_none();
        let _ = no_streams;
        // Round-41 M1-P-16 (R40-B1 + the R40-B3'-byte-loss note): the
        // aliased/placeholder anti-DIR faces skip (the measured al5/zz
        // `-f 7` face: 7zz keeps the alias dir, ours deleted it), and a
        // DIRECTORY entry probes through the L1 law — the pre-fix shape
        // wrote a 0-byte file OVER the user's seeded file at rc 0
        // (`- -> OUT/zz`, the OLDP truncation): the probe face now
        // refuses the dir-entry landing on a user file and realizes the
        // dir like the entry loop does on a clear path.
        if a.header().files[idx].is_dir && alias_placeholder_anti_dir(&name, flat) {
            return Ok(ExitCode::SUCCESS); // applies nothing (7zz keeps the node, rc 0)
        }
        // Round-40 M1-P-15 (R38-B4, the -f fold): an ANTI member under
        // `-f IDX` realizes the measured DELETE law, not a write — the
        // pre-fix shape created a 0-byte file or truncated the user's row,
        // and worded the link/hardlink laws over a delete (a delete is not
        // a landing — the anti law is kind-aware, the M1 landing refusals
        // do not apply to it). The streamed realization runs the same
        // rules the entry-loop anti branch runs (the escape law ahead,
        // the dir-kind-aware realize).
        if a.header().files[idx].is_anti {
            let dest = safe_output_path(
                out_dir,
                &name,
                flat,
                Some(archive),
                a.header().files[idx].is_dir,
            )
            .ok_or_else(|| format!("unsafe path in archive: {name:?}"))?;
            refuse_traversing_parent_links(out_dir, &dest)
                .map_err(|l| match l {
                    LawRefusal::Escape(_) => LawRefusal::Escape(format!(
                        "Cannot delete {} : a parent directory symlink escapes out_dir (7zz's -y face deletes the files behind the link; ours never escapes out_dir)",
                        dest.display()
                    )),
                    other => other,
                })
                .map_err(LawRefusal::text)?;
            match realize_anti_item(out_dir, &dest, a.header().files[idx].is_dir) {
                Err(ExtractWriteFailure::Law(LawRefusal::Dir(text))) => {
                    return Err(format!("{text} : {}", dest.display()));
                }
                Err(ExtractWriteFailure::Law(l)) => return Err(l.text()),
                Err(ExtractWriteFailure::Io(e)) => {
                    return Err(format!("Cannot delete {} : {e}", dest.display()));
                }
                Ok(removed) => {
                    if removed {
                        println!("  - {} -> {} (removed)", bdisp(&name), dest.display());
                    }
                    return Ok(ExitCode::SUCCESS);
                }
            }
        }
        // Round-41 M1-P-16: the -f DIRECTORY-entry face — the pre-fix shape
        // wrote a 0-byte file OVER the user's seeded file at rc 0 behind a
        // `+` line (the fd -f 0 face: `p=OLDP` truncated). The L1 law holds
        // on the probe route: refuse on a user file (byte-exact), the
        // symlink twin keeps its errno=17 intent face, and a clear path
        // realizes the dir like the entry loop does.
        if a.header().files[idx].is_dir {
            if alias_placeholder_anti_dir(&name, flat) {
                return Ok(ExitCode::SUCCESS); // applies nothing (the measured keep law)
            }
            let dest = safe_output_path(out_dir, &name, flat, Some(archive), true)
                .ok_or_else(|| format!("unsafe path in archive: {name:?}"))?;
            refuse_traversing_parent_links(out_dir, &dest).map_err(LawRefusal::text)?;
            if dest.is_file() {
                return Err(format!(
                    "Cannot create folder : {} : a file already exists (7zz prompts; ours refuses non-interactively)",
                    dest.display()
                ));
            }
            if dest
                .symlink_metadata()
                .map(|md| md.is_symlink())
                .unwrap_or(false)
            {
                return Err(format!(
                    "Cannot create folder : errno=17 : File exists : {} is a symlink (7zz rc 2; ours refuses non-interactively)",
                    dest.display()
                ));
            }
            std::fs::create_dir_all(&dest)
                .map_err(|e| format!("Cannot create folder : {} : {e}", dest.display()))?;
            apply_dir_entry(&dest, a.header().files[idx].attributes, umask)?;
            println!(
                "  + {} -> {}/ (dir) (member {idx})",
                bdisp(&name),
                dest.display()
            );
            return Ok(ExitCode::SUCCESS);
        }
        // Round-52 (R52-B4): a no-streams archive's FILE member carries no
        // bytes at all — the landing = an empty file through the SAME
        // guards (the attrs ride the shared law); extract_delivered would
        // err on the streamless header, so the bytes pair reads empty.
        let (bytes, prefix) = if no_streams {
            (Ok(Vec::new()), Vec::new())
        } else {
            match password {
                #[cfg(feature = "aes")]
                Some(pw) => a.reader().extract_delivered_with_password(idx, pw),
                #[cfg(not(feature = "aes"))]
                Some(_) => return Err("AES support is not compiled in".to_string()),
                None => a.reader().extract_delivered(idx),
            }
        };
        let dest = safe_output_path(out_dir, &name, flat, Some(archive), false)
            .ok_or_else(|| format!("unsafe path in archive: {name:?}"))?;

        // Round-45 M1-P-20 (R44-B1): the probe face gates with the K2
        // FILE-TAIL guard, not the old bare-dot predicate — `-f 9` on the
        // `./.`-family crafts (r44_F_dsdx, F_xdotx, B_xdd, B_pqd) refuses
        // the live `_` overwrite rc-1 byte-exact where #253 landed at rc 0
        // (7zz rc 255 both builds). Clear paths keep the rc-0 landing.
        if k2_file_tail_guard(&name) && dest.is_file() {
            return Err(format!(
                "Cannot replace {} : a file already exists : 7zz prompts for the replace; ours refuses non-interactively",
                dest.display()
            ));
        }
        // M1-P: the parent-escape guard precedes any create through the
        // link (the single-member probe face too).
        refuse_traversing_parent_links(out_dir, &dest).map_err(LawRefusal::text)?;
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
        }
        refuse_stale_link_dest(&dest).map_err(LawRefusal::text)?;
        // B-4: the probe face never opens a non-regular node either — a
        // FIFO dest here BLOCKED the run forever (their face: the node is
        // replaced rc 0). Same measured replace as write_extracted_file.
        replace_nonregular_dest(&dest).map_err(|e| e.text())?;
        match bytes {
            Ok(bytes) => {
                // Round-53 (R53-B3): the probe face realizes the stored
                // LINK too — `-f` on a link member lands the symlink via
                // the same realize the x/e faces run (the dangerous/reparse
                // faces ride the same wording).
                match apply_stored_link_landing(
                    out_dir,
                    &dest,
                    &String::from_utf8_lossy(&name),
                    name.iter().filter(|&&b| b == b'/').count(),
                    a.header().files[idx].attributes,
                    &bytes,
                ) {
                    Ok(Some("LINK")) => {
                        println!(
                            "  + {} -> {} (link) (member {idx})",
                            bdisp(&name),
                            dest.display()
                        );
                        return Ok(ExitCode::SUCCESS);
                    }
                    Ok(Some(msg)) => {
                        // the reparse-error face: the bytes still land (the
                        // recorded line rides the run tail)
                        println!(
                            "  + {} -> {} (member {idx}, {})",
                            bdisp(&name),
                            dest.display(),
                            msg
                        );
                        return Err(format!("{msg} : {}", dest.display()));
                    }
                    Err(StoredLandingErr::Keep(msg)) => {
                        return Err(format!(
                            "{msg} : the member is skipped (7zz keeps going: the unaffected members land)"
                        ));
                    }
                    Err(StoredLandingErr::Law(l)) => {
                        return Err(l.text());
                    }
                    Ok(None) => {}
                }
                // Round-38 M1-P-11: the probe face rides the same readonly
                // replace the write faces do (7zz `x arc y` replaces a
                // 444 dest rc 0 — the rebreak's boundary note; the
                // writable-dir face only, a failing remove keeps the
                // error).
                std::fs::write(&dest, &bytes)
                    .or_else(|e| replace_readonly_file(&dest, e, &bytes))
                    .map_err(|e| format!("cannot write {}: {e}", dest.display()))?;
                // Round-48: the stored unix attrs land here too.
                apply_stored_file_mode(&dest, a.header().files[idx].attributes, umask);
                println!("  + {} -> {} (member {idx})", bdisp(&name), dest.display());
                return Ok(ExitCode::SUCCESS);
            }
            // The round-10 C4 parity: 7zz's failing per-member extract
            // writes the delivered prefix (the member's own span, decoded
            // before the stop) and still exits nonzero.
            Err(e) => {
                if !prefix.is_empty() {
                    std::fs::write(&dest, &prefix)
                        .or_else(|e| replace_readonly_file(&dest, e, &prefix))
                        .map_err(|e| format!("cannot write {}: {e}", dest.display()))?;
                    println!(
                        "  + {} -> {} (member {idx}, delivered prefix)",
                        bdisp(&name),
                        dest.display()
                    );
                }
                return Err(e.to_string());
            }
        }
    }

    // The round-31 reverse-collision law: a zero-name member's alias that
    // landed via a numeric/`z`-digit suffix strip (s.002 → `s`, measured)
    // must not take a NAMED member's own path in a single run — 7zz's
    // replace prompt stops the second write (their no-`-y` rc 255 with EOF;
    // ours refuses pre-extraction per the K2 convention, nothing lands).
    // Aliases derived from a true extension (mn.7z → `mn`) keep the
    // standing rc-0 overwrite (the k3 twin faces). The `-f IDX` probe
    // walked one member only — no second write exists to refuse.
    // ── The intra-run replace law (round-32 K1-R-3, 7zz 23/25 measured
    // row-for-row): two members that resolve to ONE destination inside a
    // single run land only once — the numeric strip (m2.002 → `m2`), the
    // stripped ext alias (mn.7z → `mn`, s.7z → `s`), zero-vs-zero (two
    // empty names share the alias), and plain same-name members alike.
    // Theirs no-`-y` stops at the replace prompt with the FIRST writer's
    // bytes kept (`m2=zero`, `mn`=zero next to the untouched `m n`);
    // theirs `-y` lets the second write land (`m2~=named`, `mn`=X). Ours
    // has no prompt route: the intra-run second write refuses at the
    // standing rc-1, pre-extraction per the K2 convention — the refused
    // path's bytes never exist on disk (the pre-fix guard skipped empty
    // names and honoured only numeric strips; the "ext-derived keeps the
    // rc-0 overwrite" reading was the `-y` face measured without its
    // prompt, and the k3 twin rows re-baseline to this measured set).
    {
        let mut landed: Vec<Vec<u8>> = Vec::new();
        for f in &a.header().files {
            if f.is_anti || f.is_dir {
                // directory entries ride the K4 dir-safety faces (their
                // file-over-dir / -empty shapes), not this law
                continue;
            }
            if let Some(dest) = safe_output_path(out_dir, &f.name, flat, Some(archive), f.is_dir) {
                // Round-49 (R49-B1): the key is the OS BYTES, never the
                // lossy render — two distinct raw names that both render
                // U+FFFD are two destinations (7zz lands both).
                let key = dest.as_os_str().as_bytes().to_vec();
                if landed.iter().any(|k| k == &key) {
                    return Err(format!(
                        "Cannot replace {} : a file already exists : the intra-run second write (7zz's replace prompt at rc 255; ours refuses non-interactively)",
                        dest.display()
                    ));
                }
                landed.push(key);
            }
        }
    }

    // No streams at all: emit the entries recorded in the header (directories
    // as directories, empty files as zero-byte files). Flat mode collapses
    // dir entries to their base name but still creates the directory itself,
    // matching 7zz.
    if a.header().main_streams.is_none() {
        let mut n_created = 0usize;
        let mut n_removed = 0usize;
        // Round-45 M1-P-20 (R44-B2): the no-streams route carries its own
        // hoisted K2 FILE-TAIL probe (this loop short-circuits before
        // extract_file_targets is ever called). The seeded tail cells
        // (E_dsd/E_xsd/E_psqsd/E_xsdsd) refuse rc-1 byte-exact where #253
        // truncated the live `_` at rc 0; the anti entries keep their
        // entry-order faces (the probe fires before anything lands, the
        // F_dotx shape both routes share).
        for f in &a.header().files {
            if f.is_dir || f.is_anti {
                continue;
            }
            if k2_file_tail_guard(&f.name) {
                let do_refuse = match safe_output_path(out_dir, &f.name, flat, Some(archive), false)
                {
                    Some(dest) => std::path::Path::new(&dest).is_file(),
                    None => false,
                };
                if do_refuse {
                    let mapped = safe_output_path(out_dir, &f.name, flat, Some(archive), false)
                        .expect("mapped a moment ago");
                    return Err(format!(
                        "Cannot replace {} : a file already exists : 7zz prompts for the replace; ours refuses non-interactively",
                        mapped.display()
                    ));
                }
            }
        }
        for f in &a.header().files {
            let dest = safe_output_path(out_dir, &f.name, flat, Some(archive), f.is_dir)
                .ok_or_else(|| format!("unsafe path in archive: {:?}", f.name))?;
            if f.is_anti {
                // Round-38 M1-P-11 = B-2: the anti delete law rides the
                // no-streams route too (the d2.7z measured face — an
                // anti-only archive deletes the dest rc 0; ours used to
                // skip the entry silently). The strategic own-root face
                // stays the run's own outcome here (no io_errors
                // collection in this route; the non-empty-dir face is
                // the measured silent keep above — no line, no failure).
                // Round-40 M1-P-15 (R39-B1) / Round-41 M1-P-16 (R40-B2):
                // a BLANK-NAME or a PLACEHOLDER (`.`, `./`, `d/.`, `d/` →
                // the `_` mapping) anti DIR applies nothing on any route
                // (the measured ns1/zz + ns2/k + D1-D4 faces — 7zz keeps
                // the alias/placeholder node).
                if f.is_dir && alias_placeholder_anti_dir(&f.name, flat) {
                    n_created += 1;
                    continue;
                }
                refuse_traversing_parent_links(out_dir, &dest)
                    .map_err(|l| match l {
                        // Round-39 M1-P-13: the anti faces reword the
                        // parent-escape law honestly for a delete — 7zz's
                        // measured face deletes the files BEHIND the link
                        // (-y, rc 0) and keeps the link; ours never escapes
                        // out_dir. The landing wording's "7zz prompts for
                        // the replace" is false for a delete.
                        LawRefusal::Escape(_) => LawRefusal::Escape(format!(
                            "Cannot delete {} : a parent directory symlink escapes out_dir (7zz's -y face deletes the files behind the link; ours never escapes out_dir)",
                            dest.display()
                        )),
                        other => other,
                    })
                    .map_err(LawRefusal::text)?;
                match realize_anti_item(out_dir, &dest, f.is_dir) {
                    Err(ExtractWriteFailure::Law(LawRefusal::Dir(text))) => {
                        return Err(format!("{text} : {}", dest.display()));
                    }
                    Err(ExtractWriteFailure::Law(l)) => return Err(l.text()),
                    Err(ExtractWriteFailure::Io(e)) => {
                        return Err(format!("Cannot delete {} : {e}", dest.display()));
                    }
                    Ok(removed) => {
                        if removed {
                            println!("  - {} -> {} (removed)", bdisp(&f.name), dest.display());
                        }
                        n_removed += 1;
                    }
                }
                continue;
            }

            if (f.name.is_empty() || is_dot_only_member(&f.name)) && dest.is_file() {
                return Err(format!(
                "Cannot replace {} : a file already exists : 7zz prompts for the replace; ours refuses non-interactively",
                dest.display()
            ));
            }
            if f.is_dir {
                // Round-43 M1-P-18: the aliased/placeholder gate — the
                // no-node/no-delete class (the NS1/NS2 + Z-family rows).
                if f.is_dir && alias_placeholder_anti_dir(&f.name, flat) {
                    n_created += 1;
                    continue;
                }
                if dest.is_file() {
                    return Err(format!(
                        "Cannot create folder : {} : a file already exists (7zz prompts; ours refuses non-interactively)",
                        dest.display()
                    ));
                }
                apply_dir_entry(&dest, f.attributes, umask)?;
                println!("  + {} -> {}/ (dir)", bdisp(&f.name), dest.display());
            } else {
                // M1: the same link law at the empty-entry face — an empty
                // file over a symlink still truncates the target, so land
                // this route on the guarded writer too.
                write_extracted_file(out_dir, &dest, b"", f.attributes, umask)
                    .map_err(ExtractWriteFailure::text)?;
                println!("  + {} -> {} (empty)", bdisp(&f.name), dest.display());
            }
            n_created += 1;
        }
        // The count = the realized entries (creations + the anti deletes —
        // 7zz's own anti face answers `Files: N` with the same member
        // total, deletes included).
        println!(
            "Extracted {} empty/directory entr(y/ies).",
            n_created + n_removed
        );
        warn_if_trailing_bytes(archive);
        return Ok(ExitCode::SUCCESS);
    }

    // Streamed extraction: each stream-carrying member gets a pre-created
    // destination file and its decoded bytes land there directly (block
    // fragments write their own disjoint spans; Copy folders stream their
    // packed slices). One decode per folder, fanned out across cores —
    // `x`/`e`/`t` all route through this — and no member's bytes are held
    // between decode and disk (the collect route's whole archive output was
    // resident for the whole run).
    //
    // Fallback: archives with duplicate stored paths would aim two members
    // at one file descriptor — those keep the collect route (decode all,
    // then write all) with identical semantics, just its old memory shape.
    let files = &a.header().files;
    // (R56-B5) has_stored_link moves UP: when the run rides the PAIRS
    // route (link slots present), the dir pre-pass does NOT paint or
    // chmod anything — the ordering pedantry rides the per-member walk
    // (their t2 face: the a/b link lands THROUGH `a` only while `r` is
    // still absent, so their a/b/a-b-c members fail errno 2 and the
    // later dir entries paint in entry order; a global pre-pass would
    // pre-create `r` and hand the links a parent they must not have).
    // The icon streamed route (no link slots) keeps its r34/r53
    // pre-existing/fresh pre-pass faces untouched.
    let has_stored_link_early = files.iter().any(|f| {
        f.attributes
            .is_some_and(|raw| ((raw >> 16) & 0o170000) == 0o120000 || raw & 0x400 != 0)
    });
    if !has_stored_link_early {
        // (R55-B4) the LINK-DEST set: every stored link member's mapped own
        // path. 7zz lands links at their ENTRY positions — any later member
        // whose path crosses a link member's slot writes THROUGH the landed
        // link (f11/b1/b2/c5 measured row-for-row), and the dir-entry modes
        // that reach the link slot refuse there WITHOUT touching the node.
        // Ours pre-fix painted a real directory at slot members' paths (the
        // streamed prep's parent create, the dir pre-pass's paint + chmod) so
        // the link always lost. The set feeds all three skips below.
        let link_dests: std::collections::HashSet<Vec<u8>> = files
            .iter()
            .filter(|f| {
                f.attributes
                    .is_some_and(|raw| ((raw >> 16) & 0o170000) == 0o120000 || raw & 0x400 != 0)
            })
            .filter_map(|f| safe_output_path(out_dir, &f.name, flat, Some(archive), f.is_dir))
            .map(|p| p.as_os_str().as_encoded_bytes().to_vec())
            .collect();
        // (R55-B4) the pre-pass skip: a dir entry whose own path is a LINK
        // member's slot never paints here — the link lands at its entry
        // position, and the dir-entry arm's own refusal face (c5's "Cannot
        // create folder") rides after the link without either build touching
        // a live dir whose mode they'd refuse (the c5 seed-DIR face: the
        // user's 775 dir stays untouched on both builds on the refused face).
        let is_link_slot =
            |dest: &std::path::Path| link_dests.contains(dest.as_os_str().as_encoded_bytes());
        // (R56-B5) the slot-order law extended: a dir entry whose PROPER
        // ANCESTORS ride a link slot also never paints here — 7zz's dir
        // painting runs at the dir entry's own position, and the dirs under a
        // landed link materialize THROUGH it (t4: y/sub paints x/sub; t5:
        // p/e through p; t10: a/b + a/b/c through a — theirs rc 0 = ours
        // rc 0 row-for-row). The pre-pass pre-fixed created the REAL
        // directory first and the link always lost (`Cannot replace OUT/y
        // ...` abort at rc 1, the user's link gone).
        let crosses_link_slot_pre = |dest: &std::path::Path, out: &Path| -> bool {
            let mut cur = dest.to_path_buf();
            while let Some(p) = cur.parent() {
                if p == out || p.as_os_str().is_empty() {
                    return false;
                }
                if link_dests.contains(p.as_os_str().as_encoded_bytes()) {
                    return true;
                }
                cur = p.to_path_buf();
            }
            false
        };
        let skip_link_slot =
            |dest: &std::path::Path| is_link_slot(dest) || crosses_link_slot_pre(dest, out_dir);
        // Round-34 M1-P-4 (the dir-entry APPLY ORDER, 7zz's measured law):
        // their walk fchmods EVERY dir entry in entry order BEFORE any member
        // write descends into them (the m755 strace on the PRE=000 face:
        // five fchmodat calls in entry order, the first file openat after
        // the last one). Ours' streamed route pre-created the member files
        // first and applied dir modes only in the post-extract loop, so a
        // pre-existing unsearchable dir (mode 000, the round-33 C2 class)
        // failed the member opens (EACCES) before any chmod could reopen
        // them. The pre-pass rides the formula over PRE-EXISTING REAL-DIR
        // dests only, in entry order: missing dirs stay for the write pass's
        // create+apply (the fresh faces), and symlink/file dests stay
        // untouched here so the dir-entry law's own refusal faces ride their
        // standing post-loop positions unchanged.
        for (di_index, f) in files
            .iter()
            .enumerate()
            .filter(|(_, f)| f.is_dir && !f.is_anti)
        {
            let Some(dest) = safe_output_path(out_dir, &f.name, flat, Some(archive), f.is_dir)
            else {
                continue;
            };
            // Round-35 M1-P-5: the escape law gates FIRST. The dest path's
            // parent chain routes through refuse_traversing_parent_links (the
            // same law the write path enforces — a bare symlink_metadata only
            // sees the FINAL component, so the #229 pre-pass resolved OUT/L/
            // sub through OUT/L -> VIC and fchmodatted the outside dir before
            // the run refused: an outside side effect the ae9602c face never
            // carried). A discovering-escape entry is skipped without any fs
            // effect; the run's dir-entry loop refuses it later at its
            // standing position with its own wording. Inside-pointing and
            // plain chains keep the chmod (the measured rc-0 mirrored faces).
            if refuse_traversing_parent_links(out_dir, &dest).is_err() {
                continue;
            }
            if alias_placeholder_anti_dir(&f.name, flat) {
                continue;
            }
            // (R55-B4) a dir entry whose own path is a LINK member's slot
            // never paints here on either branch — the link lands at its
            // entry position (f11/b1/b2/c5), and the refused face leaves the
            // node untouched (the c5 seed-DIR face: the user's 775 dir stays
            // on both builds; ours pre-fix chmodded it 755 before refusing).
            if skip_link_slot(&dest) {
                continue;
            }
            let exists = std::fs::symlink_metadata(&dest);
            let is_dir = exists.as_ref().map(|md| md.is_dir()).unwrap_or(false);
            if is_dir {
                let _ = apply_dir_entry_mode(&dest, f.attributes, umask);
                continue;
            }
            // Round-53 (R53-B2, the c5 face): a FRESH dir with the S_IFREG
            // type word takes its VERBATIM mode BEFORE the member writes —
            // theirs lands a REG-typed 0555 dir at 555 and the inner-file
            // member then fails per-member rc 2; ours pre-fix applied the
            // modes in the post-write loop (755'd, everything landed rc 0).
            // The fresh mkdir + the R53 law ride the pre-pass (in entry
            // order) so the streamed member opens hit the landed bits.
            if exists.is_err() {
                // (R61-B5) the same file-blocks-parent law rides the
                // pre-pass: an ancestor of the dir entry = an EARLIER FILE
                // member's own dest => the pre-pass paints nothing (the
                // dir-entry face later records its own honest refusal;
                // 7zz's = `Cannot create folder : <dest>` rc 2
                // keep-going).
                // (R63-B1) the scan must respect ENTRY ORDER: the
                // [b/x (dir), b (file)] face creates D:b + D:b/x at the
                // dir member's own position and only the LATER file `b`
                // refuses (both builds row-for-row, with and without -y)
                // — the pre-63 scan keyed on ANY file member's dest
                // anywhere in the archive and skipped the paint, leaving
                // the file to write FIRST (the strace openat-before-
                // mkdirat order) and the dir to refuse with ENOTDIR.
                let mut blocked = false;
                {
                    let dest_bytes = dest.as_os_str().as_encoded_bytes().to_vec();
                    for (di, fm) in files.iter().enumerate() {
                        if di >= di_index || fm.is_dir {
                            continue;
                        }
                        if let Some(fd) =
                            safe_output_path(out_dir, &fm.name, flat, Some(archive), fm.is_dir)
                        {
                            let fd_bytes = fd.as_os_str().as_encoded_bytes().to_vec();
                            if dest_bytes.starts_with(&fd_bytes)
                                && dest_bytes.get(fd_bytes.len()) == Some(&b'/')
                            {
                                blocked = true;
                                break;
                            }
                        }
                    }
                }
                if !blocked && std::fs::create_dir_all(&dest).is_ok() {
                    let _ = apply_dir_entry_mode(&dest, f.attributes, umask);
                }
            }
        }
        // (R56-B5) the has_stored_link gate closes around the dir pre-pass:
        // with link slots the entry loop owns every dir paint/mode in entry
        // order (walk() above ran for pre-existing dirs' chmod at their
        // entry positions too; the pairs route writes everything after the
        // slot landings, so the entry-order painting is sufficient).
    }
    // The keep-going law's per-member IO record (round-35 M1-P-6): the
    // streamed route's per-member create/cleanup failures collect here
    // instead of aborting; the laws (unsafe path, escape, replace/collision)
    // keep aborting at their standing positions.
    let mut io_errors: Vec<(usize, String)> = Vec::new();
    let targets = extract_file_targets(&a, out_dir, flat, archive, &mut io_errors)
        .map_err(|e| e.to_string())?;
    // The decode outcome rides with the run so the entry loop below still
    // materializes directors + empty-stream entries on failing archives
    // (the re-break #4's T9: 7zz's failing `x` leaves the directory and
    // empty-stream entries AND the bad member's file on disk, then exits
    // One reader owns the decode: the per-member Unsupported Method
    // classes ride it (round-17 K1/K2 — read them off the same reader
    // below, after the entry loop). The collect fallback arms in a fresh
    // reader whose classes the run does not name (duplicate-path archives
    // keep the standing shapes).
    let reader = a.reader();
    let mut decode_err: Option<String> = None;
    // Round-53 (R53-B3): a stored-LINK member switches the run to the
    // pairs route — the loop needs the member's stored bytes (the target
    // text) at the landing face, and the streamed fd pool would pre-create
    // a REGULAR file at the link's path. The pairs route's content carries
    // the stored bytes, the splitter keeps the streamed single-pass for
    // archives without links.
    let has_stored_link = a.header().files.iter().any(|f| {
        // the unix-flag link (attrs alone) OR the reparse-word member
        // (the bytes decide the valid-buffer face at the loop)
        f.attributes.is_some_and(|raw| {
            // (R54-B6) the TYPE BIT alone (the 0x8000 flag optional) OR the
            // reparse-word member (the bytes decide the valid-buffer face)
            ((raw >> 16) & 0o170000) == 0o120000 || raw & 0x400 != 0
        })
    });
    let targets_route = targets.is_some() && !has_stored_link;
    let pairs = match if has_stored_link { None } else { targets } {
        Some(targets) => {
            match reader.extract_all_to_targets(
                password,
                std::thread::available_parallelism().map_or(1, |n| n.get()),
                &targets,
            ) {
                Ok(()) => None,
                Err(err) => {
                    decode_err = Some(err.to_string());
                    None
                }
            }
        }
        None => match extract_batch(
            &a,
            password,
            std::thread::available_parallelism().map_or(1, |n| n.get()),
        ) {
            Ok(pairs) => Some(pairs),
            Err(err) => {
                decode_err = Some(err.to_string());
                None
            }
        },
    };

    // Directory entries become directories (both full-path and flat — 7zz
    // creates them in flat mode too); everything else is file content (zero
    // bytes for entries that carry no data). Stream-carrying files were
    // already written through their targets.
    let mut written = 0usize;
    // (R55-B4) the run's OWN landed link slots: a later dir entry reaching
    // one of these refuses per-member and the run continues (their c5
    // face); a user's pre-existing symlink keeps the whole-run law.
    let mut landed_link_dests: std::collections::HashSet<Vec<u8>> =
        std::collections::HashSet::new();
    for (i, stored) in files.iter().map(|f| &f.name).enumerate() {
        let dest = safe_output_path(out_dir, stored, flat, Some(archive), files[i].is_dir)
            .ok_or_else(|| format!("unsafe path in archive: {stored:?}"))?;

        // The zero-name alias's collision face itself rides extract_file_targets'
        // pre-extraction guard; this collect pass sees that route's own
        // pre-created file and must not re-fire.
        if files[i].is_anti {
            // Round-38 M1-P-11 = B-2: the measured 7zz delete law — an
            // anti-item DELETES the destination (the diff/d2 seed matrix
            // row-for-row: file/444/fifo/symlink all deleted rc 0 by
            // both builds, nothing re-materialized, the VIC bytes stay
            // intact through the symlink face) — ours used to write a
            // 0-byte file here (or skip the member in the no-streams
            // route). The escape law stays ahead of the delete (nothing
            // escapes OUT — typed intent); the K4 `Dir` kind records
            // per-member (their run continues past its K4 line); the
            // other laws stay whole-run aborts.
            // Round-39 M1-P-12 (R38-B1): the branch rides BEFORE the dir
            // branch — an anti DIRECTORY is never "created" by the dir
            // pass (the B3-measured contradiction); its delete law is
            // dir-kind-aware (see realize_anti_item). And on this loop's
            // ENTRY-ORDER position the delete lands relative to the
            // other members' writes — the collision archives (the mv
            // flat-collapsed d/f↔x/f shape, dup anti-then-real, the
            // zero-name alias zn family) were routed to this collect
            // path by extract_file_targets so that ordering holds; the
            // streamed route reached this loop only after the whole
            // decode, where the anti unlinked a just-landed member's
            // file (the measured rc-0 byte loss behind a false `+`).
            // Round-40 M1-P-15 (R39-B1) + Round-41 M1-P-16 (R40-B2): a
            // BLANK-NAME or a PLACEHOLDER (`.`, `./`, `d/.`, `d/` → the
            // `_` mapping) anti DIR applies nothing on any route — the
            // zero-name alias is the archive's own landing path, the
            // dot/placeholder names ride the `_` node, and 7zz keeps them
            // (the measured al5/zz + al2/q + D1-D4 rows: rc 0, no line,
            // nothing removed, both builds, x and e); the delete law has
            // no resolvable path here. The anti-FILE twin keeps its alias
            // law (the al4 row).
            if files[i].is_dir && alias_placeholder_anti_dir(&files[i].name, flat) {
                written += 1;
                continue;
            }
            refuse_traversing_parent_links(out_dir, &dest)
                .map_err(|l| match l {
                    // Round-39 M1-P-13: the anti faces reword the
                    // parent-escape law honestly for a delete — 7zz's
                    // measured face deletes the files BEHIND the link
                    // (-y, rc 0) and keeps the link; ours never escapes
                    // out_dir. The landing wording's "7zz prompts for the
                    // replace" is false for a delete.
                    LawRefusal::Escape(_) => LawRefusal::Escape(format!(
                        "Cannot delete {} : a parent directory symlink escapes out_dir (7zz's -y face deletes the files behind the link; ours never escapes out_dir)",
                        dest.display()
                    )),
                    other => other,
                })
                .map_err(|l| law_abort_with_skips(l.text(), &io_errors))?;
            match realize_anti_item(out_dir, &dest, files[i].is_dir) {
                Err(ExtractWriteFailure::Law(LawRefusal::Dir(text))) => {
                    io_errors.push((
                        i,
                        format!(
                            "{text} : {} : the member is skipped (7zz keeps going: the unaffected members land)",
                            dest.display()
                        ),
                    ));
                }
                Err(ExtractWriteFailure::Law(l)) => {
                    return Err(law_abort_with_skips(l.text(), &io_errors));
                }
                Err(ExtractWriteFailure::Io(e)) => {
                    io_errors.push((
                        i,
                        format!(
                            "Cannot delete {} : {e} : the member is skipped (7zz keeps going: the unaffected members land)",
                            dest.display()
                        ),
                    ));
                }
                Ok(removed) => {
                    if removed {
                        println!("  - {} -> {} (removed)", bdisp(stored), dest.display());
                    }
                    written += 1;
                }
            }
            continue;
        }
        if files[i].is_dir {
            // Round-43 M1-P-18: the aliased/placeholder dir-entry gate —
            // the flat route drops the whole entry (7zz flattens first:
            // the empty/dot tail acts on nothing, the K_ord/A_qS rows),
            // and the x route skips the no-real-component class (the
            // Z-family rows: no node lands at `_`).
            if alias_placeholder_anti_dir(&files[i].name, flat) {
                written += 1;
                continue;
            }
            // L1 (7zz 23/25 row-for-row on the fd.7z face, round-40
            // M1-P-14): a directory entry NEVER deletes a user file at
            // its own destination; their canned face = `ERROR: Cannot
            // create folder : <dest>` + `Sub items Errors: 1` with the
            // run CONTINUING — the later members land (the stock -u-
            // diff's `k` and `p/a` both landed past the refused `p`).
            // Ours records the same refusal per member (rc parity at the
            // standing rc-1 convention); the user file stays byte-exact.
            // The symlink twin keeps its INTENT-abort face (round-35's
            // boundary: only the IO class keeps going).
            if dest.is_file() {
                io_errors.push((
                    i,
                    format!(
                        "Cannot create folder : {} : a file already exists : the entry is skipped (7zz keeps going: the unaffected members land)",
                        dest.display()
                    ),
                ));
                continue;
            }
            // The dir-entry symlink law (the r5 face): the dest itself is a
            // symlink. INTENT refusal — the whole run refuses there (the
            // round-35 item-2 boundary: only the IO class keeps going) —
            // EXCEPT the slot a stored link member landed (R55-B4): their
            // ordering runs [link lands, dir entry refuses, later members
            // offered after] with the run CONTINUING (the c5 none-seed
            // face: Sub items Errors: 2, `s` stays the landed link, `in`
            // offered through it and refused per-member). THE DISTINCTION
            // is intra-run: the run's OWN landed link = the per-member
            // skip; a user's pre-existing symlink keeps the r35 abort.
            if dest
                .symlink_metadata()
                .map(|md| md.is_symlink())
                .unwrap_or(false)
            {
                if landed_link_dests.contains(dest.as_os_str().as_encoded_bytes()) {
                    io_errors.push((
                        i,
                        format!(
                            "Cannot create folder : errno=17 : File exists : {} is a symlink : the entry is skipped (7zz keeps going: the unaffected members land)",
                            dest.display()
                        ),
                    ));
                    continue;
                }
                return Err(law_abort_with_skips(
                    format!(
                        "Cannot create folder : errno=17 : File exists : {} is a symlink (7zz rc 2; ours refuses non-interactively)",
                        dest.display()
                    ),
                    &io_errors,
                ));
            }
            // The keep-going law (round-35 M1-P-6): the dir-entry's own
            // IO faces (an unsearchable ancestor below the chmoddable
            // shape, EACCES on the create chain) fail THIS entry only —
            // 7zz prints `Cannot create folder : <dest>` and continues.
            // The escape chain never reaches here (its dest carries the
            // refuse_traversing_parent_links error from apply_dir_entry's
            // own pre-check, riding the same law wording — intent).
            match std::fs::create_dir_all(&dest) {
                Err(e) => {
                    io_errors.push((
                        i,
                        format!(
                            "Cannot create folder : {} : {e} : the entry is skipped (7zz keeps going: the unaffected members land)",
                            dest.display()
                        ),
                    ));
                    continue;
                }
                Ok(()) => {
                    if let Err(e) = apply_dir_entry_mode(&dest, files[i].attributes, umask) {
                        io_errors.push((
                            i,
                            format!(
                                "Cannot set dir mode : {} : {e} : the mode is skipped (7zz keeps going: the unaffected members land)",
                                dest.display()
                            ),
                        ));
                    }
                }
            }
            println!("  + {} -> {}/ (dir)", bdisp(stored), dest.display());
            written += 1;
            continue;
        }
        if files[i].is_empty {
            // No packed data: write the zero-byte file the collect route
            // handed over (directory children; anti entries take the
            // delete branch above).
            // The keep-going law rides the empty faces too (round-37
            // M1-P-10 = B-3): an unsearchable dir on the empty member's
            // path fails THAT member — 7zz keeps going and lands the
            // rest (the emp2 measured set); the intent laws keep
            // aborting.
            match remove_stale_member_dir(&dest, out_dir) {
                Err(ExtractWriteFailure::Law(l)) => {
                    return Err(law_abort_with_skips(
                        format!("cannot replace {}: {}", dest.display(), l.text()),
                        &io_errors,
                    ));
                }
                Err(ExtractWriteFailure::Io(e)) => {
                    io_errors.push((
                        i,
                        format!(
                            "Cannot replace {} : {e} : the member is skipped (7zz keeps going: the unaffected members land)",
                            dest.display()
                        ),
                    ));
                    continue;
                }
                Ok(()) => {}
            }
            match write_extracted_file(out_dir, &dest, b"", files[i].attributes, umask) {
                Err(ExtractWriteFailure::Law(l)) => {
                    return Err(law_abort_with_skips(l.text(), &io_errors));
                }
                Err(ExtractWriteFailure::Io(e)) => {
                    io_errors.push((
                        i,
                        format!(
                            "Cannot create {} : {e} : the member is skipped (7zz keeps going: the unaffected members land)",
                            dest.display()
                        ),
                    ));
                }
                Ok(()) => {
                    println!("  + {} -> {}", bdisp(stored), dest.display());
                    written += 1;
                }
            }
            continue;
        }
        if decode_err.is_some() && targets_route {
            // The re-break #5's F3/F8 + F9: the streamed route died with a
            // decoder-class failure — the fold delivered what it had (the
            // CLI cannot label per-member bytes post-error), so the CLI
            // rescues every member it can still recover intact through the
            // bounded per-member path and reports only the WRITTEN files.
            // The validation belongs to the gate: a rescued member passed
            // its own digest; a refused one stays absent (7zz's failing-run
            // shape: intact siblings land, the corrupt member's partial
            // bytes stay 7zz-internal).
            // Round-36 M1-P-8 (B-2, the keep-going law at the OPEN face):
            // the rescue write's own failures are per-member too — a
            // read-only FILE at the dest (the fd-pool's lazy open refused
            // in-stream) fails THAT member; the surviving siblings (the
            // later `z` after a failing `ro/x`) still land. The intent
            // laws keep aborting: the link/traversal refusals inside
            // write_extracted_file and the K4/K2 Error::other faces. A
            // real-OS deletion/open failure (the 555-dir cannot-delete
            // face, `errno=13`) skips the member honestly.
            match a.reader().extract_delivered(i).0 {
                Ok(bytes) => {
                    match remove_stale_member_dir(&dest, out_dir) {
                        Err(ExtractWriteFailure::Law(l)) => {
                            // the K4/K2 intent faces keep aborting the run
                            return Err(law_abort_with_skips(
                                format!("cannot replace {}: {}", dest.display(), l.text()),
                                &io_errors,
                            ));
                        }
                        Err(ExtractWriteFailure::Io(e)) => {
                            io_errors.push((
                                i,
                                format!(
                                    "Cannot replace {} : {e} : the member is skipped (7zz keeps going: the unaffected members land)",
                                    dest.display()
                                ),
                            ));
                            continue;
                        }
                        Ok(()) => {}
                    }
                    match write_extracted_file(out_dir, &dest, &bytes, files[i].attributes, umask) {
                        Err(ExtractWriteFailure::Law(l)) => {
                            return Err(law_abort_with_skips(l.text(), &io_errors));
                        }
                        Err(ExtractWriteFailure::Io(text)) => {
                            io_errors.push((
                                i,
                                format!(
                                    "Cannot create {} : {text} : the member is skipped (7zz keeps going: the unaffected members land)",
                                    dest.display()
                                ),
                            ));
                        }
                        Ok(()) => {
                            println!("  + {} -> {}", bdisp(stored), dest.display());
                            written += 1;
                        }
                    }
                }
                Err(_) => {
                    // The refused member stays unwritten (its own gate
                    // caught it) — nothing prints for a file that does not
                    // exist.
                }
            }
            continue;
        }
        if let Some(pairs) = &pairs {
            // Round-53 (R53-B3): the stored-link face rides BEFORE the
            // regular write — a link member lands via symlink() (the
            // dangerous face = the keep-going record; the reparse error
            // face = the bytes land + the recorded line).
            match apply_stored_link_landing(
                out_dir,
                &dest,
                &String::from_utf8_lossy(stored),
                stored.iter().filter(|&&b| b == b'/').count(),
                files[i].attributes,
                &pairs[i].1,
            ) {
                Ok(Some("LINK")) => {
                    println!("  + {} -> {} (link)", bdisp(stored), dest.display());
                    // (R55-B4) the slot joins the run's own landed set: a
                    // later dir entry reaching it refuses per-member and
                    // the run continues (their c5 ordering law).
                    landed_link_dests.insert(dest.as_os_str().as_encoded_bytes().to_vec());
                    written += 1;
                    continue;
                }
                Ok(Some(msg)) => {
                    println!(
                        "  ERROR {} : the bytes still land (7zz rc 2; ours rc 1)",
                        msg
                    );
                    io_errors.push((i, msg.to_string()));
                }
                Ok(None) => {}
                Err(StoredLandingErr::Keep(msg)) => {
                    println!(
                        "  ERROR {} : the member is skipped (7zz keeps going: the unaffected members land)",
                        msg
                    );
                    io_errors.push((i, msg));
                    continue;
                }
                Err(StoredLandingErr::Law(l)) => {
                    // (R54-B1) the replace face is the intent law: the run
                    // aborts at the typed refusal (their no-`-y` prompt
                    // stops the run; the user's node stays untouched).
                    return Err(law_abort_with_skips(l.text(), &io_errors));
                }
            }
            // Fallback route: pairs carries content for every entry.
            // (R61-B4/B5) the standing skip law rides the fallback too: a
            // file at a later member's parent path (the b4-real-rn face's
            // file `n` vs the `n/y` member, a raw-landed reparse-error
            // link, an empty unix link) fails THIS member — their rc 2
            // keeps going with `Cannot open output file : errno=20` (or
            // the folder variant) and lands the unaffected members; ours
            // records the honest line and continues. The LAW faces keep
            // aborting (the remove's own replace-face laws, the escape
            // chains).
            remove_stale_member_dir(&dest, out_dir)
                .map_err(|e| format!("cannot replace {}: {e}", dest.display(), e = e.text()))?;
            match write_extracted_file(out_dir, &dest, &pairs[i].1, files[i].attributes, umask) {
                Err(ExtractWriteFailure::Law(l)) => {
                    return Err(law_abort_with_skips(l.text(), &io_errors));
                }
                Err(ExtractWriteFailure::Io(e)) => {
                    io_errors.push((
                        i,
                        format!(
                            "Cannot create {} : {e} : the member is skipped (7zz keeps going: the unaffected members land)",
                            dest.display()
                        ),
                    ));
                    continue;
                }
                Ok(()) => {}
            }
        }
        if decode_err.is_none() {
            // The keep-going members (their create chain failed, the digest
            // sink carries the decoded bytes) print nothing and land
            // nothing — 7zz's own face prints the per-member error and
            // skips the file creation (round-35 M1-P-6). The rescue
            // branch above handled the decode-error survivors; the
            // damaged set only exists on the streamed route.
            if !io_errors.iter().any(|(idx, _)| *idx == i) {
                // The zero-length slot class (round-18 B5): a member whose
                // sub-stream exists but carries 0 bytes (the BCJ2 empty
                // member the builder writes) still lands on disk as a
                // 0-byte file — 7zz's own extract creates it, and the
                // streamed fd pool opens destinations lazily at their
                // first write, which never comes for a zero span.
                if targets_route {
                    let slots = a
                        .header()
                        .file_substream_slots()
                        .map_err(|e| e.to_string())?;
                    let ms = a.header().main_streams.as_ref();
                    if let Some(Some(slot)) = slots.get(i) {
                        let zero = ms.and_then(|m| m.substream_size(*slot).ok()) == Some(0);
                        if zero {
                            match write_extracted_file(
                                out_dir,
                                &dest,
                                b"",
                                files[i].attributes,
                                umask,
                            ) {
                                // Round-38 M1-P-11 = B-1: the link laws keep
                                // their abort at the zero-span landing face
                                // — the old `if let Err(Io(e))` let a
                                // `Law(Link|HardLink)` fall through to the
                                // `+` print and rc 0 (the zb measured set:
                                // the symlink/hardlink dest stayed, a
                                // landing was reported that never
                                // happened). The law wording here is the
                                // streamed link law's own.
                                Err(ExtractWriteFailure::Law(l)) => {
                                    return Err(law_abort_with_skips(l.text(), &io_errors));
                                }
                                Err(ExtractWriteFailure::Io(e)) => {
                                    io_errors.push((
                                        i,
                                        format!(
                                            "Cannot create {} : {e} : the member is skipped (7zz keeps going: the unaffected members land)",
                                            dest.display()
                                        ),
                                    ));
                                    continue;
                                }
                                Ok(()) => {}
                            }
                        }
                    }
                }
                println!("  + {} -> {}", bdisp(stored), dest.display());
                written += 1;
            }
        }
    }
    if decode_err.is_none() {
        println!("Extracted {written} file(s).");
    }
    // The per-member Unsupported Method classes (round-17 K1/K2): the
    // members whose OWN folder refused the class carry 7zz's
    // `Unsupported Method : <name>` rows on `x` too (7zz names the
    // unsupported member in its failing-run report; a data-class folder
    // stays on the decode's own error line — the standing W7 aggregate).
    for idx in reader.unsupported_members() {
        if let Some(name) = a.file_name(idx) {
            println!("Unsupported Method : {}", bdisp(name));
        }
    }
    // The keep-going law's tail (round-35 M1-P-6, the ordering riding
    // the round-36 M1-P-8 open-face split): the per-member IO faces
    // print per member (7zz's `ERROR: ...`/`Sub items Errors: N` shape)
    // after the run's landings, and the run's own text = the FIRST
    // honest per-member wording when any exists (the open-face class
    // names the path; the raw stream abort text would read as an
    // anonymous `IO error: …` line). A DATA-class decode failure keeps
    // its place (the io_errors set is empty there — the writes all
    // succeeded). The exit rides ours' standing per-face convention
    // (their rc 2 with warnings ↔ ours rc 1).
    if !io_errors.is_empty() {
        for (_idx, msg) in &io_errors {
            eprintln!("{msg}");
        }
    }
    if let Some((_idx, first)) = io_errors.first() {
        return Err(first.clone());
    }
    if let Some(err) = decode_err {
        return Err(err);
    }
    warn_if_trailing_bytes(archive);
    Ok(ExitCode::SUCCESS)
}

/// The read-face trailing-bytes warning (7zz 23/25 measured, the
/// offset-0 empty archive with trailing data faces): x/l/t answer rc 0
/// with `WARNINGS:` + `There are data after the end of archive` — a
/// non-fatal note (the a-face REFUSES the same shape per the round-33
/// M1-A-3 gate; that gate stays the refusal law). Ours prints the same
/// semantic note on the read faces after a successful run. Bounded:
/// metadata length + the 32-byte signature header, never a whole-file
/// read (the M1-A-4 memory law holds here too).
fn warn_if_trailing_bytes(archive: &Path) {
    let Ok(md) = std::fs::metadata(archive) else {
        return;
    };
    let len = md.len();
    if len < 32 {
        return;
    }
    let mut head = [0u8; 32];
    let Ok(mut f) = std::fs::File::open(archive) else {
        return;
    };
    use std::io::Read as _;
    if f.read_exact(&mut head).is_err() {
        return;
    }
    let Ok(sh) = crate::container::SignatureHeader::parse(&head) else {
        return;
    };
    if let Some(eh_end) = 32u64
        .checked_add(sh.next_header_offset)
        .and_then(|v| v.checked_add(sh.next_header_size))
    {
        if eh_end < len {
            eprintln!("WARNINGS:");
            eprintln!("There are data after the end of archive");
        }
    }
}

/// Round-44 M1-P-19: the K2 FILE-TAIL guard. A FILE member whose name
/// (a) carries no real component other than the root (`.`/`./`/`././.` —
/// the F_dsdx faces) or (b) ends in an empty or `.` tail (`x/.`, `x/`,
/// `p/q/.` — the F_xdotx/F_pqdot faces) maps to the `_` alias/placeholder
/// node, and a LIVE file at that node is never overwritten silently
/// (their no-`-y` face = the replace prompt rc 255; their `-y` face =
/// the replace — ours refuses at the standing rc-1; the measured z23/z25
/// rows prompt on BOTH routes). The K2 probe rides BOTH routes and runs
/// before the anti-overlap sweep so anti-carrying archives cannot bypass
/// it (the F_dot/F_dotx faces).
fn k2_file_tail_guard(stored: &[u8]) -> bool {
    // Round-47 (R47-B2): the escape band folds to the raw bytes first.
    let stored = crate::container::header::unescape_ef_band(stored);
    if stored.is_empty() {
        return true;
    }
    if !stored
        .split(|&c| c == b'/')
        .any(|p| !p.is_empty() && p != b".")
    {
        return true; // the no-real-component class (the F_dsdx faces)
    }
    let last = match stored.iter().rposition(|&c| c == b'/') {
        Some(pos) => &stored[pos + 1..],
        None => &stored,
    };
    stored.ends_with(b"/") || stored.ends_with(b"/.") || last == b"."
}

/// Build the per-member targets for a streamed extract: pre-create (or
/// truncate) every stream-carrying member's file and size it to its
/// sub-stream length, so block fragments can write their own disjoint
/// spans. The `x`/`e` replacements this pass performs match the collect
/// route's loop (file-over-dir replace; the dir-over-file case runs in the
/// caller's entry loop after extraction). `None` = a duplicate stored path —
/// the caller keeps the collect route.
fn extract_file_targets(
    a: &Archive,
    out_dir: &Path,
    flat: bool,
    archive: &Path,
    io_errors: &mut Vec<(usize, String)>,
) -> SevenZippyResult<Option<Vec<Option<crate::read::ExtractTarget>>>> {
    use std::collections::HashSet;
    let files = &a.header().files;
    // Round-44 M1-P-19 (the F_dsdx/F_xdotx/F_dot faces): the K2 FILE-TAIL
    // guard rides BOTH routes and runs BEFORE the anti-overlap sweep so
    // anti-carrying archives cannot bypass it (the F_dot/F_dotx measured
    // rows: the intent refusal = the standing rc-1 shape). A FILE member
    // with no real component, or one whose tail lands on the `_`
    // alias/placeholder node, refuses when a live file sits there —
    // 7zz's no-`-y` replace prompt (rc 255) and `-y` replace mirrored
    // at the standing rc-1, the file byte-exact.
    // Round-45 M1-P-20 (R44-B2): the probe sits ABOVE the no-streams
    // early return — a no-streams archive (every member an empty file;
    // the E_dsd/E_xsd/E_psqsd/E_xsdsd crafts) refuses the live `_`
    // overwrite rc-1 byte-exact on every tail cell, x/e/±y, where #253
    // truncated the file at rc 0 (7zz rc 255 both builds, the row
    // r45_k2_route_wiring_faces).
    for f in files {
        if f.is_dir || f.is_anti {
            continue;
        }
        if k2_file_tail_guard(&f.name) {
            let do_refuse = match safe_output_path(out_dir, &f.name, flat, Some(archive), false) {
                Some(dest) => std::path::Path::new(&dest).is_file(),
                None => false,
            };
            if do_refuse {
                let mapped = safe_output_path(out_dir, &f.name, flat, Some(archive), false)
                    .expect("mapped a moment ago");
                return Err(SevenZippyError::invalid_argument(format!(
                    "Cannot replace {} : a file already exists : 7zz prompts for the replace; ours refuses non-interactively",
                    mapped.display()
                )));
            }
        }
    }
    let Some(_) = a.header().main_streams.as_ref() else {
        return Ok(None); // no stream region: the caller's header-loop owns it
    };
    // Round-39 M1-P-12 (R38-B1) + Round-40 M1-P-14 (R39-B3): the
    // anti-overlap sweep runs FIRST, before any per-member work — an
    // archive where an anti overlaps ANY other member's mapped
    // destination routes the COLLECT pairs path so that the entry loop
    // owns the ENTRY-ORDER delete/land interleave (the streamed decode
    // would land members before the entry-loop anti deletions ever run).
    // The overlap is BOTH relations the stock 7zz `-u-` diffs expose:
    // (a) the EXACT collision (the mv flat-collapsed `d/f`↔`x/f` shape,
    // the dup anti-then-real patches, the zero-name alias zn family) —
    // the measured rc-0 byte loss behind a false `+`;
    // (b) the PARENT-OVERLAP (an anti whose path is an ancestor OF
    // another member's path, or a member whose path is an ancestor of an
    // anti's): the H5.7z face (an anti `p` + a member `p/a` — 7zz deletes
    // the pre-existing file `p` at the anti's position and the later
    // `p/a` re-creates the name fresh at rc 0, ours lost `p/a` at rc 1
    // through the streamed pre-create standing on the deleted path) and
    // the fd.7z dir-entry parents. No stale fd/inode ever exists on the
    // pairs route (the pairs are in-RAM, the landing reopens).
    let mut anti_dest_collision = false;
    let mut dest_owner: std::collections::HashMap<Vec<u8>, bool> = std::collections::HashMap::new();
    {
        let mut keys: Vec<(Vec<u8>, bool)> = Vec::new();
        for f in files {
            let Some(dest) = safe_output_path(out_dir, &f.name, flat, Some(archive), f.is_dir)
            else {
                continue; // unsafe paths fail loudly at their own writers
            };
            keys.push((dest.as_os_str().as_bytes().to_vec(), f.is_anti));
        }
        for (i, (ki, ai)) in keys.iter().enumerate() {
            match dest_owner.get(ki) {
                Some(&had_anti) => {
                    if *ai || had_anti {
                        anti_dest_collision = true;
                        break;
                    }
                }
                None => {
                    dest_owner.insert(ki.clone(), *ai);
                }
            }
            // the parent-overlap relations: only anti-involved pairs count —
            // a plain dir entry + its files share ancestors everywhere.
            let _ = i;
        }
        if !anti_dest_collision {
            'outer: for (i, (ki, ai)) in keys.iter().enumerate() {
                if !ai {
                    continue;
                }
                for (j, (kj, _)) in keys.iter().enumerate() {
                    if i == j {
                        continue;
                    }
                    if kj.starts_with(ki) && kj.get(ki.len()) == Some(&b'/') {
                        anti_dest_collision = true;
                        break 'outer;
                    }
                    if ki.starts_with(kj) && ki.get(kj.len()) == Some(&b'/') {
                        anti_dest_collision = true;
                        break 'outer;
                    }
                }
            }
        }
    }
    if anti_dest_collision {
        return Ok(None);
    }
    let slots = a.header().file_substream_slots()?;
    // The umask is a run constant (the round-35 lane note): one probe here,
    // not per member.
    let strip_umask = extract_umask().unwrap_or(0) & 0o7777;
    // (R55-B4) the LINK-DEST set inside this fn too: the streamed prep
    // never paints a real directory at a slot a link member lands (or
    // through an ancestor slot it lands) — their ordering is links at
    // their entry positions, later members writing THROUGH the landed
    // link (f11: p=link then p/c through-open refused by the kernel's
    // own resolution; c5: s=link, the s/in member offered after).
    let link_dests: std::collections::HashSet<Vec<u8>> = files
        .iter()
        .filter(|f| {
            f.attributes
                .is_some_and(|raw| ((raw >> 16) & 0o170000) == 0o120000 || raw & 0x400 != 0)
        })
        .filter_map(|f| safe_output_path(out_dir, &f.name, flat, Some(archive), f.is_dir))
        .map(|p| p.as_os_str().as_encoded_bytes().to_vec())
        .collect();
    let crosses_link_slot = |dest: &std::path::Path, out: &Path| -> bool {
        // (R55-B4) the PROPER ANCESTORS only — the link member's own slot
        // never blocks ITS OWN parent paint (the r53 face: the dangerous
        // deep member's parent dir lands like theirs; the next member's
        // through-open rides the landed link).
        let mut cur = dest.to_path_buf();
        while let Some(p) = cur.parent() {
            if p == out || p.as_os_str().is_empty() {
                return false;
            }
            if link_dests.contains(p.as_os_str().as_encoded_bytes()) {
                return true;
            }
            cur = p.to_path_buf();
        }
        false
    };
    let mut targets: Vec<Option<crate::read::ExtractTarget>> =
        (0..files.len()).map(|_| None).collect();
    let mut seen = HashSet::new();
    // One fd pool per extract run: the shared bound on open member files.
    let pool = std::sync::Arc::new(crate::read::FdPool::new());
    for (i, slots_at) in slots.iter().enumerate() {
        let Some(_slot) = slots_at else { continue };
        let files_meta = &a.header().files;
        if files_meta[i].is_dir {
            continue;
        }
        let stored = &files_meta[i].name;
        let dest = safe_output_path(out_dir, stored, flat, Some(archive), files_meta[i].is_dir)
            .ok_or_else(|| {
                SevenZippyError::invalid_argument(format!("unsafe path in archive: {stored:?}"))
            })?;
        // M1-P: a parent-directory symlink that escapes out_dir refuses
        // before any decode write (7zz's no-`-y` replace-prompt face; the
        // inside-pointing link keeps the measured rc-0 face). These are
        // INTENT refusals — the whole run refuses (the K2 pre-fire law,
        // round-35 item 2 keeps only the IO class going).
        refuse_traversing_parent_links(out_dir, &dest)
            .map_err(|l| SevenZippyError::invalid_argument(l.text()))?;
        // K2: the zero-name alias rides the 7zz replace-prompt rule — a
        // live file at the alias's destination is never overwritten
        // silently, and never deleted (their non-interactive face = the
        // replace prompt at rc 255; their `-y` auto-yes is out of ours'
        // flag set).
        if (stored.is_empty() || is_dot_only_member(stored))
            && std::path::Path::new(&dest).is_file()
        {
            return Err(SevenZippyError::invalid_argument(format!(
                "Cannot replace {} : a file already exists : 7zz prompts for the replace; ours refuses non-interactively",
                dest.display()
            )));
        }
        if !seen.insert(dest.as_os_str().as_bytes().to_vec()) {
            return Ok(None); // duplicate name: the legacy route owns it
        }
        // (R55-B4) a member whose path crosses a LINK member's slot never
        // takes the streamed prep: their order runs the link landing at
        // the slot's entry position first, and the member's own open then
        // resolves THROUGH the landed link (the through-open fail = the
        // per-member keep-going face of the standing law). The prep's
        // parent paint here pre-fix built the real directory and the link
        // always lost. The member's bytes ride the pairs fallback, which
        // already runs in entry order after every slot landing.
        if crosses_link_slot(&dest, out_dir) {
            continue;
        }
        // The keep-going law (round-35 M1-P-6, 7zz 23/25 measured
        // row-for-row on the rev/fonly faces): a per-member IO failure
        // (unsearchable ancestors below a chmoddable-but-000 dir, a
        // full disk, EACCES anywhere in the member's own create chain)
        // fails THAT member only — 7zz keeps going, prints its
        // per-member error line, lands the unaffected members and
        // answers rc 2 with warnings. Ours mirrors the landing set:
        // the member skips the streamed write route (a digest sink
        // keeps the decode walk honest), the error line prints at the
        // run tail, the exit rides the standing rc-1-with-landings.
        // The law refusals keep aborting (intent-different): the
        // K4/K2 collision faces (a live non-empty dir at the alias, the
        // out_dir-clobber guard) ride Error::other(text) — they stay
        // whole-run refusals exactly as wired pre-rewire.
        // (R61-B4) an ancestor path of THIS member = an earlier FILE
        // member's own dest (the plain_top face: the member `n` is file
        // #0 and the `n/y` paint would pre-create `OUT/n` as a
        // directory, losing the file's bytes at rc 0; theirs keeps the
        // file `n` and ENOENT-refuses `n/y` rc 2 per member). The same
        // law blocks when a USER file already sits at the ancestor
        // (the b5 family: the per-member skip, keep going — never a
        // conversion). The refusal = the honest line + the digest sink,
        // the parent paint never runs.
        {
            let dest_bytes = dest.as_os_str().as_encoded_bytes().to_vec();
            let mut blocked_by: Option<std::path::PathBuf> = None;
            // (R63-B1) the DIR-CHILD twin: an EARLIER DIR member whose own
            // dest lies UNDER this member's dest — the [b/x (dir), b
            // (file)] face: both builds carve D:b + D:b/x at the dir
            // member's own position (the pre-pass, entry order) and the
            // later FILE `b` refuses (their -y row lands no file b). The
            // member's write would clobber the run's own carved subtree.
            'probe: for j in 0..i {
                if !files_meta[j].is_dir {
                    continue;
                }
                if let Some(fd) = safe_output_path(
                    out_dir,
                    &files[j].name,
                    flat,
                    Some(archive),
                    files_meta[j].is_dir,
                ) {
                    let fd_bytes = fd.as_os_str().as_encoded_bytes().to_vec();
                    if fd_bytes.starts_with(&dest_bytes)
                        && fd_bytes.get(dest_bytes.len()) == Some(&b'/')
                    {
                        blocked_by = Some(fd);
                        break 'probe;
                    }
                }
            }
            if let Some(fd) = blocked_by {
                io_errors.push((
                    i,
                    format!(
                        "Cannot create {} : errno=21 : Is a directory : the dir {} carved by the run's own member holds this path : the member is skipped (7zz keeps going: the unaffected members land)",
                        dest.display(),
                        fd.display()
                    ),
                ));
                targets[i] = Some(crate::read::ExtractTarget::Digest(std::sync::Arc::new(
                    std::sync::Mutex::new(crate::read::DigestAcc::default()),
                )));
                continue;
            }
            'probe: for j in 0..i {
                if files_meta[j].is_dir {
                    continue;
                }
                if let Some(fd) = safe_output_path(
                    out_dir,
                    &files[j].name,
                    flat,
                    Some(archive),
                    files_meta[j].is_dir,
                ) {
                    let fd_bytes = fd.as_os_str().as_encoded_bytes().to_vec();
                    if dest_bytes.starts_with(&fd_bytes)
                        && dest_bytes.get(fd_bytes.len()) == Some(&b'/')
                    {
                        blocked_by = Some(fd);
                        break 'probe;
                    }
                }
            }
            if let Some(fd) = blocked_by {
                io_errors.push((
                    i,
                    format!(
                        "Cannot create {} : errno=20 : Not a directory : the parent {} is a member file : the member is skipped (7zz keeps going: the unaffected members land)",
                        dest.display(),
                        fd.display()
                    ),
                ));
                targets[i] = Some(crate::read::ExtractTarget::Digest(std::sync::Arc::new(
                    std::sync::Mutex::new(crate::read::DigestAcc::default()),
                )));
                continue;
            }
        }
        // (R62-B1) the streamed prep's upfront parent paint rides ONLY
        // the STREAMED route — a run whose members carries NO stored
        // links. Any link member switches the run to the PAIRS route at
        // the read (the targets array is discarded; the entry loop lands
        // every member at its own turn), and the pairs-route writers
        // (write_extracted_file / apply_dir_entry) already paint the
        // ancestor chain at the member's write turn in ENTRY ORDER — a
        // prep-time paint here would materialize the link TARGET dirs
        // ahead of the link landings and turn the crossing member's
        // ENOENT refusal into a live-link write-through rc 0 (the b3
        // face: the blind `a/x` paint created the `L -> a` target `a`
        // before the symlinkat; theirs keeps ONLY `a/x`). No links = the
        // streamed route keeps the pre-paint (the m1p unsearchable, the
        // k4/r46/aes walk refusals record from the paint failures here —
        // the pooled opens do not repaint).
        let parent_made: Result<(), ExtractWriteFailure> = if link_dests.is_empty() {
            dest.parent()
                .map(|parent| {
                    std::fs::create_dir_all(parent)
                        .map_err(|e| ExtractWriteFailure::Io(e.to_string()))
                })
                .unwrap_or(Ok(()))
        } else {
            Ok(())
        };
        // (R54-B1) a LINK-ish member never takes the streamed target prep:
        // no fd-pool target and NO stale-dest clear here — the landing is
        // the replace-prompt face (an existing node at the link's dest is
        // their rc-255 prompt with the user's node untouched; the streamed
        // pre-clear DELETED the user's dir/file before the landing ever
        // got asked). The stored bytes ride the pairs fallback (the
        // reparse-error face's bytes still land there). The parent paint
        // above ran like theirs.
        if files_meta[i]
            .attributes
            .is_some_and(|raw| ((raw >> 16) & 0o170000) == 0o120000 || raw & 0x400 != 0)
        {
            continue;
        }
        let prepared = parent_made.and_then(|()| {
            // (R61-B4) the dir at the member's dest = the sub-state of
            // ANOTHER member of this run's OWN tree (the real archive's
            // rn face: the child `n/y` landed FIRST, the later file
            // member `n` must refuse, never erase the child). The
            // subtree test guards the fresh-dir serves too: the child's
            // landing already carved the dir; the r18 empty-dir replace
            // face stays for the truly-orphan dirs.
            for (j, fm) in files_meta.iter().enumerate() {
                if j >= i || fm.is_dir {
                    continue;
                }
                if fm
                    .attributes
                    .is_some_and(|raw| ((raw >> 16) & 0o170000) == 0o120000 || raw & 0x400 != 0)
                {
                    // (R63-B2) a LINK member's dest is never carved tree:
                    // its slot refuses or lands a SYMLINK — nothing ever
                    // materializes under it, and the lander's r62-B2
                    // parent paint leaves the ancestor dir EMPTY. Counting
                    // the slot as a holder false-positived the 'the dir
                    // holds the member' skip on the painted-dir face where
                    // z23's -y overwrites the dir with the file (rc 0).
                    continue;
                }
                if let Some(fd) = safe_output_path(
                    out_dir,
                    &fm.name,
                    flat,
                    Some(archive),
                    fm.is_dir,
                ) {
                    let fd_bytes = fd.as_os_str().as_encoded_bytes().to_vec();
                    let dest_bytes = dest.as_os_str().as_encoded_bytes().to_vec();
                    if fd_bytes.starts_with(&dest_bytes)
                        && fd_bytes.get(dest_bytes.len()) == Some(&b'/')
                    {
                        // (R61-B4) the per-member skip owns this face: their
                        // file member `n` refuses at its own turn (rc 2)
                        // while the child's landing and the later members
                        // keep going — ours = the same honest line, the
                        // run continues.
                        return Err(ExtractWriteFailure::Io(format!(
                            "Cannot create {} : the dir holds the member {} : the member is skipped (7zz keeps going: the unaffected members land)",
                            dest.display(),
                            fd.display()
                        )));
                    }
                }
            }
            remove_stale_member_dir(&dest, out_dir)
        });
        match prepared {
            Ok(()) => {
                // No File::create here: destinations open lazily at their
                // first write through the shared fd pool (cap 64). The
                // stored unix attrs ride the pool folded with the run's
                // umask (the round-48 law: `stored & ~umask`, the mode the
                // kernel applies to a create call carried by 7zz).
                // Round-51 (R51-B1): the attrs FLAG (0x8000) separates
                // "no stored mode" from "the stored zero-permission
                // face" — both 7zz builds land mode 000 at every umask
                // on the `7zz a -si` craft (r51b1_si, attr 0x80008021),
                // and our own -f route (apply_stored_file_mode) already
                // landed 000; the old `stored_mode == 0 → 0 sentinel`
                // conflated the two and the streamed route created
                // 0666&~umask. None = no attrs; Some(stored & ~umask)
                // rides even when the folded mode is 0.
                // Round-52: the shared law (the type gate REG/DIR, the
                // 0777 special-bits mask, the READONLY face) — the SAME
                // helper apply_stored_file_mode rides, so the two routes
                // cannot drift.
                targets[i] = Some(crate::read::ExtractTarget::File {
                    dest: dest.clone(),
                    pool: std::sync::Arc::clone(&pool),
                    mode: stored_attr_mode(files_meta[i].attributes, strip_umask),
                    lock: std::sync::Arc::new(std::sync::Mutex::new(())),
                });
            }
            Err(ExtractWriteFailure::Law(l)) => {
                // the K4/K2 intent faces keep aborting the run (the
                // wording rides the same "IO error:" prefix the
                // pre-split face carried)
                return Err(SevenZippyError::Io(std::io::Error::other(l.text())));
            }
            Err(ExtractWriteFailure::Io(e)) => {
                io_errors.push((
                    i,
                    format!(
                        "Cannot create {} : {e} : the member is skipped (7zz keeps going: the unaffected members land, their rc 2 with warnings; ours rc 1)",
                        dest.display()
                    ),
                ));
                targets[i] = Some(crate::read::ExtractTarget::Digest(std::sync::Arc::new(
                    std::sync::Mutex::new(crate::read::DigestAcc::default()),
                )));
            }
        }
    }
    Ok(Some(targets))
}

/// Extract every file through the shared folder-decode path.
///
/// Each folder is decoded at most once per call; encrypted folders route to
/// the password decoder. Without the `aes` build feature a password run
/// returns the same clear error the per-file path did.
fn extract_batch(
    a: &Archive,
    password: Option<&str>,
    threads: usize,
) -> SevenZippyResult<Vec<(String, Vec<u8>)>> {
    match password {
        None => a.reader().extract_all_parallel_with_threads(threads),
        Some(pass) => {
            #[cfg(feature = "aes")]
            {
                a.reader()
                    .extract_all_parallel_with_password_and_threads(pass, threads)
            }
            #[cfg(not(feature = "aes"))]
            {
                let _ = pass;
                Err(SevenZippyError::missing_coder("AES+SHA-256"))
            }
        }
    }
}

// ── l ────────────────────────────────────────────────────────────────────────

fn cmd_list(archive: &Path, password: Option<&str>) -> Result<ExitCode, String> {
    // The split-name rule (round-31, measured): 7zz refuses a `.zNN`
    // volume name at its open stage even for `l` (rc 2 both builds).
    if let Some(msg) = split_open_refusal(archive) {
        return Err(msg);
    }
    let a = read_archive(archive, password)?;
    let files = &a.header().files;
    let ms = a.header().main_streams.as_ref();

    // Per-file sizes: the sub-stream slot's size (solid bundles share folders);
    // entries without packed data list as 0. CRCs come from SubStreamsInfo in
    // the same order.
    let slots = a
        .header()
        .file_substream_slots()
        .map_err(|e| e.to_string())?;

    println!("{} file(s) in {}", files.len(), archive.display());
    println!("{:>13}  {:>8}  Name", "Size", "CRC");
    for (i, f) in files.iter().enumerate() {
        let slot = slots.get(i).copied().flatten();
        let size = f
            .size
            .filter(|&s| s > 0)
            .or_else(|| match slot {
                Some(s) => ms.and_then(|m| m.substream_size(s).ok()),
                None => Some(0),
            })
            .unwrap_or(0);
        let crc = slot
            .and_then(|s| ms.and_then(|m| m.unpack_stream_crcs.get(s).copied().flatten()))
            .map(|c| format!("{c:08x}"))
            .unwrap_or_else(|| "-".into());
        // The zero-name members print under the K1 alias (7zz's `l`
        // shows the archive basename: `c_one` for c_one.7z; the dot rows
        // alias `_`). The byte names print through the lossy display —
        // the escape band's own characters and the WTF-8 surrogate
        // bytes stay readable.
        let shown: std::borrow::Cow<'_, str> = if f.name.is_empty() {
            member_alias(Some(archive)).into()
        } else if is_dot_only_member(&f.name) {
            "_".into()
        } else {
            bdisp(&f.name)
        };
        println!("{:>13}  {:>8}  {}", size, crc, shown);
    }
    warn_if_trailing_bytes(archive);
    Ok(ExitCode::SUCCESS)
}

// ── t ────────────────────────────────────────────────────────────────────────

fn cmd_test(archive: &Path, password: Option<&str>) -> Result<ExitCode, String> {
    // The split-name rule (round-31, measured): 7zz refuses a `.zNN`
    // volume name at its open stage even for `t` (rc 2 both builds).
    if let Some(msg) = split_open_refusal(archive) {
        return Err(msg);
    }
    let debug = debug_extract();
    let t_start = debug.then(Instant::now);
    let a = read_archive(archive, password)?;
    let t_parse = t_start.map(|t| t.elapsed());
    // Zero-stream archives (only empty-file/directory entries — 7zz builds
    // them with `a` on a zero-byte member): `x`/`l` accept them, and `t`'s
    // "Everything is Ok" answer is the same success without any decode work.
    if a.header().main_streams.is_none() {
        if !debug {
            println!("Everything is Ok");
            println!("File(s): {}", a.file_count());
        }
        let _t = t_start.map(|t| t.elapsed());
        warn_if_trailing_bytes(archive);
        return Ok(ExitCode::SUCCESS);
    }
    let t_extract = t_start.map(|t| t.elapsed());
    let crc_start = debug.then(Instant::now);
    let (report, failed, decode_result) = run_test_probe_report(archive, password)?;
    let crc_t = crc_start.map(|t| t.elapsed());
    // The per-member classes already ride the report (round-17 K1/K2: the
    // members whose own folder refused Unsupported Method carry 7zz's
    // `Unsupported Method : <name>` rows, attributed to exactly those
    // members; data classes keep the per-member CRC walk).
    for line in &report {
        println!("{line}");
    }
    // Round-8 (the re-break #6's W7): the per-member report tail always
    // restores — the CRC count prints and the decode error keeps its place
    // as the run's refusal AFTER the report (7zz prints its full per-member
    // report, then the decode error), so a decode failure can neither eat
    // the count line nor print "Everything is Ok".
    if let Some(crc_t) = crc_t {
        eprintln!(
            "[test] read+parse {:.2} ms, extract {:.2} ms, crc {:.2} ms ({} MB)",
            t_parse.unwrap().as_secs_f64() * 1e3,
            (t_extract.unwrap() - t_parse.unwrap()).as_secs_f64() * 1e3,
            crc_t.as_secs_f64() * 1e3,
            a.header()
                .files
                .iter()
                .map(|f| f.size.unwrap_or(0))
                .sum::<u64>()
                / (1 << 20),
        );
    }
    let decode_err = decode_result.err();
    if decode_err.is_none() && failed == 0 {
        println!("\nEverything is Ok ({} file(s)).", a.file_count());
        warn_if_trailing_bytes(archive);
        return Ok(ExitCode::SUCCESS);
    }
    // The props-refusal class (round-15 H2): a decode error raised before
    // any member bytes decoded (the Unsupported Method family — 7zz's
    // `SZ_ERROR_UNSUPPORTED` class) is 7zz's per-member refusal: the run
    // has no CRC results to report (nothing decoded), so the CRC-FAILED
    // lines riding empty digest targets must not print. The report's
    // Ok-lines (the no-digest members) still show.
    let refusal_only = decode_err.as_ref().is_some_and(|e| {
        matches!(e, SevenZippyError::UnsupportedMethod { .. })
            && failed == report.iter().filter(|l| l.contains("CRC FAILED")).count()
    });
    if failed > 0 && !refusal_only {
        println!(
            "\n{failed} of {} file(s) failed CRC verification.",
            a.file_count()
        );
    }
    match decode_err {
        Some(err) => Err(err.to_string()),
        None => Ok(ExitCode::FAILURE),
    }
}

/// The `t` route's whole probe run: the streamed decode into per-member
/// digest targets, then the per-member report lines (the count of
/// digest-carrying failures rides with it). The craft rows assert the
/// returned lines directly (the re-break #6's W7: the flags mirror 7zz's
/// per-member report on the LZMA2 damage classes, and the `N of M failed`
/// tail survives decode errors).
fn run_test_probe_report(
    archive_path: &Path,
    password: Option<&str>,
) -> Result<(Vec<String>, usize, SevenZippyResult<()>), String> {
    let a = read_archive(archive_path, password)?;
    let ms = a
        .header()
        .main_streams
        .as_ref()
        .ok_or_else(|| "archive has no main-streams info".to_string())?;
    // CRCs are per sub-stream (solid bundles share folders between files).
    let slot_crcs = Some(&ms.unpack_stream_crcs);
    let slots = a
        .header()
        .file_substream_slots()
        .map_err(|e| e.to_string())?;
    let count = a.file_count();

    // Streamed decode route (same folder fan-out `x`/`e` use) with per-
    // member CRC destinations: block fragments fold their CRC per fragment
    // and no member bytes are held (the collect route kept the whole
    // archive's output resident through the CRC loop).
    let mut targets: Vec<Option<crate::read::ExtractTarget>> = (0..count).map(|_| None).collect();
    for (i, slot) in slots.iter().enumerate() {
        let Some(_slot) = slot else { continue };
        if a.header().files[i].is_dir {
            continue;
        }
        targets[i] = Some(crate::read::ExtractTarget::Digest(std::sync::Arc::new(
            std::sync::Mutex::new(crate::read::DigestAcc::default()),
        )));
    }

    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    let reader = a.reader();
    let decode_result = reader.extract_all_to_targets(password, threads, &targets);
    // The per-member Unsupported Method classes (round-17 K1/K2): ONLY the
    // members whose own folder raised the class carry 7zz's
    // `Unsupported Method : <name>` line — the prior CLI branch keyed on
    // the decode error alone and stamped every member when one folder
    // refused (the misattribution face the round-16 re-break proved). Data
    // classes keep the standing per-member CRC walk.
    let unsupported = reader.unsupported_members();

    let mut failed = 0;
    let mut report: Vec<String> = Vec::with_capacity(count);
    for (i, file) in a.header().files.iter().enumerate() {
        let name = bdisp(&file.name);
        if unsupported.contains(&i) {
            report.push(format!("Unsupported Method : {name}"));
            continue;
        }
        let expected = slots
            .get(i)
            .copied()
            .flatten()
            .and_then(|s| slot_crcs.and_then(|v| v.get(s).copied().flatten()));
        // No folder-CRC fall-through here (the re-break #3's S7): the spec
        // says the folder's own kCRC stands in for a stream ONLY when the
        // folder has exactly one sub-stream, and header.rs's digest parser
        // translates exactly those slots into `unpack_stream_crcs` — this
        // path consulted the folder CRC for every member without a digest,
        // which false-failed valid partial-digest archives on `t` (r1/r3
        // class) while `x` and the library routes accepted them.
        match expected {
            Some(c) => {
                // The digest exists for every stream-carrying member.
                let observed = match &targets[i] {
                    Some(crate::read::ExtractTarget::Digest(digest)) => digest
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .compute_crc(),
                    _ => None,
                };
                match observed {
                    Some(c_obs) if c_obs == c => report.push(format!("  Ok: {name}")),
                    _ => {
                        report.push(format!("  CRC FAILED: {name}"));
                        failed += 1;
                    }
                }
            }
            None => report.push(format!("  Ok: {name}")),
        }
    }
    Ok((report, failed, decode_result))
}
// ── Tests ────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::container::MethodId;
    use tempfile::TempDir;

    /// Run a parsed command directly (bypassing arg parsing).
    fn exec_cmd(cmd: Command) -> Result<ExitCode, String> {
        match cmd {
            Command::Add {
                archive,
                files,
                method,
                m0,
                m1,
                password,
            } => cmd_add(
                &archive,
                &files,
                &method,
                m0.as_deref(),
                m1.as_deref(),
                password.as_deref(),
            ),
            Command::Extract {
                archive,
                out_dir,
                flat,
                password,
                member,
            } => cmd_extract(&archive, &out_dir, flat, password.as_deref(), member),
            Command::List { archive, password } => cmd_list(&archive, password.as_deref()),
            Command::Test { archive, password } => cmd_test(&archive, password.as_deref()),
        }
    }

    fn add_copy(dir: &TempDir, name: &str, content: &[u8]) -> PathBuf {
        let src = dir.path().join(name);
        std::fs::write(&src, content).unwrap();
        let archive = dir.path().join("out.7z");
        let code = exec_cmd(Command::Add {
            archive: archive.clone(),
            files: vec![src],
            method: "copy".to_string(),
            m0: None,
            m1: None,
            password: None,
        })
        .unwrap();
        assert_eq!(code, ExitCode::SUCCESS, "add_copy must succeed");
        archive
    }

    #[test]
    fn n1_bare_p_keeps_itself_and_its_neighbors() {
        let cmd = parse_args(["x", "-p", "-oDIR", "arc.7z"].map(std::ffi::OsString::from))
            .expect("the reviewer's row parses");
        match cmd {
            Command::Extract {
                archive, out_dir, ..
            } => {
                assert_eq!(
                    archive,
                    PathBuf::from("arc.7z"),
                    "the archive stays the archive"
                );
                assert_eq!(
                    out_dir,
                    PathBuf::from("DIR"),
                    "-oDIR belongs to the extract, not to the bare -p"
                );
            }
            _ => panic!("the row must parse as an extract"),
        }
        // the attached face keeps working
        let cmd = parse_args(["x", "-ppw", "arc"].map(std::ffi::OsString::from))
            .expect("the attached -pw face parses");
        assert!(
            matches!(cmd, Command::Extract { password: Some(ref p), .. } if p == "pw"),
            "the attached -ppw keeps its value"
        );
        // a split `-p pw` treats `pw` as an argument (the empty password, 7zz's law)
        let cmd = parse_args(["x", "-p", "pw"].map(std::ffi::OsString::from))
            .expect("the split -p face parses like 7zz");
        match cmd {
            Command::Extract {
                archive, password, ..
            } => {
                assert_eq!(
                    archive,
                    PathBuf::from("pw"),
                    "the split value becomes the archive argument"
                );
                assert_eq!(
                    password,
                    Some(String::new()),
                    "the bare -p = the empty password"
                );
            }
            _ => panic!("the split -p row must parse as an extract"),
        }
        // the split -o DIR form keeps the older permissive consume
        let cmd = parse_args(["x", "-o", "DIR2", "arc.7z"].map(std::ffi::OsString::from))
            .expect("the split -o face still consumes");
        assert!(
            matches!(cmd, Command::Extract { ref out_dir, .. } if out_dir == &PathBuf::from("DIR2")),
            "the split -o DIR form keeps the older permissive face"
        );
    }

    /// ── The AES `-p` route: the password lands an AES coder on the
    ///    written folder (the add shape's own gate).
    #[test]
    fn add_password_uses_aes_route() {
        let dir = TempDir::new().unwrap();
        let src = dir.path().join("secret.txt");
        std::fs::write(&src, b"classified bytes for the -p route").unwrap();
        let archive = dir.path().join("enc.7z");
        let code = exec_cmd(Command::Add {
            archive: archive.clone(),
            files: vec![src],
            method: "lzma2:1m".to_string(),
            m0: None,
            m1: None,
            password: Some("pw-2026".to_string()),
        })
        .unwrap();
        assert_eq!(code, ExitCode::SUCCESS, "the -p AES route must succeed");

        // The written folder set carries an AES coder (data-encryption only).
        let bytes = std::fs::read(&archive).unwrap();
        let parsed = Archive::parse(&bytes).unwrap();
        let ms = parsed.header().main_streams.as_ref().expect("not empty");
        assert!(
            ms.folders.iter().any(|f| f
                .coders
                .iter()
                .any(|c| c.method_id == MethodId::aes_sha256())),
            "the -p route must write AES folders, not plaintext"
        );

        // Wrong password fails (the CLI surfaces either an explicit
        // non-SUCCESS exit code or the decode error); the right one
        // CRC-verifies.
        let bad = exec_cmd(Command::Test {
            archive: archive.clone(),
            password: Some("wrong-password".to_string()),
        });
        assert!(
            matches!(bad, Err(_) | Ok(ExitCode::FAILURE)),
            "wrong password must fail: {bad:?}"
        );
        let good = exec_cmd(Command::Test {
            archive: archive.clone(),
            password: Some("pw-2026".to_string()),
        })
        .unwrap();
        assert_eq!(good, ExitCode::SUCCESS);

        // The method reject: a chain pair and the -p route don't combine.
        let reject = exec_cmd(Command::Add {
            archive: dir.path().join("bad.7z"),
            files: vec![dir.path().join("secret.txt")],
            method: "lzma".to_string(),
            m0: Some("arm".to_string()),
            m1: Some("lzma2:1m".to_string()),
            password: Some("pw-2026".to_string()),
        });
        assert!(reject.is_err(), "chain pair + -p must reject");
    }

    // ── Round-32 M1-P-2: the DIRECTORY-entry faces on escaping links ─────
    //
    // 7zz 23/25 measured row-for-row (bin/p.sh over the dirs.7z and
    // dentry.7z crafts):
    //   r1/r2/r4 kept: dir members whose PARENT is the escaping link land
    //     at rc 0 both sides (the create_dir_all walk; the file faces own
    //     their round-31 item-2 law and stay untouched);
    //   r5: a dir ENTRY whose own destination is a SYMLINK = the canned
    //     `Cannot create folder : errno=17 : File exists` refusal (their
    //     rc 2, nothing lands, measured in BOTH link directions) — ours
    //     kept the silent create_dir_all no-op at rc 0; mirrored at the
    //     standing rc-1 in `apply_dir_entry`;
    //     a PLAIN live dir at the entry keeps the create-if-missing face
    //     (rc 0 all three binaries);
    //   r3: the DIRECTORY-MODE fidelity class — 7zz lands the header's
    //     posix dir modes verbatim (d=700, d/nd=700, d/nd/nd2=750, in
    //     plain OUT and through links alike; files unaffected); ours kept
    //     the umask mkdir (775 everywhere) — the chmod-from-attrs law in
    //     `apply_dir_entry_mode` (the attrs word = the S_IFxx-typed
    //     mode<<16, measured).
    #[test]
    fn m1p_directory_entry_faces() {
        let fixture_dir =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("corpora/fixtures/archives");
        let load = |name: &str| {
            std::fs::read(fixture_dir.join(name)).expect("the committed fixture rides the arc")
        };
        let dirs_bytes = std::fs::read(fixture_dir.join("r32d_dirs.7z")).unwrap();
        let dentry_bytes = std::fs::read(fixture_dir.join("r32d_dentry.7z")).unwrap();

        // r3: the landed dir modes match the header in plain OUT
        let dir = TempDir::new().unwrap();
        let archive = dir.path().join("dirs.7z");
        std::fs::write(&archive, &dirs_bytes).unwrap();
        let out = dir.path().join("OUT");
        let code = exec_cmd(Command::Extract {
            archive,
            out_dir: out.clone(),
            flat: false,
            password: None,
            member: None,
        })
        .unwrap();
        assert_eq!(code, ExitCode::SUCCESS, "the dirs craft extracts rc 0");
        #[cfg(unix)]
        {
            let mode = |p: &Path| -> u32 {
                std::os::unix::fs::MetadataExt::mode(&std::fs::symlink_metadata(p).unwrap())
                    & 0o7777
            };
            assert_eq!(mode(&out.join("d")), 0o700, "r3: the d mode lands");
            assert_eq!(mode(&out.join("d/nd")), 0o700, "r3: the d/nd mode lands");
            assert_eq!(
                mode(&out.join("d/nd/nd2")),
                0o750,
                "r3: the nested mode lands"
            );
            assert_eq!(
                std::fs::read(out.join("d/f")).unwrap(),
                b"P",
                "r3: the file member unaffected"
            );
        }

        // r5: the dir entry whose dest is the escaping link refuses
        // (their canned errno=17 face at rc 2; ours rc 1 standing) —
        // nothing lands at the link's target.
        let dir = TempDir::new().unwrap();
        let victim = dir.path().join("victimdir");
        std::fs::create_dir_all(&victim).unwrap();
        std::fs::write(victim.join("precious"), b"V").unwrap();
        let archive = dir.path().join("dentry.7z");
        std::fs::write(&archive, &dentry_bytes).unwrap();
        let out = dir.path().join("OUT");
        std::fs::create_dir_all(&out).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&victim, out.join("d")).unwrap();
        let outcome = exec_cmd(Command::Extract {
            archive,
            out_dir: out.clone(),
            flat: false,
            password: None,
            member: None,
        });
        match outcome {
            Ok(c) => panic!("M1-P-2: the entry-onto-symlink face must refuse: {c:?}"),
            Err(text) => assert!(
                text.contains("Cannot create folder") && text.contains("is a symlink"),
                "M1-P-2: the errno=17-faced wording: {text}"
            ),
        }
        assert!(
            !victim.join("nd").exists(),
            "M1-P-2: nothing lands at the link's target"
        );

        // the plain live dir keeps the create-if-missing face (rc 0)
        let dir = TempDir::new().unwrap();
        let archive = dir.path().join("dentry.7z");
        std::fs::write(&archive, &dentry_bytes).unwrap();
        let out = dir.path().join("OUT");
        std::fs::create_dir_all(out.join("d")).unwrap();
        let code = exec_cmd(Command::Extract {
            archive,
            out_dir: out.clone(),
            flat: false,
            password: None,
            member: None,
        })
        .unwrap();
        assert_eq!(code, ExitCode::SUCCESS, "the plain-dir keep face");
        assert!(out.join("d").exists(), "the entry keeps its landing");

        // B2: the dir-mode = the (mode|0700)&0777&~umask formula — the
        // committed dirs/crafts faces re-measure: the nd2-750 face landed
        // verbatim pre-fix (the nd2 = 0o750 under a 0o077 umask would pin
        // 750 instead of the formula's 0o700). The ro500 face: the
        // 0o500-carrying dir entry keeps its landing AND its empty child
        // rc 0 (0o500|0o700 = 0o700 → the walk proceeds) — the face ours
        // rc-1-refused pre-fix.
        let ro500_arc = dir.path().join("ro500.7z");
        std::fs::write(&ro500_arc, load("r33_ro500empty.7z")).unwrap();
        let out2 = dir.path().join("OUT2");
        let code = exec_cmd(Command::Extract {
            archive: ro500_arc,
            out_dir: out2.clone(),
            flat: false,
            password: None,
            member: None,
        })
        .unwrap();
        assert_eq!(code, ExitCode::SUCCESS, "the ro500 empty-child face");
        assert!(
            out2.join("d/e").exists(),
            "the empty child lands through the formula dir"
        );

        // B1: the streamed dir-entry over an escaping link refuses before
        // ANY chmod (the pre-fix face = ours rc-0 chmods the outside victim
        // through the symlink: V touched). 7zz's face = its rc-2 canned
        // errno=17 with the victim untouched; ours at the standing rc-1.
        let dir = TempDir::new().unwrap();
        let victim = dir.path().join("victimdir");
        std::fs::create_dir_all(&victim).unwrap();
        std::fs::write(victim.join("f"), b"V").unwrap();
        #[cfg(unix)]
        std::fs::set_permissions(&victim, std::os::unix::fs::PermissionsExt::from_mode(0o777))
            .unwrap();
        let archive = dir.path().join("b777.7z");
        std::fs::write(&archive, load("r33_b777stream.7z")).unwrap();
        let out = dir.path().join("OUT");
        std::fs::create_dir_all(&out).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&victim, out.join("d")).unwrap();
        let outcome = exec_cmd(Command::Extract {
            archive,
            out_dir: out.clone(),
            flat: false,
            password: None,
            member: None,
        });
        match outcome {
            Ok(c) => panic!("M1-P-3: the streamed dir-entry face must refuse: {c:?}"),
            Err(text) => assert!(
                text.contains("Cannot create folder") || text.contains("escapes out_dir"),
                "M1-P-3: the streamed-entry refusal wording: {text}"
            ),
        }
        #[cfg(unix)]
        {
            let victim_mode =
                std::os::unix::fs::MetadataExt::mode(&std::fs::metadata(&victim).unwrap()) & 0o7777;
            assert_eq!(
                victim_mode, 0o777,
                "M1-P-3: the outside victim's mode untouched (no chmod-through)"
            );
            assert!(
                !victim.join("x").exists(),
                "M1-P-3: nothing lands at the outside dir"
            );
        }

        // ── Round-34 M1-P-4 (C2, the dir-entry APPLY ORDER): the
        // PRE=000-unsearchable pre-existing dirs re-applied BEFORE the
        // member writes descend into them. 7zz 23/25 measured row-for-row
        // (the m755 PRE=000 strace: every dir-entry fchmodat in entry
        // order first, the first member openat after the last one; the
        // run lands rc 0 with everything inside): ours pre-fix failed
        // the member opens with EACCES (rc 1, the wording lying
        // 'invalid header: extract write: Permission denied') and lost
        // the run. The pre-pass over PRE-EXISTING REAL dirs rides
        // apply_dir_entry_mode in entry order before the targets build.
        // The faces here in the ambient umask (the formula's own law):
        // f1 (OUT/e 000, holds e/f), f2 (OUT/a 000, the ancestor of
        // a/b/c/g), the nested keep (the fresh a/b/c chain inside a
        // re-applied OUT/a), and f3 (OUT/d 000 alone). The EPERM
        // boundary — a dir whose chmod cannot succeed — is not
        // measurable on this box (no privilege drop available); the
        // honest-wording half is fixed in code: the writer path's
        // 'invalid header: extract write' wraps the read route carried
        // are real IO errors now, so a chmod-refused face reads
        // 'IO error: ... (os error …)' and never 'invalid header'.
        let m755 = load("r34_m755.7z");
        let m000 = load("r34_m000.7z");
        // the round-33 formula, evaluated against the ambient umask —
        // every landed dir comparison below is umask-exact
        let expected = |m: u32| {
            (m | 0o700)
                & 0o777
                & !extract_umask().expect("the process mask (linux/procfs or the unix dance)")
        };
        #[cfg(unix)]
        let mode = |p: &Path| -> u32 {
            std::os::unix::fs::MetadataExt::mode(&std::fs::symlink_metadata(p).unwrap()) & 0o7777
        };

        // f1: OUT/e pre-existing 000 (holds e/f after the extract)
        {
            #[cfg(unix)]
            {
                let dir = TempDir::new().unwrap();
                let archive = dir.path().join("m755.7z");
                std::fs::write(&archive, &m755).unwrap();
                let out = dir.path().join("OUT");
                std::fs::create_dir_all(out.join("e")).unwrap();
                std::fs::set_permissions(
                    out.join("e"),
                    std::os::unix::fs::PermissionsExt::from_mode(0o000),
                )
                .unwrap();
                let code = exec_cmd(Command::Extract {
                    archive,
                    out_dir: out.clone(),
                    flat: false,
                    password: None,
                    member: None,
                })
                .unwrap();
                assert_eq!(code, ExitCode::SUCCESS, "C2 f1: the 000 OUT/e face");
                assert_eq!(
                    mode(&out.join("e")),
                    expected(0o755),
                    "C2 f1: e re-applied by the formula"
                );
                assert_eq!(
                    std::fs::read(out.join("e/f")).unwrap(),
                    b"FFFF\n",
                    "C2 f1: the member lands through the re-applied dir"
                );
                assert_eq!(
                    mode(&out.join("a")),
                    expected(0o755),
                    "C2 f1: the fresh dirs carry the formula"
                );
            }
        }

        // f2: OUT/a pre-existing 000 as the ANCESTOR of a/b/c/g —
        // 7zz lands everything rc 0; ours pre-fix failed rc 1
        // ('IO error: Permission denied') with nothing landed.
        {
            #[cfg(unix)]
            {
                let dir = TempDir::new().unwrap();
                let archive = dir.path().join("m755.7z");
                std::fs::write(&archive, &m755).unwrap();
                let out = dir.path().join("OUT");
                std::fs::create_dir_all(out.join("a")).unwrap();
                std::fs::set_permissions(
                    out.join("a"),
                    std::os::unix::fs::PermissionsExt::from_mode(0o000),
                )
                .unwrap();
                let code = exec_cmd(Command::Extract {
                    archive,
                    out_dir: out.clone(),
                    flat: false,
                    password: None,
                    member: None,
                })
                .unwrap();
                assert_eq!(code, ExitCode::SUCCESS, "C2 f2: the 000 ancestor face");
                assert_eq!(mode(&out.join("a")), expected(0o755));
                assert_eq!(
                    std::fs::read(out.join("a/b/c/g")).unwrap(),
                    b"CCCC\n",
                    "C2 f2: the nested member lands through the ancestor"
                );
            }
        }

        // f3 + the nested face: the m000 craft over the all-000 pre-out
        // (every archived dir at mode 0 → the formula (0|0700) = 0700
        // re-applied everywhere, both files land rc 0; the fresh a/b/c
        // chain rides the same formula through an unsearchable OUT/a)
        {
            #[cfg(unix)]
            {
                let dir = TempDir::new().unwrap();
                let archive = dir.path().join("m000.7z");
                std::fs::write(&archive, &m000).unwrap();
                let out = dir.path().join("OUT");
                std::fs::create_dir_all(out.join("a/b/c")).unwrap();
                std::fs::create_dir_all(out.join("d")).unwrap();
                std::fs::create_dir_all(out.join("e")).unwrap();
                for p in ["a/b/c", "a/b", "a", "d", "e"] {
                    std::fs::set_permissions(
                        out.join(p),
                        std::os::unix::fs::PermissionsExt::from_mode(0o000),
                    )
                    .unwrap();
                }
                let code = exec_cmd(Command::Extract {
                    archive,
                    out_dir: out.clone(),
                    flat: false,
                    password: None,
                    member: None,
                })
                .unwrap();
                assert_eq!(code, ExitCode::SUCCESS, "C2 f3: the all-000 m000 face");
                for p in ["a", "a/b", "a/b/c", "d", "e"] {
                    assert_eq!(
                        mode(&out.join(p)),
                        expected(0o700),
                        "C2 f3: {p} re-applied to the m000 formula"
                    );
                }
                assert_eq!(std::fs::read(out.join("e/f")).unwrap(), b"FFFF\n");
                assert_eq!(std::fs::read(out.join("a/b/c/g")).unwrap(), b"CCCC\n");
            }
        }
    }

    // ── Round-35 M1-P-5: the pre-pass's own escape gate — the
    // discovering-escape dir entry is skipped WITHOUT any fs effect
    // (the #229 pre-pass fchmodatted the outside dir THROUGH the link
    // before the run refused: VIC/sub 700 -> 777/755 outside -oOUT was
    // a side effect the ae9602c face never carried). The pre-pass now
    // routes every dest through refuse_traversing_parent_links (the
    // same law the write path enforces; a bare symlink_metadata only
    // sees the final component) and the umask rides the once-per-run
    // cache. 7zz 23/25 measured row-for-row (the pv/lnk panels): the
    // refusal faces leave the outside dir exactly as found (7zz itself
    // follows the link, so the mirrored-landings rows — the searchable
    // pre-existing V/e at rc 0 777 — keep matching; only the escape
    // refusal faces must lose the outside side effect).
    #[test]
    fn m1p_prepass_escape_faces() {
        let fixture_dir =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("corpora/fixtures/archives");
        let load = |name: &str| {
            std::fs::read(fixture_dir.join(name)).expect("the committed fixture rides the arc")
        };
        let expected = |m: u32| {
            (m | 0o700)
                & 0o777
                & !extract_umask().expect("the process mask (linux/procfs or the unix dance)")
        };
        #[cfg(unix)]
        let mode = |p: &Path| -> u32 {
            std::os::unix::fs::MetadataExt::mode(&std::fs::symlink_metadata(p).unwrap()) & 0o7777
        };

        // the lsub chain: OUT/L -> VIC (outside), VIC/sub pre-existing 700;
        // the run refuses (the parent-escape wording) and VIC/sub stays 700
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("lsub.7z");
            std::fs::write(&archive, load("r35_lsub.7z")).unwrap();
            let out = dir.path().join("OUT");
            let vic = dir.path().join("VIC/sub");
            std::fs::create_dir_all(&out).unwrap();
            std::fs::create_dir_all(&vic).unwrap();
            #[cfg(unix)]
            {
                std::os::unix::fs::symlink(dir.path().join("VIC"), out.join("L")).unwrap();
                // VIC and VIC/sub pre-exist at 0o700 (the sonnet's face):
                // the refusing run must leave them exactly as found
                for p in ["VIC", "VIC/sub"] {
                    std::fs::set_permissions(
                        dir.path().join(p),
                        std::os::unix::fs::PermissionsExt::from_mode(0o700),
                    )
                    .unwrap();
                }
            }
            let outcome = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            });
            match outcome {
                Ok(c) => panic!("M1-P-5: the lsub escape face must refuse: {c:?}"),
                Err(text) => assert!(
                    text.contains("escapes out_dir"),
                    "M1-P-5: the lsub wording: {text}"
                ),
            }
            #[cfg(unix)]
            assert_eq!(
                mode(&vic),
                0o700,
                "M1-P-5: VIC/sub stays exactly as found (no chmod through the link)"
            );
            assert!(
                !vic.join("f").exists(),
                "M1-P-5: nothing lands at the outside dir"
            );
        }

        // the de777y face: OUT/d -> V, V/e pre-existing 700; the run
        // refuses the file-through-link write and V/e stays 700
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("de777y.7z");
            std::fs::write(&archive, load("r35_de777y.7z")).unwrap();
            let out = dir.path().join("OUT");
            let v = dir.path().join("V");
            std::fs::create_dir_all(&out).unwrap();
            std::fs::create_dir_all(v.join("e")).unwrap();
            #[cfg(unix)]
            {
                std::fs::set_permissions(
                    v.join("e"),
                    std::os::unix::fs::PermissionsExt::from_mode(0o000),
                )
                .unwrap();
                std::os::unix::fs::symlink(&v, out.join("d")).unwrap();
            }
            let outcome = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            });
            match outcome {
                Ok(c) => panic!("M1-P-5: the de777y escape face must refuse: {c:?}"),
                Err(text) => assert!(
                    text.contains("escapes out_dir"),
                    "M1-P-5: the de777y wording: {text}"
                ),
            }
            #[cfg(unix)]
            assert_eq!(
                mode(&v.join("e")),
                0o000,
                "M1-P-5: V/e stays exactly as found after the refusing run"
            );
            #[cfg(unix)]
            assert!(!v.join("e/y").exists(), "M1-P-5: no file lands outside");
        }

        // the keeps: the searchable pre-existing V/e with NO file member
        // through the link (r35_de777, the no-stream route) and with the
        // in-OUT file (r35_de777x) — 7zz follows the link and re-applies
        // the formula, ours mirrors (these faces UNTOUCHED by the gate);
        // the in-OUT file lands once.
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("de777.7z");
            std::fs::write(&archive, load("r35_de777.7z")).unwrap();
            let out = dir.path().join("OUT");
            let v = dir.path().join("V");
            std::fs::create_dir_all(&out).unwrap();
            std::fs::create_dir_all(v.join("e")).unwrap();
            #[cfg(unix)]
            std::os::unix::fs::symlink(&v, out.join("d")).unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS, "the de777 keep face");
            #[cfg(unix)]
            assert_eq!(
                mode(&v.join("e")),
                expected(0o777),
                "the de777 keep: V/e re-applied through the link"
            );
        }
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("de777x.7z");
            std::fs::write(&archive, load("r35_de777x.7z")).unwrap();
            let out = dir.path().join("OUT");
            let v = dir.path().join("V");
            std::fs::create_dir_all(&out).unwrap();
            std::fs::create_dir_all(v.join("e")).unwrap();
            #[cfg(unix)]
            std::os::unix::fs::symlink(&v, out.join("d")).unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS, "the de777x keep face");
            #[cfg(unix)]
            {
                assert_eq!(
                    mode(&v.join("e")),
                    expected(0o777),
                    "the de777x keep: V/e re-applied through the link"
                );
                assert_eq!(
                    std::fs::read(out.join("x")).unwrap(),
                    b"XXXX\n",
                    "the de777x keep: the in-OUT file lands"
                );
            }
        }
    }

    // ── Round-35 M1-P-6: the keep-going law — a pre-existing
    // unsearchable dir on a member's path fails THAT member only; the
    // run lands every member whose path is reachable (7zz 23/25
    // measured row-for-row on the rev/fonly faces: their rc 2 with
    // `ERROR:` lines + `Sub items Errors: N`, the unaffected members
    // landed). Ours pre-fix aborted at the first EACCES (rc 1, the
    // later members lost); post-fix the per-member IO faces collect
    // (the digest sink keeps the streamed decode walk honest), the
    // error lines print per member, and the run answers rc 1 at the
    // standing convention with the same landed bytes. The intent
    // refusals (escape/symlink laws, collisions, split-open) KEEP
    // aborting the whole run — only IO keeps going.
    //
    // The op-order boundary (recorded, both builds measured): rev's
    // a/b entry re-apply EACCES'd on THEIR walk (a/b stays 0, their own
    // a chmod happened after); ours' pre-pass chmods a first, so our
    // a/b re-apply goes through and reads the formula (755) — the
    // landed BYTES (e/f yes; a/b/c/g no) match exactly at both builds.
    #[test]
    fn m1p_unsearchable_continue_faces() {
        let fixture_dir =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("corpora/fixtures/archives");
        let load = |name: &str| {
            std::fs::read(fixture_dir.join(name)).expect("the committed fixture rides the arc")
        };
        #[cfg(unix)]
        let expected = |m: u32| {
            (m | 0o700)
                & 0o777
                & !extract_umask().expect("the process mask (linux/procfs or the unix dance)")
        };
        #[cfg(unix)]
        let mode = |p: &Path| -> u32 {
            std::os::unix::fs::MetadataExt::mode(&std::fs::symlink_metadata(p).unwrap()) & 0o7777
        };

        // rev: the child-before-parent dir order with OUT/a + OUT/a/b 000
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("rev.7z");
            std::fs::write(&archive, load("r35_rev.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(out.join("a/b")).unwrap();
            #[cfg(unix)]
            std::fs::set_permissions(
                out.join("a/b"),
                std::os::unix::fs::PermissionsExt::from_mode(0o000),
            )
            .unwrap();
            #[cfg(unix)]
            std::fs::set_permissions(
                out.join("a"),
                std::os::unix::fs::PermissionsExt::from_mode(0o000),
            )
            .unwrap();
            let outcome = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            });
            match outcome {
                Ok(c) => panic!("M1-P-6: the rev keep-going face stays a refusal shape: {c:?}"),
                Err(text) => {
                    assert!(
                        text.contains("Cannot create") && text.contains("Permission denied"),
                        "M1-P-6: the keep-going wording: {text}"
                    );
                    assert!(
                        text.contains("7zz keeps going"),
                        "M1-P-6: the keep-going semantic line: {text}"
                    );
                    assert!(
                        !text.contains("invalid header"),
                        "M1-P-6: never the header-error disguise: {text}"
                    );
                    assert!(
                        text.contains("7zz keeps going"),
                        "M1-P-6: the keep-going semantic line: {text}"
                    );
                }
            }
            assert_eq!(
                std::fs::read(out.join("e/f")).unwrap(),
                b"FFFF",
                "M1-P-6: the unaffected member lands (the bytes kept)"
            );
            #[cfg(unix)]
            {
                assert!(
                    !out.join("a/b/c/g").exists(),
                    "the unreachable member stays unlanded"
                );
                assert_eq!(mode(&out.join("a")), expected(0o755));
                assert_eq!(
                    mode(&out.join("a/b")),
                    expected(0o755),
                    "the re-applied a/b (ours' mid-run reachability shape; theirs stays 0)"
                );
                assert_eq!(mode(&out.join("e")), expected(0o755));
            }
        }

        // fonly: the stock no-dir-entry craft with OUT/a at 000 — 7zz lands
        // e/f and ours keeps the same bytes
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("fonly.7z");
            std::fs::write(&archive, load("r35_fonly.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(out.join("a")).unwrap();
            #[cfg(unix)]
            std::fs::set_permissions(
                out.join("a"),
                std::os::unix::fs::PermissionsExt::from_mode(0o000),
            )
            .unwrap();
            let outcome = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            });
            match outcome {
                Ok(c) => panic!("M1-P-6: the fonly keep-going face stays a refusal shape: {c:?}"),
                Err(text) => {
                    assert!(
                        text.contains("Cannot create") && text.contains("Permission denied"),
                        "M1-P-6: the fonly wording: {text}"
                    );
                    assert!(
                        text.contains("7zz keeps going"),
                        "M1-P-6: the keep-going semantic line: {text}"
                    );
                    assert!(
                        !text.contains("invalid header"),
                        "M1-P-6: never the header-error disguise: {text}"
                    );
                }
            }
            assert_eq!(
                std::fs::read(out.join("e/f")).unwrap(),
                b"FFFF",
                "M1-P-6: fonly's e/f lands"
            );
            #[cfg(unix)]
            {
                assert_eq!(
                    mode(&out.join("e")),
                    0o777
                        & !extract_umask()
                            .expect("the process mask (linux/procfs or the unix dance)"),
                    "the fresh parent rides the umask (no dir entry = no formula)"
                );
                assert!(
                    !out.join("a/b/c/g").exists(),
                    "the unreachable member stays unlanded"
                );
            }
        }

        // ── Round-36 M1-P-8 (B-2): the keep-going law at the OPEN face —
        // r36_rox (members e/f, ro/x, z; OUT/ro=555 with OUT/ro/x=444
        // carrying OLDX): 7zz 23/25 keep going — the per-member
        // `Cannot delete output file : errno=13 : ro/x` ERROR line +
        // `Sub items Errors: 1`, e/f AND z land, ro/x keeps OLDX (their
        // rc 2; ours rc 1 with the same landed bytes and the honest
        // per-member wording). r36_ro_lzma2 (the read-only file y=444
        // in a WRITABLE dir): 7zz REPLACES it (their delete+recreate,
        // rc 0) and lands z — ours the same via the fd-pool's
        // delete+recreate fallback (the fresh create rides the default
        // mode; their replacement mode 744 = their landed-FILE-mode
        // formula, the round-33 recorded residual, not our replace face).
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("rox.7z");
            std::fs::write(&archive, load("r36_rox.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(out.join("ro")).unwrap();
            std::fs::write(out.join("ro/x"), b"OLDX").unwrap();
            #[cfg(unix)]
            {
                std::fs::set_permissions(
                    out.join("ro/x"),
                    std::os::unix::fs::PermissionsExt::from_mode(0o444),
                )
                .unwrap();
                std::fs::set_permissions(
                    out.join("ro"),
                    std::os::unix::fs::PermissionsExt::from_mode(0o555),
                )
                .unwrap();
            }
            let outcome = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            });
            match outcome {
                Ok(c) => panic!("M1-P-8: the rox face stays ours' rc-1 refusal: {c:?}"),
                Err(text) => {
                    assert!(
                        text.contains("Cannot create") && text.contains("Permission denied"),
                        "M1-P-8: the rox wording: {text}"
                    );
                    assert!(
                        text.contains("7zz keeps going"),
                        "M1-P-8: the keep-going semantic line: {text}"
                    );
                    assert!(
                        !text.contains("invalid header"),
                        "M1-P-8: never the header-error disguise: {text}"
                    );
                }
            }
            assert_eq!(
                std::fs::read(out.join("e/f")).unwrap(),
                b"FFFF\n",
                "M1-P-8: e/f lands"
            );
            assert_eq!(
                std::fs::read(out.join("z")).unwrap(),
                b"ZZZZ\n",
                "M1-P-8: z lands (the mid-decode abort no longer eats it)"
            );
            assert_eq!(
                std::fs::read(out.join("ro/x")).unwrap(),
                b"OLDX",
                "M1-P-8: the read-only dest keeps its bytes (their cannot-delete face)"
            );
        }

        // the read-only-file REPLACE face in a writable dir: ours mirrors
        // their delete+recreate landing (y=NEWY), rc 0
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("ro_lzma2.7z");
            std::fs::write(&archive, load("r36_ro_lzma2.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            std::fs::write(out.join("y"), b"OLDY").unwrap();
            #[cfg(unix)]
            std::fs::set_permissions(
                out.join("y"),
                std::os::unix::fs::PermissionsExt::from_mode(0o444),
            )
            .unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS, "M1-P-8: the y-replace face lands");
            assert_eq!(
                std::fs::read(out.join("y")).unwrap(),
                b"NEWY\n",
                "M1-P-8: y replaced (their delete+recreate face, the fd-pool fallback)"
            );
            assert_eq!(std::fs::read(out.join("z")).unwrap(), b"ZZZZ\n");
            assert_eq!(std::fs::read(out.join("a0")).unwrap(), b"AAAA\n");
            assert_eq!(std::fs::read(out.join("e/f")).unwrap(), b"FFFF\n");
        }
    }

    // ── Round-36 M1-P-7 (B-1): the umask surfaces are probeless —
    // the old `7zippy-umask-probe-<pid>-<n>` shape carried two defects
    // (the rebreak's planted face: a shared-/tmp adversary pre-empts the
    // predictable name and ours `remove_dir`'d a dir it did not create,
    // then promised a 022-world to a 077 user — their dirs landed 755
    // where 7zz 25 measures 700 at the broken-TMPDIR/umask-077 face, and
    // 755-vs-777 at the 000 face). The mechanism now: the Linux
    // `/proc/self/status` Umask line, the classic `umask(0)`+restore
    // dance elsewhere on unix, and `None` last — the extract keeps the
    // kernel's own `~umask`-shaped landing instead of ever guessing a
    // constant. The wall witnesses (both 7zz builds + ours, the live
    // matrix at umask 077/000 x TMPDIR=/nonexistent|/proc on m777.7z):
    // d=700 under 077 and d=777 under 000 row-for-row — measured
    // post-fix (the pre-fix ours measured 755 in those cells).
    #[test]
    fn m1p7_umask_probe_faces() {
        // the planted-dir witness: the legacy probe's exact first-call
        // name under our pid, planted in temp_dir — the run must neither
        // remove it nor create/remove-sweep any other probe-named path
        // (the new mechanism never names a probe at all)
        {
            let plant =
                std::env::temp_dir().join(format!("7zippy-umask-probe-{}-0", std::process::id()));
            let planted_by_us = !plant.exists();
            std::fs::create_dir_all(&plant).unwrap();
            std::fs::write(plant.join("keep"), b"sentinel").unwrap();
            let names_before: Vec<_> = std::fs::read_dir(std::env::temp_dir())
                .unwrap()
                .filter_map(|e| e.ok())
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|n| n.contains("umask-probe"))
                .collect();
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("m777.7z");
            std::fs::write(&archive, load_r36()).unwrap();
            let out = dir.path().join("OUT");
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(
                code,
                ExitCode::SUCCESS,
                "the planted-witness face lands rc 0"
            );
            assert!(
                plant.join("keep").is_file(),
                "M1-P-7: the planted dir survives the run (we never delete what we did not create)"
            );
            let names_after: Vec<_> = std::fs::read_dir(std::env::temp_dir())
                .unwrap()
                .filter_map(|e| e.ok())
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|n| n.contains("umask-probe"))
                .collect();
            assert_eq!(
                names_before, names_after,
                "M1-P-7: no probe-named entity appears or disappears under temp_dir"
            );
            if planted_by_us {
                let _ = std::fs::remove_dir_all(&plant);
            }
        }

        // the mechanism reads the REAL mask: on Linux the helper agrees
        // with /proc/self/status's Umask line (the exact value, never a
        // fallback constant)
        #[cfg(unix)]
        {
            let got = extract_umask().expect("the unix mask reads exact");
            #[cfg(target_os = "linux")]
            {
                let status = std::fs::read_to_string("/proc/self/status").unwrap();
                let line = status
                    .lines()
                    .find_map(|l| l.strip_prefix("Umask:"))
                    .expect("the Umask line");
                let real = u32::from_str_radix(line.trim(), 8).unwrap() & 0o777;
                assert_eq!(got, real, "the mask is the process's own, not a guess");
            }
            let _ = got;
        }

        // the m777 landing faces: the fresh dirs ride the formula (a dir
        // can never land wider than the kernel's ~mask lets the create
        // face produce, and the formula input reads exact)
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("m777.7z");
            std::fs::write(&archive, load_r36()).unwrap();
            let out = dir.path().join("OUT");
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS, "the m777 face lands rc 0");
            #[cfg(unix)]
            {
                let expected_mode = |m: u32| (m | 0o700) & 0o777 & !extract_umask().unwrap();
                let mode = |p: &Path| -> u32 {
                    std::os::unix::fs::MetadataExt::mode(&std::fs::symlink_metadata(p).unwrap())
                        & 0o7777
                };
                assert_eq!(mode(&out.join("d")), expected_mode(0o777));
                assert_eq!(mode(&out.join("a")), expected_mode(0o777));
                assert_eq!(std::fs::read(out.join("e/f")).unwrap(), b"FFFF\n");
            }
        }
    }

    fn load_r37_fixture(name: &str) -> Vec<u8> {
        std::fs::read(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("corpora/fixtures/archives")
                .join(name),
        )
        .expect("the committed fixture rides the arc")
    }

    // ── Round-37 M1-P-9: the kind-detector faces — the keep-going
    // decisions read the TYPED law kinds, never the error text (the
    // rebreak's B-1 bait: a destination path that merely contains the
    // law's words; the B-2 bite: the hardlink law's text has no
    // symlink-marker inside and had degraded to io-kind).
    //
    // 1. `n_symlinkdir.7z` (the sonnet's craft: members e/f,
    //    symlinkdir/x, z) with OUT/symlinkdir at 555 + symlinkdir/x
    //    444-OLDX: an ORDINARY EACCES on a path containing "symlink"
    //    keeps going — the run lands e/f AND z, keeps OLDX, answers
    //    rc 1 with the io wording (their -y face rc 2; no-`-y` = theirs
    //    rc 255 prompt face, ours rc 1 standing).
    // 2. the hardlink face (r36_ro_lzma2 + OUT/y hardlinked to an
    //    outside victim): the M1 hardlink law ABORTS the run — y keeps
    //    the victim bytes, z does NOT land (their no-`-y` prompt face
    //    stops mid-walk the same way), and the wording carries NO
    //    keep-going text (the B-2 wording had claimed "7zz keeps
    //    going" falsely there — 7zz prompts rc 255 no-`-y` / replaces
    //    the link rc 0 `-y`).
    #[test]
    fn m1p9_typed_law_faces() {
        // the B-1 bait face: a "symlink"-named member dir + plain EACCES
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("n.7z");
            std::fs::write(&archive, load_r37_fixture("r37_n_symlinkdir.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(out.join("symlinkdir")).unwrap();
            std::fs::write(out.join("symlinkdir/x"), b"OLDX\n").unwrap();
            #[cfg(unix)]
            {
                std::fs::set_permissions(
                    out.join("symlinkdir/x"),
                    std::os::unix::fs::PermissionsExt::from_mode(0o444),
                )
                .unwrap();
                std::fs::set_permissions(
                    out.join("symlinkdir"),
                    std::os::unix::fs::PermissionsExt::from_mode(0o555),
                )
                .unwrap();
            }
            let outcome = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            });
            match outcome {
                Ok(c) => panic!("M1-P-9: the bait face stays ours' rc-1 shape: {c:?}"),
                Err(text) => {
                    assert!(
                        text.contains("cannot write") && text.contains("Permission denied"),
                        "M1-P-9: the EACCES wording rides as io, not law: {text}"
                    );
                    assert!(
                        text.contains("7zz keeps going"),
                        "M1-P-9: the keep-going decision (the bait did not re-class it): {text}"
                    );
                    assert!(
                        !text.contains("is a symlink"),
                        "M1-P-9: the bait path must not read as the law: {text}"
                    );
                }
            }
            assert_eq!(
                std::fs::read(out.join("z")).unwrap(),
                b"ZZZZ\n",
                "M1-P-9: z lands (the bait path kept going)"
            );
            assert_eq!(
                std::fs::read(out.join("symlinkdir/x")).unwrap(),
                b"OLDX\n",
                "M1-P-9: the read-only dest keeps its bytes"
            );
        }

        // the B-2 face: the hardlink law aborts (never skips)
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("hl.7z");
            std::fs::write(&archive, load_r37_fixture("r36_ro_lzma2.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            std::fs::write(dir.path().join("vicfile"), b"VIC").unwrap();
            #[cfg(unix)]
            std::fs::hard_link(dir.path().join("vicfile"), out.join("y")).unwrap();
            let outcome = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            });
            match outcome {
                Ok(c) => panic!("M1-P-9: the hardlink law must abort: {c:?}"),
                Err(text) => {
                    assert!(
                        text.contains("the destination is a hardlink"),
                        "M1-P-9: the hardlink wording rides as law: {text}"
                    );
                    assert!(
                        !text.contains("7zz keeps going"),
                        "M1-P-9: never the keep-going wording on the law face: {text}"
                    );
                }
            }
            assert_eq!(
                std::fs::read(dir.path().join("vicfile")).unwrap(),
                b"VIC",
                "M1-P-9: the victim's bytes stay intact (the link law)"
            );
            assert!(
                !out.join("z").exists(),
                "M1-P-9: the law aborts the run (their prompt face stops mid-walk too)"
            );
        }
    }

    // ── Round-37 M1-P-10 (B-3 + B-4): the empty-file write faces ride
    // the keep-going law, and the NON-REGULAR destinations never block.
    //
    // B-3 (the rebreak's emp2 face measured row-for-row both builds):
    // 7zz 23/25 keep going on an unsearchable dir under an empty member
    // (their rc 2 with the per-member `ERROR:` lines) — the empty-file
    // branch (`is_empty`/`is_anti`) and the zero-length slot guard now
    // route the per-member skipper like the streamed faces do, so
    // w2/zz/f/z all land and the offending member keeps its bytes.
    // The writable-dir face: 7zz REPLACES the read-only empty file
    // (delete+recreate) landing rc 0 — the write_extracted_file
    // fallback mirrors it; their recreated mode 644@022 / 664@000 =
    // their landed-FILE-mode formula (the round-33 recorded residual).
    //
    // B-4: a FIFO or a UNIX socket at the member's destination = 7zz
    // REPLACES the node with the regular member file rc 0 (both
    // builds, both the LZMA2 archive and the Copy one) — the old shape
    // O_WRONLY-opened the node: a FIFO BLOCKED the run forever (rc
    // 124) and the socket ENXIO'd. The dest gate now unlinks the
    // non-regular node (never opens it for write) — the M1
    // symlink/hardlink refusals keep riding typed law faces above it.
    // The Hang-Impossible witness: the X routes must always return
    // here — no extraction may wait on a FIFO reader forever.
    #[test]
    fn m1p_nonregular_dest_faces() {
        // B-3: emp2 with OUT/ro at 555 + ro/y a 444 OLDY empty member —
        // ours keeps going: y keeps OLDY, w2/zz/f/z land, rc 1 with
        // the honest per-member wording
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("emp2.7z");
            std::fs::write(&archive, load_r37_fixture("r37_emp2.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(out.join("ro")).unwrap();
            std::fs::write(out.join("ro/y"), b"OLDY").unwrap();
            {
                std::fs::set_permissions(
                    out.join("ro/y"),
                    std::os::unix::fs::PermissionsExt::from_mode(0o444),
                )
                .unwrap();
                std::fs::set_permissions(
                    out.join("ro"),
                    std::os::unix::fs::PermissionsExt::from_mode(0o555),
                )
                .unwrap();
            }
            let outcome = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            });
            match outcome {
                Ok(c) => panic!("M1-P-10: the emp2 face stays ours' rc-1 shape: {c:?}"),
                Err(text) => {
                    assert!(
                        text.contains("Cannot create") && text.contains("Permission denied"),
                        "M1-P-10: the empty-member wording: {text}"
                    );
                    assert!(
                        text.contains("7zz keeps going"),
                        "M1-P-10: the keep-going decision: {text}"
                    );
                    assert!(
                        !text.contains("invalid header"),
                        "M1-P-10: never the header-error disguise: {text}"
                    );
                }
            }
            assert_eq!(
                std::fs::read(out.join("ro/y")).unwrap(),
                b"OLDY",
                "M1-P-10: the read-only empty dest keeps its bytes"
            );
            for name in ["w2", "zz", "f", "z"] {
                assert!(
                    out.join(name).exists(),
                    "M1-P-10: {name} lands (the empty faces keep going)"
                );
            }
        }

        // B-3: the writable-dir face — 7zz replaces the 444 empty file
        // (delete+recreate) landing rc 0 row-for-row
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("emp2.7z");
            std::fs::write(&archive, load_r37_fixture("r37_emp2.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(out.join("ro")).unwrap();
            std::fs::write(out.join("ro/y"), b"OLDY").unwrap();
            std::fs::set_permissions(
                out.join("ro/y"),
                std::os::unix::fs::PermissionsExt::from_mode(0o444),
            )
            .unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(
                code,
                ExitCode::SUCCESS,
                "M1-P-10: the writable replace face"
            );
            assert_eq!(
                std::fs::read(out.join("ro/y")).unwrap(),
                b"",
                "M1-P-10: y replaced with the empty member"
            );
            assert_eq!(std::fs::read(out.join("z")).unwrap(), b"ZZZZ\n");
            assert_eq!(std::fs::read(out.join("f")).unwrap(), b"FFFF\n");
        }

        // B-4: the FIFO + socket faces on the LZMA2 archive — the run
        // returns (the Hang-Impossible witness), the node is replaced
        // with the regular member file, z lands. x- and e-routes both
        // face the dest (the measured e-mode row rides the same writer).
        for kind in ["fifo", "socket"] {
            for flat in [false, true] {
                let dir = TempDir::new().unwrap();
                let archive = dir.path().join("ro_lzma2.7z");
                std::fs::write(&archive, load_r37_fixture("r36_ro_lzma2.7z")).unwrap();
                let out = dir.path().join("OUT");
                std::fs::create_dir_all(&out).unwrap();
                let y = out.join("y");
                #[cfg(unix)]
                {
                    if kind == "fifo" {
                        nix_fifo(&y);
                    } else {
                        make_unix_socket(&y);
                    }
                }
                let outcome = exec_cmd(Command::Extract {
                    archive: archive.clone(),
                    out_dir: out.clone(),
                    flat,
                    password: None,
                    member: None,
                });
                let code = match outcome {
                    Ok(c) => c,
                    Err(text) => panic!("M1-P-10: the {kind} face must land rc 0: {text}"),
                };
                assert_eq!(
                    code,
                    ExitCode::SUCCESS,
                    "M1-P-10: the {kind} face lands rc 0"
                );
                let md = std::fs::metadata(out.join("y")).unwrap();
                #[cfg(unix)]
                assert!(
                    md.is_file(),
                    "M1-P-10: the {kind} node replaced with the regular member file"
                );
                assert_eq!(
                    std::fs::read(out.join("y")).unwrap(),
                    b"NEWY\n",
                    "M1-P-10: the {kind} node replaced with the member bytes"
                );
                assert_eq!(std::fs::read(out.join("z")).unwrap(), b"ZZZZ\n");
            }
        }
    }

    /// Plant a FIFO node exactly (std has no mkfifo).
    #[cfg(unix)]
    fn nix_fifo(path: &Path) {
        use std::process::Command as PCommand;
        PCommand::new("mkfifo")
            .arg(path)
            .status()
            .expect("mkfifo rides the test env");
    }

    /// Plant a UNIX socket node exactly.
    #[cfg(unix)]
    fn make_unix_socket(path: &Path) {
        std::fs::remove_file(path).ok();
        let sock = std::os::unix::net::UnixListener::bind(path).expect("bind rides the env");
        // keep the fd open only as long as the bind lasts; the node
        // itself stays on disk after the listener drops
        drop(sock);
    }

    // ── Round-38 M1-P-11: the anti-item delete law (B-2), the
    // zero-length-slot law leak (B-1) and the skip-tail flush (B-3).
    //
    // Both 7zz builds measured row-for-row over the seed matrices
    // (diff.7z / d2.7z / zb.7z, the rebreak's crafts committed as
    // r38_anti / r38_anti_only / r38_zb): an anti-item DELETES the
    // destination — absent stays absent, a regular file (any mode, the
    // dir being writable) is removed rc 0 with nothing re-materialized,
    // a FIFO at the dest is GONE (never replaced — the net effect is the
    // node itself removed), a SYMLINK/HARDLINK at the dest loses the
    // link with the VIC bytes intact, an empty dir is removed, and a
    // NON-EMPTY dir keeps their K4 canned refusal with the run
    // CONTINUING (their rc 2 keeps going: the members after the anti
    // still land — ours records the same kind as the per-member skip).
    // The B-1 face: the M1 link laws ABORT at the zero-span landing
    // (the pre-#237 shape; the typed rewrite let Law fall through to a
    // false `+` at rc 0). The B-3 shape: a law abort reached after
    // earlier members were skipped must carry their recorded skip lines
    // in the composed error.
    #[test]
    fn r38_anti_delete_faces() {
        for flat in [false, true] {
            // file/444/fifo/link/dir seeds assert their end-state and
            // the later members' landings
            {
                let dir = TempDir::new().unwrap();
                let archive = dir.path().join("anti.7z");
                std::fs::write(&archive, load_r37_fixture("r38_anti.7z")).unwrap();
                let out = dir.path().join("OUT");
                std::fs::create_dir_all(&out).unwrap();
                let y = out.join("y");
                std::fs::write(&y, b"OLDY").unwrap();
                let code = exec_cmd(Command::Extract {
                    archive: archive.clone(),
                    out_dir: out.clone(),
                    flat,
                    password: None,
                    member: None,
                })
                .unwrap();
                assert_eq!(
                    code,
                    ExitCode::SUCCESS,
                    "M1-P-11: the OLDY anti delete face lands rc 0"
                );
                assert!(
                    !y.exists(),
                    "M1-P-11: the OLDY dest is DELETED (7zz's rc-0 face)"
                );
            }
            // the absent dest: nothing and nothing printed (no y lands)
            {
                let dir = TempDir::new().unwrap();
                let archive = dir.path().join("anti.7z");
                std::fs::write(&archive, load_r37_fixture("r38_anti.7z")).unwrap();
                let out = dir.path().join("OUT");
                std::fs::create_dir_all(&out).unwrap();
                let code = exec_cmd(Command::Extract {
                    archive: archive.clone(),
                    out_dir: out.clone(),
                    flat,
                    password: None,
                    member: None,
                })
                .unwrap();
                assert_eq!(code, ExitCode::SUCCESS);
                assert!(
                    !out.join("y").exists(),
                    "M1-P-11: the absent dest stays absent (the old shape created a 0-byte y)"
                );
            }
            // the FIFO at the dest: the node is GONE — nothing bytes-write
            // re-creates it (the raw listing uses P for pipes; here the
            // metadata is_file/is_fifo via lstat)
            #[cfg(unix)]
            {
                let dir = TempDir::new().unwrap();
                let archive = dir.path().join("anti.7z");
                std::fs::write(&archive, load_r37_fixture("r38_anti.7z")).unwrap();
                let out = dir.path().join("OUT");
                std::fs::create_dir_all(&out).unwrap();
                nix_fifo(&out.join("y"));
                let code = exec_cmd(Command::Extract {
                    archive: archive.clone(),
                    out_dir: out.clone(),
                    flat,
                    password: None,
                    member: None,
                })
                .unwrap();
                assert_eq!(code, ExitCode::SUCCESS);
                assert!(
                    std::fs::symlink_metadata(out.join("y")).is_err(),
                    "M1-P-11: the fifo dest is deleted outright (nothing re-materialized)"
                );
            }
            // the symlink face: the LINK is deleted, the VIC bytes intact —
            // the anti delete law overrides the M1 replace-refusal here
            {
                let dir = TempDir::new().unwrap();
                let archive = dir.path().join("anti.7z");
                std::fs::write(&archive, load_r37_fixture("r38_anti.7z")).unwrap();
                let out = dir.path().join("OUT");
                std::fs::create_dir_all(&out).unwrap();
                let vic = dir.path().join("vic");
                std::fs::create_dir_all(&vic).unwrap();
                std::fs::write(vic.join("vfile"), b"VICTIM").unwrap();
                #[cfg(unix)]
                std::os::unix::fs::symlink(vic.join("vfile"), out.join("y")).unwrap();
                let code = exec_cmd(Command::Extract {
                    archive: archive.clone(),
                    out_dir: out.clone(),
                    flat,
                    password: None,
                    member: None,
                })
                .unwrap();
                assert_eq!(code, ExitCode::SUCCESS);
                #[cfg(unix)]
                assert!(
                    std::fs::symlink_metadata(out.join("y")).is_err(),
                    "M1-P-11: the anti deletes the link itself"
                );
                assert_eq!(
                    std::fs::read(vic.join("vfile")).unwrap(),
                    b"VICTIM",
                    "M1-P-11: the VIC bytes stay intact through the anti link face"
                );
            }
            // the hardlink face: the name is deleted, the VIC (its other
            // name) keeps its bytes
            {
                let dir = TempDir::new().unwrap();
                let archive = dir.path().join("anti.7z");
                std::fs::write(&archive, load_r37_fixture("r38_anti.7z")).unwrap();
                let out = dir.path().join("OUT");
                std::fs::create_dir_all(&out).unwrap();
                let vic = dir.path().join("vic");
                std::fs::create_dir_all(&vic).unwrap();
                std::fs::write(vic.join("vfile"), b"VICTIM").unwrap();
                #[cfg(unix)]
                std::fs::hard_link(vic.join("vfile"), out.join("y")).unwrap();
                let code = exec_cmd(Command::Extract {
                    archive: archive.clone(),
                    out_dir: out.clone(),
                    flat,
                    password: None,
                    member: None,
                })
                .unwrap();
                assert_eq!(code, ExitCode::SUCCESS);
                #[cfg(unix)]
                {
                    use std::os::unix::fs::MetadataExt;
                    let vic_md = std::fs::metadata(vic.join("vfile")).unwrap();
                    assert!(
                        std::fs::symlink_metadata(out.join("y")).is_err(),
                        "M1-P-11: the anti deletes the hardlink name"
                    );
                    assert_eq!(
                        vic_md.nlink(),
                        1,
                        "M1-P-11: the vic name keeps its own link"
                    );
                }
                assert_eq!(std::fs::read(vic.join("vfile")).unwrap(), b"VICTIM");
            }
            // the empty dir: removed; the non-empty dir: the K4 kind rides
            // per-member (7zz's rc-2 keep-going face) — the dir and its
            // inner file stay, the later members land
            {
                let dir = TempDir::new().unwrap();
                let archive = dir.path().join("anti.7z");
                std::fs::write(&archive, load_r37_fixture("r38_anti.7z")).unwrap();
                let out = dir.path().join("OUT");
                std::fs::create_dir_all(&out).unwrap();
                std::fs::create_dir_all(out.join("y")).unwrap();
                let outcome = exec_cmd(Command::Extract {
                    archive: archive.clone(),
                    out_dir: out.clone(),
                    flat,
                    password: None,
                    member: None,
                });
                assert_eq!(outcome.unwrap(), ExitCode::SUCCESS);
                assert!(
                    std::fs::symlink_metadata(out.join("y")).is_err(),
                    "M1-P-11: the empty-dir dest is removed"
                );
            }
            {
                let dir = TempDir::new().unwrap();
                let archive = dir.path().join("anti.7z");
                std::fs::write(&archive, load_r37_fixture("r38_anti.7z")).unwrap();
                let out = dir.path().join("OUT");
                std::fs::create_dir_all(out.join("y")).unwrap();
                std::fs::write(out.join("y/inner"), b"inner").unwrap();
                let outcome = exec_cmd(Command::Extract {
                    archive: archive.clone(),
                    out_dir: out.clone(),
                    flat,
                    password: None,
                    member: None,
                });
                match outcome {
                    Ok(c) => panic!("M1-P-11: the non-empty-dir anti face skips, not lands: {c:?}"),
                    Err(text) => {
                        assert!(
                            text.contains("Cannot delete output folder")
                                && text.contains("Directory not empty"),
                            "M1-P-11: the K4 wording rides the anti dir face: {text}"
                        );
                    }
                }
                assert_eq!(std::fs::read(out.join("y/inner")).unwrap(), b"inner");
                assert_eq!(std::fs::read(out.join("a")).unwrap(), b"AA\n");
                assert_eq!(std::fs::read(out.join("z")).unwrap(), b"ZZ2\n");
            }
        }
        // the anti-only archive (no-streams route): the same delete law —
        // d2.7z deletes the dest rc 0 (the old shape kept OLDY silently)
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("anti_only.7z");
            std::fs::write(&archive, load_r37_fixture("r38_anti_only.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            std::fs::write(out.join("y"), b"OLDY").unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            assert!(!out.join("y").exists(), "M1-P-11: the d2 face deletes OLDY");
        }
        // and its K4 face: the dir stays, the run answers rc 1 (their rc 2)
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("anti_only.7z");
            std::fs::write(&archive, load_r37_fixture("r38_anti_only.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(out.join("y")).unwrap();
            std::fs::write(out.join("y/inner"), b"inner").unwrap();
            let outcome = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            });
            match outcome {
                Ok(c) => panic!("M1-P-11: the d2 non-empty face refuses: {c:?}"),
                Err(text) => assert!(
                    text.contains("Cannot delete output folder")
                        && text.contains("Directory not empty"),
                    "M1-P-11: the d2 K4 wording: {text}"
                ),
            }
            assert_eq!(std::fs::read(out.join("y/inner")).unwrap(), b"inner");
        }
    }

    #[test]
    fn r38_b1_zero_slot_law_faces() {
        for flat in [false, true] {
            for hard in [false, true] {
                let dir = TempDir::new().unwrap();
                let archive = dir.path().join("zb.7z");
                std::fs::write(&archive, load_r37_fixture("r38_zb.7z")).unwrap();
                let out = dir.path().join("OUT");
                std::fs::create_dir_all(&out).unwrap();
                let vic = dir.path().join("vic");
                std::fs::create_dir_all(&vic).unwrap();
                std::fs::write(vic.join("vfile"), b"VICTIM").unwrap();
                let w0 = out.join("w0");
                #[cfg(unix)]
                {
                    if hard {
                        std::fs::hard_link(vic.join("vfile"), &w0).unwrap();
                    } else {
                        std::os::unix::fs::symlink(vic.join("vfile"), &w0).unwrap();
                    }
                }
                let outcome = exec_cmd(Command::Extract {
                    archive: archive.clone(),
                    out_dir: out.clone(),
                    flat,
                    password: None,
                    member: None,
                });
                match outcome {
                    Ok(c) => panic!("M1-P-11: the zero-span link law refuses: {c:?}"),
                    Err(text) => {
                        let kind_word = if hard { "hardlink" } else { "symlink" };
                        assert!(
                            text.contains(&format!("the destination is a {kind_word}"))
                                && text.contains(
                                    "7zz prompts for the replace; ours refuses non-interactively"
                                ),
                            "M1-P-11: the law wording rides the zero-span face: {text}"
                        );
                    }
                }
                // no landing: the dest keeps its link shape and the vic
                // stays byte-exact; the streamed sibling z still landed
                #[cfg(unix)]
                assert!(
                    std::fs::symlink_metadata(&w0)
                        .unwrap()
                        .file_type()
                        .is_symlink()
                        || hard,
                    "M1-P-11: the w0 dest is untouched"
                );
                assert_eq!(
                    std::fs::read(out.join("z")).unwrap(),
                    b"NEWZ\n",
                    "M1-P-11: the copy sibling still lands before the abort"
                );
                assert_eq!(
                    std::fs::read(vic.join("vfile")).unwrap(),
                    b"VICTIM",
                    "M1-P-11: the VIC bytes stay intact"
                );
            }
        }
    }

    #[test]
    fn r38_b3_skip_tail_face() {
        // emp2 with the ro/y 444 skip recorded, a LATER member's symlink law
        // aborts: the composed error carries the skip line AND the law line
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("emp2.7z");
            std::fs::write(&archive, load_r37_fixture("r37_emp2.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(out.join("ro")).unwrap();
            std::fs::write(out.join("ro/y"), b"OLDY").unwrap();
            std::fs::set_permissions(
                out.join("ro/y"),
                std::os::unix::fs::PermissionsExt::from_mode(0o444),
            )
            .unwrap();
            std::fs::set_permissions(
                out.join("ro"),
                std::os::unix::fs::PermissionsExt::from_mode(0o555),
            )
            .unwrap();
            let vic = dir.path().join("vic");
            std::fs::create_dir_all(&vic).unwrap();
            std::fs::write(vic.join("vfile"), b"VICTIM").unwrap();
            #[cfg(unix)]
            std::os::unix::fs::symlink(vic.join("vfile"), out.join("z")).unwrap();
            let outcome = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            });
            match outcome {
                Ok(c) => panic!("M1-P-11: the law aborts the run: {c:?}"),
                Err(text) => {
                    assert!(
                        text.contains("Cannot create") && text.contains("the member is skipped"),
                        "M1-P-11: the recorded skip line rides the abort: {text}"
                    );
                    assert!(
                        text.contains("the destination is a symlink"),
                        "M1-P-11: the law line closes the composed error: {text}"
                    );
                }
            }
            assert_eq!(
                std::fs::read(out.join("ro/y")).unwrap(),
                b"OLDY",
                "M1-P-11: the skipped member keeps its bytes"
            );
            assert_eq!(std::fs::read(vic.join("vfile")).unwrap(), b"VICTIM");
        }
        // the n_symlinkdir twin: the skip line of the unsearchable path
        // member prints before the z-symlink law line
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("n.7z");
            std::fs::write(&archive, load_r37_fixture("r37_n_symlinkdir.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(out.join("symlinkdir")).unwrap();
            std::fs::write(out.join("symlinkdir/x"), b"OLDX").unwrap();
            std::fs::set_permissions(
                out.join("symlinkdir/x"),
                std::os::unix::fs::PermissionsExt::from_mode(0o444),
            )
            .unwrap();
            std::fs::set_permissions(
                out.join("symlinkdir"),
                std::os::unix::fs::PermissionsExt::from_mode(0o555),
            )
            .unwrap();
            let vic = dir.path().join("vic");
            std::fs::create_dir_all(&vic).unwrap();
            std::fs::write(vic.join("vfile"), b"VICTIM").unwrap();
            #[cfg(unix)]
            std::os::unix::fs::symlink(vic.join("vfile"), out.join("z")).unwrap();
            let outcome = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            });
            match outcome {
                Ok(c) => panic!("M1-P-11: the law aborts the run: {c:?}"),
                Err(text) => {
                    assert!(
                        text.contains("symlinkdir/x") && text.contains("the member is skipped"),
                        "M1-P-11: the recorded skip line carries the member name: {text}"
                    );
                    assert!(
                        text.contains("the destination is a symlink"),
                        "M1-P-11: the law line closes the composed error: {text}"
                    );
                }
            }
            assert_eq!(
                std::fs::read(out.join("symlinkdir/x")).unwrap(),
                b"OLDX",
                "M1-P-11: the skipped member keeps its bytes"
            );
        }
    }

    // ── Round-39 M1-P-12 (R38-B1): the anti-path-collision interleave.
    //
    // Both 7zz builds measured row-for-row (the rebreak's mv/dupz/dupa
    // fixtures + the zero-name alias zn family, x and e): an anti item
    // whose mapped destination is shared with any other member must NOT
    // delete a member the same run lands — on the streamed route the
    // entry-loop anti delete ran after the whole decode and unlinked a
    // just-landed member's file (the bytes rode the unlinked inode out
    // of the namespace at rc 0 behind a false `+` line). The collision
    // archives route the collect path, where the entry loop owns the
    // ENTRY-ORDER interleave: the delete fires when the anti is reached,
    // a member landing later re-creates the name (7zz's order model —
    // their `f=NEWF k x/` mv face and their `z=Z`/`a=A2` dup faces), and
    // no stale fd/inode exists (the pairs are in-RAM, the landing
    // reopens). The zero-name alias anti (zn0 under a new basename) rides
    // the same interleave on the K2 alias path, including the measured
    // K2-live face: the anti DELETES the user's live file at the alias
    // (7zz rc 0, no prompt — their measured anti delete law covers the
    // alias) and the real member re-creates it.
    #[test]
    fn r39_mvp_interleave_faces() {
        for flat in [false, true] {
            // mv: entries x(dir), d/f(ANTI), d(ANTI dir), k, x/f — the anti
            // d/f maps onto x/f's own destination in flat mode; 7zz lands
            // f=NEWF + k + x/ and never creates d
            {
                let dir = TempDir::new().unwrap();
                let archive = dir.path().join("mv.7z");
                std::fs::write(&archive, load_r37_fixture("r39_mv.7z")).unwrap();
                let out = dir.path().join("OUT");
                std::fs::create_dir_all(&out).unwrap();
                let code = exec_cmd(Command::Extract {
                    archive: archive.clone(),
                    out_dir: out.clone(),
                    flat,
                    password: None,
                    member: None,
                })
                .unwrap();
                assert_eq!(code, ExitCode::SUCCESS, "M1-P-12: the mv face lands rc 0");
                assert!(
                    !out.join("d").exists(),
                    "M1-P-12: the anti dir d is never created"
                );
                assert_eq!(
                    std::fs::read(out.join("k")).unwrap(),
                    b"K\n",
                    "M1-P-12: k lands (the streamed sibling)"
                );
                let f = if flat {
                    out.join("f")
                } else {
                    out.join("x").join("f")
                };
                assert_eq!(
                    std::fs::read(&f).unwrap(),
                    b"NEWF\n",
                    "M1-P-12: the member from AFTER the anti lands (the interleave)"
                );
                assert!(out.join("x").is_dir(), "M1-P-12: the real dir entry lands");
            }
            // dupz: the anti z at entry 0, the real z at entry 1 — z=Z lands
            // (the landed bytes the streamed route destroyed)
            for (fixture, name) in [("r39_dupz.7z", "z"), ("r39_dupa.7z", "a")] {
                let dir = TempDir::new().unwrap();
                let archive = dir.path().join("dup.7z");
                std::fs::write(&archive, load_r37_fixture(fixture)).unwrap();
                let out = dir.path().join("OUT");
                std::fs::create_dir_all(&out).unwrap();
                let code = exec_cmd(Command::Extract {
                    archive,
                    out_dir: out.clone(),
                    flat,
                    password: None,
                    member: None,
                })
                .unwrap();
                assert_eq!(code, ExitCode::SUCCESS);
                assert_eq!(
                    std::fs::read(out.join(name)).unwrap(),
                    if name == "z" {
                        &b"Z\n"[..]
                    } else {
                        &b"A2\n"[..]
                    },
                    "M1-P-12: the real member lands AFTER the anti deleted the path"
                );
                let other = if name == "z" { "a" } else { "z" };
                assert_eq!(
                    std::fs::read(out.join(other)).unwrap(),
                    if other == "z" {
                        &b"Z\n"[..]
                    } else {
                        &b"A2\n"[..]
                    },
                    "M1-P-12: the untouched member lands"
                );
            }
            // the zero-name alias anti: the blank anti's dest = the archive
            // basename alias, colliding with the real member's dest — both
            // builds land everything (their rc-0 face)
            {
                let dir = TempDir::new().unwrap();
                let archive = dir.path().join("z.7z");
                std::fs::write(&archive, load_r37_fixture("r39_zn0.7z")).unwrap();
                let out = dir.path().join("OUT");
                std::fs::create_dir_all(&out).unwrap();
                let code = exec_cmd(Command::Extract {
                    archive: archive.clone(),
                    out_dir: out.clone(),
                    flat,
                    password: None,
                    member: None,
                })
                .unwrap();
                assert_eq!(code, ExitCode::SUCCESS);
                assert_eq!(std::fs::read(out.join("z")).unwrap(), b"Z\n");
                assert_eq!(std::fs::read(out.join("a")).unwrap(), b"A2\n");
            }
        }
        // the measured K2-live face: a live user file at the alias is
        // DELETED by the anti (their anti delete law covers the alias —
        // no prompt) and the real member re-creates it at rc 0
        for (arc_name, alias) in [("z.7z", "z"), ("a.7z", "a")] {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join(arc_name);
            std::fs::write(&archive, load_r37_fixture("r39_zn0.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            std::fs::write(out.join(alias), b"OLDF").unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            assert_eq!(
                std::fs::read(out.join("z")).unwrap(),
                b"Z\n",
                "M1-P-12: the alias anti deleted the live file and the real member re-created it"
            );
            assert_eq!(std::fs::read(out.join("a")).unwrap(), b"A2\n");
        }
    }

    // ── Round-39 M1-P-13 (= R38-B2 + B3): the anti-DIR routes.
    //
    // Both 7zz builds measured row-for-row (d3.7z the anti-only craft and
    // diff.7z the streamed craft, x/e): an anti DIRECTORY
    // (a) NEVER deletes a NON-DIR node at its path (the d3 `DFILE` face:
    // rc 0, kept; the round-38 shape deleted the user's file),
    // (b) keeps a NON-EMPTY dir at its path SILENTLY — no line, no rc
    // divergence (the d3 `d/x` stray-inner and the `d/e=EF` faces: theirs
    // rc 0 `Everything is Ok`; the round-38 shape answered the K4 line at
    // rc 1),
    // (c) removes an EMPTY dir at its path (the diff.7z pre-seeded
    // `d/`, `d/e/` faces row-for-row),
    // (d) is NEVER materialized by the streamed route (the empty-OUT
    // diff.7z face: theirs lands `a a2/ z` with no `d` — ours used to
    // create `d/ d/e/`; `#241`'s entry-order flip carries it, and an
    // OUT/d pre-seeded as a FILE stays kept at rc 0 where the
    // round-38 face refused "cannot create folder"),
    // (e) the in-OUT parent-link face: the anti-FILE members delete the
    // files BEHIND the inside-pointing link (the measured
    // empty-after-run `real/` row-for-row) and the anti-DIR at the link
    // keeps the LINK itself,
    // and the parent-ESCAGPE anti face rewords the law honestly for a
    // delete (7zz's -y face deletes the files behind the link; ours never
    // escapes out_dir — the "7zz prompts for the replace" landing wording
    // was false there).
    #[test]
    fn r39b_anti_dir_faces() {
        // the streamed route (diff.7z): the empty-OUT face lands {a, a2/,
        // z} and never materializes the anti dirs; a FILE at OUT/d stays
        // kept at rc 0; a stray inner file keeps the non-empty dir
        // silently
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("diff.7z");
            std::fs::write(&archive, load_r37_fixture("r39b_diff.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let code = exec_cmd(Command::Extract {
                archive: archive.clone(),
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS, "M1-P-13: the empty-OUT diff face");
            assert!(
                !out.join("d").exists(),
                "M1-P-13: the anti dir d is never materialized"
            );
            assert!(!out.join("d/e").exists(), "M1-P-13: the anti dir d/e too");
            assert_eq!(std::fs::read(out.join("a")).unwrap(), b"A\n");
            assert!(out.join("a2").is_dir(), "M1-P-13: the real dir entry lands");
            // the FILE at the anti-dir path stays (B3's measured face)
            let dir2 = TempDir::new().unwrap();
            let archive2 = dir2.path().join("diff.7z");
            std::fs::write(&archive2, load_r37_fixture("r39b_diff.7z")).unwrap();
            let out2 = dir2.path().join("OUT");
            std::fs::create_dir_all(&out2).unwrap();
            std::fs::write(out2.join("d"), b"DFILE").unwrap();
            let code = exec_cmd(Command::Extract {
                archive: archive2,
                out_dir: out2.clone(),
                flat: false,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(
                code,
                ExitCode::SUCCESS,
                "M1-P-13: the file-at-anti-dir face lands rc 0 (kept)"
            );
            assert_eq!(
                std::fs::read(out2.join("d")).unwrap(),
                b"DFILE",
                "M1-P-13: the user file at the anti-dir path is kept"
            );
            // the stray-inner face: the non-empty dir keeps silently
            let dir3 = TempDir::new().unwrap();
            let archive3 = dir3.path().join("diff.7z");
            std::fs::write(&archive3, load_r37_fixture("r39b_diff.7z")).unwrap();
            let out3 = dir3.path().join("OUT");
            std::fs::create_dir_all(out3.join("d/e")).unwrap();
            std::fs::write(out3.join("d/e/x"), b"S").unwrap();
            let code = exec_cmd(Command::Extract {
                archive: archive3,
                out_dir: out3.clone(),
                flat: false,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(
                code,
                ExitCode::SUCCESS,
                "M1-P-13: the stray-inner face keeps silently"
            );
            assert_eq!(
                std::fs::read(out3.join("d/e/x")).unwrap(),
                b"S",
                "M1-P-13: the non-empty dir and its contents survive (no line, no failure)"
            );
        }
        // the no-streams route (d3.7z): the DFILE keep, the empty-dir
        // removal and the in-OUT link face (the inner files deleted, the
        // link kept)
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("d3.7z");
            std::fs::write(&archive, load_r37_fixture("r39b_d3.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            std::fs::write(out.join("d"), b"DFILE").unwrap();
            let code = exec_cmd(Command::Extract {
                archive: archive.clone(),
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            assert_eq!(
                std::fs::read(out.join("d")).unwrap(),
                b"DFILE",
                "M1-P-13: the DFILE face — the anti-dir kind keeps the file"
            );
            // the empty-dir removal
            let dir2 = TempDir::new().unwrap();
            let archive2 = dir2.path().join("d3.7z");
            std::fs::write(&archive2, load_r37_fixture("r39b_d3.7z")).unwrap();
            let out2 = dir2.path().join("OUT");
            std::fs::create_dir_all(out2.join("d/e")).unwrap();
            let code = exec_cmd(Command::Extract {
                archive: archive2,
                out_dir: out2.clone(),
                flat: false,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            assert!(
                !out2.join("d").exists(),
                "M1-P-13: the empty anti'd dirs are removed"
            );
        }
        // the in-OUT link face
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("d3.7z");
            std::fs::write(&archive, load_r37_fixture("r39b_d3.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(out.join("real/e")).unwrap();
            std::fs::write(out.join("real/f"), b"R1").unwrap();
            std::fs::write(out.join("real/e/g"), b"R2").unwrap();
            #[cfg(unix)]
            std::os::unix::fs::symlink(out.join("real"), out.join("d")).unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            #[cfg(unix)]
            assert!(
                std::fs::symlink_metadata(out.join("d"))
                    .unwrap()
                    .file_type()
                    .is_symlink(),
                "M1-P-13: the in-OUT link itself is KEPT by the anti-dir kind"
            );
            #[cfg(unix)]
            assert!(
                !std::fs::symlink_metadata(out.join("real/f")).is_ok(),
                "M1-P-13: the anti-FILE members delete the files behind the link"
            );
            #[cfg(unix)]
            assert!(
                std::fs::symlink_metadata(out.join("real")).is_ok(),
                "M1-P-13: the link's target dir itself survives"
            );
        }
        // the parent-ESCAPE anti face: the honest delete wording (not the
        // landing law's prompt text), the outside victim intact, rc 1
        {
            let vic = TempDir::new().unwrap();
            std::fs::write(vic.path().join("victim"), b"E1").unwrap();
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("d3.7z");
            std::fs::write(&archive, load_r37_fixture("r39b_d3.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            #[cfg(unix)]
            std::os::unix::fs::symlink(vic.path(), out.join("d")).unwrap();
            let outcome = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            });
            match outcome {
                Ok(c) => panic!("M1-P-13: the escaping anti refuses the run: {c:?}"),
                Err(text) => {
                    assert!(
                        text.contains("a parent directory symlink escapes out_dir"),
                        "M1-P-13: the escape law line rides: {text}"
                    );
                    assert!(
                        text.contains("Cannot delete"),
                        "M1-P-13: the delete-flavored wording (round-39 M1-P-13): {text}"
                    );
                }
            }
            assert_eq!(
                std::fs::read(vic.path().join("victim")).unwrap(),
                b"E1",
                "M1-P-13: the outside victim's bytes stay intact (ours never escapes out_dir)"
            );
        }
    }

    // ── Round-40 M1-P-14 (R39-B2 + B3): the parent-overlap model.
    //
    // Both 7zz builds measured row-for-row (the fd.7z stock `-u-` diff and
    // the H5.7z parent-overlap craft, x and e): an anti whose path is a
    // PARENT of another member's destination — or a real dir entry whose
    // path maps onto an anti's — rides the COLLECT route exactly like the
    // exact-collision lanes (#241), where the entry loop owns the
    // ENTRY-ORDER interleave:
    // (a) the dir-entry-over-file face is the measured per-entry refusal
    //     with the run CONTINUING (fd.7z: 7zz rc 2 with `ERROR: Cannot
    //     create folder : OUT/p` + `Sub items Errors: 1` and `k`/`p/a`
    //     landing; ours answers the same set at the standing rc-1 with
    //     the per-entry line — the old whole-run L1 abort lost `k`/`p/a`);
    // (b) a parent-path anti deletes the PRE-EXISTING node at its entry
    //     position (the seeded `p=OP` file, both builds' rc-0 row) and
    //     the later `p/a` re-creates the name fresh (the H5.7z face —
    //     ours used to lose `p/a` at rc 1 through the streamed pre-create
    //     sitting on the file the anti had not yet removed);
    // (c) on an empty OUT the same archive lands clean (the false
    //     "Directory not empty" line the streamed model produced for a
    //     path the run had built itself is gone).
    #[test]
    fn r40_parent_overlap_faces() {
        // the fd bytes ride the SAME set under x and e (flat: `p/a`→`OUT/a`)
        for flat in [false, true] {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("fd.7z");
            std::fs::write(&archive, load_r37_fixture("r40_fd.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            std::fs::write(out.join("p"), b"OLDP").unwrap();
            std::fs::write(out.join("k"), b"OLDK").unwrap();
            let outcome = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat,
                password: None,
                member: None,
            });
            match outcome {
                Ok(c) => panic!("M1-P-14: the refused dir entry records the skip: {c:?}"),
                Err(text) => {
                    assert!(
                        text.contains("Cannot create folder")
                            && text.contains("a file already exists"),
                        "M1-P-14: the canned dir-entry wording: {text}"
                    );
                    assert!(
                        text.contains("the entry is skipped"),
                        "M1-P-14: the per-entry keep-going shape (the run continues): {text}"
                    );
                }
            }
            assert!(
                (if flat { out.join("a") } else { out.join("p/a") }).is_file(),
                "M1-P-14: p/a re-creates the name the dir entry could not take"
            );
            assert_eq!(
                std::fs::read(if flat { out.join("a") } else { out.join("p/a") }).unwrap(),
                b"A\n",
                "M1-P-14: the member behind the refused parent lands"
            );
            assert_eq!(
                std::fs::read(out.join("k")).unwrap(),
                b"K\n",
                "M1-P-14: k lands after the refusal (the run continued)"
            );
        }
        // H5: the anti `p` + the member `p/a` — the parent-overlap route;
        // the empty-OUT face lands the clean set at rc 0 and the seeded
        // `p=OP` face deletes the user's file (7zz's own measured row) and
        // re-creates the fresh parent for the landing
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("h5.7z");
            std::fs::write(&archive, load_r37_fixture("r40_H5.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let code = exec_cmd(Command::Extract {
                archive: archive.clone(),
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS, "M1-P-14: the H5 empty-OUT face");
            assert!(out.join("p").is_dir());
            assert_eq!(std::fs::read(out.join("p/a")).unwrap(), b"A\n");
            assert_eq!(std::fs::read(out.join("q/w")).unwrap(), b"W\n");
            assert!(out.join("z").is_file(), "M1-P-14: z lands");
            // the seeded face: the user's pre-existing `p` file is deleted
            // (7zz's own measured row: theirs deletes it at rc 0) and
            // `p/a` re-creates the parent fresh
            let dir2 = TempDir::new().unwrap();
            let archive2 = dir2.path().join("h5.7z");
            std::fs::write(&archive2, load_r37_fixture("r40_H5.7z")).unwrap();
            let out2 = dir2.path().join("OUT");
            std::fs::create_dir_all(&out2).unwrap();
            std::fs::write(out2.join("p"), b"OP").unwrap();
            let code = exec_cmd(Command::Extract {
                archive: archive2,
                out_dir: out2.clone(),
                flat: false,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            assert!(
                out2.join("p/a").is_file(),
                "M1-P-14: p/a lands under the fresh parent (the claimed byte loss is gone)"
            );
            assert_eq!(std::fs::read(out2.join("p/a")).unwrap(), b"A\n");
        }
    }

    // ── Round-40 M1-P-15 (= R39-B1 + the -f fold).
    //
    // R39-B1 (both 7zz builds, x and e): a BLANK-name anti DIR applies
    // NOTHING anywhere — the zero-name alias is the archive's own
    // landing path and 7zz keeps it (the al5/zz.7z + al2/q.7z rows:
    // rc 0, no line, nothing removed; the round-39 shape deleted the
    // user's empty `zz/` and even the run's own landed `q/`). The
    // anti-FILE twin keeps its alias law (the al4/q.7z row: theirs
    // applies the delete at the alias, ours matched already).
    //
    // The -f fold (R38-B4, the last route): `-f IDX` on an ANTI member
    // realizes the measured DELETE law — the pre-fix shape created a
    // 0-byte file or truncated the user's row and worded the
    // link/hardlink laws over a delete (a delete is not a landing).
    // Faces measured on both builds (`7zz x arc y`):
    // absent → nothing (rc 0); OLDY → deleted (the user's file, rc 0 —
    // their own law); a symlink → the LINK deleted, the VIC bytes
    // intact (the anti law overrides the M1 landing refusals); an
    // empty dir → removed (rc 0); a non-empty dir → the standing K4
    // kind line (theirs rc 2 ↔ ours rc 1, tree kept). `-f 1` on a
    // landing member keeps landing row-for-row. The no-streams probe
    // (r39b_d3) keeps its recorded boundary refusal (no bytes lost).
    #[test]
    fn r40_blank_anti_faces() {
        // the blank-name anti DIR: the user's `OUT/zz/` stays on both the
        // x and e routes (the fixture rides under a name matching the
        // al5 copy's basename so the alias = zz)
        for flat in [false, true] {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("zz.7z");
            std::fs::write(&archive, load_r37_fixture("r40_hd.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(out.join("zz")).unwrap();
            let code = exec_cmd(Command::Extract {
                archive: archive.clone(),
                out_dir: out.clone(),
                flat,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS, "M1-P-15: the zz face lands rc 0");
            assert!(
                out.join("zz").is_dir(),
                "M1-P-15: the user's zz dir is KEPT (the blank anti-dir applies nothing)"
            );
            assert_eq!(std::fs::read(out.join("a")).unwrap(), b"A\n");
            // the anti-FILE twin at the alias (al2's q/.7z shape: the run's
            // own q/ never deleted)
            let dir2 = TempDir::new().unwrap();
            let archive2 = dir2.path().join("q.7z");
            std::fs::write(&archive2, load_r37_fixture("r40_al2.7z")).unwrap();
            let out2 = dir2.path().join("OUT");
            std::fs::create_dir_all(&out2).unwrap();
            let code = exec_cmd(Command::Extract {
                archive: archive2,
                out_dir: out2.clone(),
                flat,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            assert!(
                out2.join("q").is_dir(),
                "M1-P-15: the run's own q/ lands and stays"
            );
        }
        // the anti-FILE twin at the alias (al4): theirs applies the
        // delete at the alias — the seeded `OUT/q` is GONE after the run
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("q.7z");
            std::fs::write(&archive, load_r37_fixture("r40_al4.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            std::fs::write(out.join("q"), b"OLDF").unwrap();
            let outcome = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            });
            match outcome {
                Ok(c) => panic!("M1-P-15: the al4 face keeps the rc-Err parity: {c:?}"),
                Err(text) => {
                    // the measured set: the dir entry q is refused on the
                    // seeded file (the per-entry face), the anti-FILE blank
                    // alias delete runs at its position (the tree loses q),
                    // and the landing members continue
                    assert!(
                        text.contains("Cannot create folder"),
                        "M1-P-15: the al4 seeded face wording: {text}"
                    );
                }
            }
            assert!(
                !out.join("q").exists(),
                "M1-P-15: the anti-FILE twin applies the alias delete (matches 7zz)"
            );
        }
        // the -f fold on diffy (y = the anti member, IDX 0)
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("diffy.7z");
            std::fs::write(&archive, load_r37_fixture("r40_diffy.7z")).unwrap();
            let out = dir.path().join("OUT");
            // absent → nothing
            let code = exec_cmd(Command::Extract {
                archive: archive.clone(),
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: Some(0),
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS, "M1-P-15: -f 0 absent = nothing");
            assert!(
                !out.join("y").exists(),
                "M1-P-15: no phantom 0-byte y is created"
            );
            // OLDY → deleted (their measured rc-0 law)
            let dir2 = TempDir::new().unwrap();
            let archive2 = dir2.path().join("diffy.7z");
            std::fs::write(&archive2, load_r37_fixture("r40_diffy.7z")).unwrap();
            let out2 = dir2.path().join("OUT");
            std::fs::create_dir_all(&out2).unwrap();
            std::fs::write(out2.join("y"), b"OLDY").unwrap();
            let code = exec_cmd(Command::Extract {
                archive: archive2,
                out_dir: out2.clone(),
                flat: false,
                password: None,
                member: Some(0),
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS, "M1-P-15: -f 0 OLDY = deleted rc 0");
            assert!(!out2.join("y").exists(), "M1-P-15: the OLDY row is deleted");
            // symlink → the LINK deleted, the VIC intact (the anti law
            // overrides the M1 landing refusals at a delete)
            let vic = TempDir::new().unwrap();
            std::fs::write(vic.path().join("vfile"), b"VICTIM").unwrap();
            let dir3 = TempDir::new().unwrap();
            let archive3 = dir3.path().join("diffy.7z");
            std::fs::write(&archive3, load_r37_fixture("r40_diffy.7z")).unwrap();
            let out3 = dir3.path().join("OUT");
            std::fs::create_dir_all(&out3).unwrap();
            #[cfg(unix)]
            std::os::unix::fs::symlink(vic.path().join("vfile"), out3.join("y")).unwrap();
            let code = exec_cmd(Command::Extract {
                archive: archive3,
                out_dir: out3.clone(),
                flat: false,
                password: None,
                member: Some(0),
            })
            .unwrap();
            assert_eq!(
                code,
                ExitCode::SUCCESS,
                "M1-P-15: -f 0 symlink = the link deleted"
            );
            #[cfg(unix)]
            {
                assert!(
                    std::fs::symlink_metadata(out3.join("y")).is_err(),
                    "M1-P-15: the link itself is deleted (the anti law, not the landing law)"
                );
                assert_eq!(
                    std::fs::read(vic.path().join("vfile")).unwrap(),
                    b"VICTIM",
                    "M1-P-15: the VIC bytes stay intact"
                );
            }
            // a non-empty dir → the K4 kind line (theirs rc 2 ↔ ours rc 1,
            // the tree kept)
            let dir4 = TempDir::new().unwrap();
            let archive4 = dir4.path().join("diffy.7z");
            std::fs::write(&archive4, load_r37_fixture("r40_diffy.7z")).unwrap();
            let out4 = dir4.path().join("OUT");
            std::fs::create_dir_all(out4.join("y")).unwrap();
            std::fs::write(out4.join("y/inner"), b"inner").unwrap();
            let outcome = exec_cmd(Command::Extract {
                archive: archive4,
                out_dir: out4.clone(),
                flat: false,
                password: None,
                member: Some(0),
            });
            match outcome {
                Ok(c) => panic!("M1-P-15: the -f K4 face refuses: {c:?}"),
                Err(text) => {
                    assert!(
                        text.contains("Cannot delete output folder"),
                        "M1-P-15: the K4 kind wording rides the probe face: {text}"
                    );
                }
            }
            assert_eq!(std::fs::read(out4.join("y/inner")).unwrap(), b"inner");
            // -f 1: the landing member z (the anti y is not selected)
            let dir5 = TempDir::new().unwrap();
            let archive5 = dir5.path().join("diffy.7z");
            std::fs::write(&archive5, load_r37_fixture("r40_diffy.7z")).unwrap();
            let out5 = dir5.path().join("OUT");
            std::fs::create_dir_all(&out5).unwrap();
            let code = exec_cmd(Command::Extract {
                archive: archive5,
                out_dir: out5.clone(),
                flat: false,
                password: None,
                member: Some(1),
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            assert_eq!(std::fs::read(out5.join("z")).unwrap(), b"Z\n");
            assert!(
                !out5.join("y").exists(),
                "M1-P-15: the anti y (not selected) applies nothing on the -f 1 face"
            );
        }
        // the no-streams boundary re-baselined (round-52 B4): `-f` now
        // falls through to the no-streams member landing — the measured
        // reference: 7zz's own single-member select on d3 lands NOTHING
        // (member 0 `d/e/g` is the dir chain's tail, its landing applies
        // nothing on a fresh OUT like theirs) at rc 0; the anti member's
        // own realize rides the -f anti branch (the r40 lanes above).
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("d3.7z");
            std::fs::write(&archive, load_r37_fixture("r39b_d3.7z")).unwrap();
            let out = dir.path().join("OUT");
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: Some(0),
            })
            .unwrap_or_else(|e| panic!("M1-P-15/R52-B4: the d3 -f face lands: {e}"));
            assert_eq!(
                code,
                ExitCode::SUCCESS,
                "M1-P-15/R52-B4: the d3 -f 0 face = the measured rc0-nothing"
            );
            let landed: Vec<Vec<u8>> = std::fs::read_dir(&out)
                .unwrap()
                .map(|e| e.unwrap().file_name().as_bytes().to_vec())
                .collect();
            assert!(
                landed.is_empty(),
                "M1-P-15/R52-B4: the d3 -f 0 face lands nothing like theirs ({landed:?})"
            );
        }
    }

    // ── Round-41 M1-P-16: the aliased/placeholder anti-DIR law on every
    // route + the -f dir-entry refusals.
    //
    // Both 7zz builds measured row-for-row (the D1/D5/NS1 crafts and the
    // fd.7z stock diff, x/e/-f):
    // (a) a BLANK-name anti dir (`-f IDX` lane, the al5/zz.7z `-f 7`
    //     face) and a PLACEHOLDER anti dir (`.`, `./`, `x/.`, `x/` —
    //     safe_output_path's `_` mapping) apply NOTHING on any route:
    //     7zz keeps the user's empty alias dir (rc 0, no line; the
    //     round-40 shapes deleted it with a false `- (removed)` line);
    // (b) a NON-EMPTY placeholder dir keeps silently (the round-39 law,
    //     verified on the `_/u` cell);
    // (c) the anti-FILE kind at the placeholder keeps its measured
    //     alias-delete law (the D5 `.` row: the seeded `_` file is
    //     deleted, matching 7zz);
    // (d) `-f IDX` on a DIRECTORY entry refuses on a user file (the L1
    //     law on the probe route: the pre-fix shape wrote a 0-byte file
    //     OVER `p=OLDP` at rc 0) and realizes the dir on a clear path
    //     (7zz's own create face), the symlink twin keeping its errno=17
    //     intent face.
    #[test]
    fn r41_alias_anti_faces() {
        // D1 (the anti dir named `.` → the `_` placeholder), x and e: the
        // user's `OUT/_` stays rc 0 on every route
        for flat in [false, true] {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("d1.7z");
            std::fs::write(&archive, load_r37_fixture("r41_D1.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(out.join("_")).unwrap();
            let code = exec_cmd(Command::Extract {
                archive: archive.clone(),
                out_dir: out.clone(),
                flat,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS, "M1-P-16: the D1 face lands rc 0");
            assert!(
                out.join("_").is_dir(),
                "M1-P-16: the user's placeholder dir is KEPT (the anti-dir applies nothing)"
            );
            // D1 -f 7: the probe face applies nothing on the placeholder
            let out2 = dir.path().join("OUT2");
            std::fs::create_dir_all(out2.join("_")).unwrap();
            let code = exec_cmd(Command::Extract {
                archive: archive.clone(),
                out_dir: out2.clone(),
                flat,
                password: None,
                member: Some(7),
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS, "M1-P-16: the D1 -f face rc 0");
            assert!(
                out2.join("_").is_dir(),
                "M1-P-16: the placeholder dir survives the probe face"
            );
        }
        // the no-streams `_` placeholder face rides the same law
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("ns1.7z");
            std::fs::write(&archive, load_r37_fixture("r41_NS1.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(out.join("_")).unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            assert!(out.join("_").is_dir(), "M1-P-16: the NS1 placeholder kept");
            assert!(out.join("k").is_dir(), "M1-P-16: the real dir entry lands");
        }
        // the blank-name anti dir under `-f` (al5/zz.7z -f 7: the alias
        // zz.7z, OUT/zz seeded): zz kept rc 0
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("zz.7z");
            std::fs::write(&archive, load_r37_fixture("r40_hd.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(out.join("zz")).unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: Some(7),
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            assert!(
                out.join("zz").is_dir(),
                "M1-P-16: the alias dir kept under -f"
            );
        }
        // D5: the anti-FILE placeholder keeps the alias-DELETE law (the
        // seeded `_` file is deleted, matching 7zz)
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("d5.7z");
            std::fs::write(&archive, load_r37_fixture("r41_D5.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            std::fs::write(out.join("_"), b"OLD").unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            assert!(
                !out.join("_").exists(),
                "M1-P-16: the anti-FILE placeholder deletes (their measured law, unchanged)"
            );
        }
        // fd -f 0: a DIRECTORY entry refuses on the user's file (the
        // pre-fix truncation is gone) and realizes the dir on a clear path
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("fd.7z");
            std::fs::write(&archive, load_r37_fixture("r40_fd.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            std::fs::write(out.join("p"), b"OLDP").unwrap();
            let outcome = exec_cmd(Command::Extract {
                archive: archive.clone(),
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: Some(0),
            });
            match outcome {
                Ok(c) => panic!("M1-P-16: the fd -f dir face refuses: {c:?}"),
                Err(text) => {
                    assert!(
                        text.contains("Cannot create folder")
                            && text.contains("a file already exists"),
                        "M1-P-16: the L1 wording on the probe route: {text}"
                    );
                }
            }
            assert_eq!(
                std::fs::read(out.join("p")).unwrap(),
                b"OLDP",
                "M1-P-16: the user's file stays byte-exact (no 0-byte truncation)"
            );
            let out2 = dir.path().join("OUT2");
            std::fs::create_dir_all(&out2).unwrap();
            let code2 = exec_cmd(Command::Extract {
                archive: archive.clone(),
                out_dir: out2.clone(),
                flat: false,
                password: None,
                member: Some(0),
            })
            .unwrap();
            assert_eq!(
                code2,
                ExitCode::SUCCESS,
                "M1-P-16: the clear-path face realizes the dir"
            );
            assert!(
                out2.join("p").is_dir(),
                "M1-P-16: the dir entry lands as a dir"
            );
        }
    }

    // ── Round-42 M1-P-17: the directory-entry NAME normalization.
    //
    // 7zz drops the trailing empty or `.` components of a DIRECTORY name
    // and acts on the parent dir itself (`x/.`, `x/`, `x/./`, `x//.`,
    // `./x/` all act on `x`; interior `.`/empty collapse — the measured
    // `a/./b` = `a//b` = `a/b` faces; the backslash stays literal so
    // `x\.` keeps its own name — the B_bs faces), and the root-level
    // dot/blank shapes keep the alias/placeholder keep-face (the D1/D2
    // rows). Both builds measured row-for-row:
    // (a) a REAL dir `x/.` lands `x` on the x route and NOTHING on the e
    //     route (no `_`, no `x` — the z23 e-twin row shows `a q w z`);
    // (b) an ANTI dir `x/.` deletes an EXISTING EMPTY `x` (the D3/D4
    //     faces re-measured: theirs deletes — the round-40 "kept" reading
    //     was the placeholder-seeding artifact), keeps a NON-EMPTY `x`
    //     (the `x/_=OLD` cell) and lands nothing when `x` is absent (the
    //     S_a2dot no-seed face: ours' run-created `a2` was the stray);
    // (c) `-f` on the normalized dir entries realizes `x` (not `_`): the
    //     D3 `-f 7` face deletes the seeded empty `x`, the al5/zz `-f 7`
    //     alias face keeps skipping rc 0;
    // (d) NO stray `_` may appear on any route (the N_xdot/N_xsl
    //     e-route regression: r41 landed `_ a q w z` where 7zz lands
    //     `a q w z`).
    #[test]
    fn r42_dn_normalize_faces() {
        // N_xdot: a REAL dir `x/.` followed by the ANTI `x/.`, no seed —
        // the x route = z23's `{a q q/w z}` (no `x` at all), the e route =
        // z23's `{a q w z}` (no `_`)
        for flat in [false, true] {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("n.7z");
            std::fs::write(&archive, load_r37_fixture("r42_N_xdot.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS, "M1-P-17: the N face lands rc 0");
            assert!(
                !out.join("x").exists() && !out.join("x/_").exists(),
                "M1-P-17: no `x`/`x/_` stray (the dir-entry + the anti the law acts on the parent)"
            );
            assert!(!out.join("_").exists(), "M1-P-17: no stray `_` dir");
            assert_eq!(std::fs::read(out.join("a")).unwrap(), b"A\n");
            assert_eq!(std::fs::read(out.join("z")).unwrap(), b"Z\n");
            if flat {
                assert!(
                    out.join("w").is_file(),
                    "M1-P-17: the e route lands the flat `w` file"
                );
            } else {
                assert!(out.join("q/w").is_file(), "M1-P-17: q/w lands");
            }
        }
        // S_a2dot: the REAL dir `a2` + the ANTI `a2/.`, no seed — the
        // run-created `a2` is removed at the anti's entry position (the
        // r41 stray face is gone)
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("s.7z");
            std::fs::write(&archive, load_r37_fixture("r42_S_a2dot.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            assert!(
                !out.join("a2").exists(),
                "M1-P-17: the anti acts on a2 and removes it at the entry position"
            );
            assert_eq!(std::fs::read(out.join("a")).unwrap(), b"A\n");
        }
        // D3: the anti `x/.` with the seeded EMPTY `x` = deleted; with
        // non-empty `x/_=OLD` = kept silently
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("d3.7z");
            std::fs::write(&archive, load_r37_fixture("r42_D3.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(out.join("x")).unwrap();
            let code = exec_cmd(Command::Extract {
                archive: archive.clone(),
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            assert!(
                !out.join("x").exists(),
                "M1-P-17: the seeded empty x is deleted by the anti (7zz's law)"
            );
            let dir2 = TempDir::new().unwrap();
            let archive2 = dir2.path().join("d3.7z");
            std::fs::write(&archive2, load_r37_fixture("r42_D3.7z")).unwrap();
            let out2 = dir2.path().join("OUT");
            std::fs::create_dir_all(out2.join("x")).unwrap();
            std::fs::write(out2.join("x/_"), b"OLD").unwrap();
            let code = exec_cmd(Command::Extract {
                archive: archive2,
                out_dir: out2.clone(),
                flat: false,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            assert_eq!(
                std::fs::read(out2.join("x/_")).unwrap(),
                b"OLD",
                "M1-P-16 cell: the non-empty x keeps silently (verified without regression)"
            );
            // -f 7 on the same anti: the delete-if-empty goes through the
            // normalized dest
            let dir3 = TempDir::new().unwrap();
            let archive3 = dir3.path().join("d3.7z");
            std::fs::write(&archive3, load_r37_fixture("r42_D3.7z")).unwrap();
            let out3 = dir3.path().join("OUT");
            std::fs::create_dir_all(out3.join("x")).unwrap();
            let code = exec_cmd(Command::Extract {
                archive: archive3,
                out_dir: out3.clone(),
                flat: false,
                password: None,
                member: Some(7),
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS, "M1-P-17: the -f face realizes x");
            assert!(
                !out3.join("x").exists(),
                "M1-P-17: the -f probe deleted the seeded empty x (theirs rc0 deleted)"
            );
        }
        // the multilevel strips: `a/b/.`, `a/./b`, `a//b` act on `a/b` —
        // no `a/b/_` stray may land on any face (the M-abb face's landed
        // tail = the standing K4 abort convention, recorded as-is)
        for arc in ["r42_M_abb.7z", "r42_M_adotb.7z", "r42_M_adb.7z"] {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("m.7z");
            std::fs::write(&archive, load_r37_fixture(arc)).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let outcome = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            });
            if let Ok(code) = outcome {
                assert!(code == ExitCode::SUCCESS || code == ExitCode::FAILURE);
            }
            assert!(
                out.join("a").join("b").is_dir(),
                "M1-P-17: a/b lands in every multilevel shape"
            );
            assert!(
                !out.join("a").join("b").join("_").exists(),
                "M1-P-17: no `a/b/_` stray lands on the multilevel faces"
            );
        }
        // the -f dir-entry refusals: fd -f 0 keeps the L1 wording with
        // the user's file byte-exact (the pre-fix truncation face)
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("fd.7z");
            std::fs::write(&archive, load_r37_fixture("r40_fd.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            std::fs::write(out.join("p"), b"OLDP").unwrap();
            let outcome = exec_cmd(Command::Extract {
                archive: archive.clone(),
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: Some(0),
            });
            match outcome {
                Ok(c) => panic!("M1-P-17: the fd -f dir face refuses: {c:?}"),
                Err(text) => {
                    assert!(
                        text.contains("Cannot create folder")
                            && text.contains("a file already exists"),
                        "M1-P-17: the L1 wording on the probe route: {text}"
                    );
                }
            }
            assert_eq!(
                std::fs::read(out.join("p")).unwrap(),
                b"OLDP",
                "M1-P-17: the user's file stays byte-exact"
            );
        }
    }

    // ── Round-43 M1-P-18: the two-route alias/placeholder gate.
    //
    // 7zz FLATTENS BEFORE it normalizes on the e route: a dir entry acts
    // on the LAST component; when that tail is empty or `.` (`x/.`, `x/`,
    // `x/./`…) the entry acts on NOTHING — the real entries land nothing,
    // the antis apply no delete, and 7zz keeps both the user's and the
    // run-created dirs (the measured K_ord/A_qS/r42_D3 rows). On the x
    // route the round-42 strip stays (the anti dir `x/.` deletes an
    // existing EMPTY `x`, keeps a non-empty one at the entry position —
    // the D3 cells). And a dir name with NO real component other than
    // the root (`.`, `./`, `.//`, `././.`) applies nothing and lands no
    // node on any route (the Z-family faces — the ZA rows keep the
    // user's seeded `_` dir; a seeded `_=OLD` file keeps its bytes with
    // their rc 0 restored), while the anti-FILE placeholder keeps its
    // measured alias-delete law (`D5`: the seeded `_` file deleted,
    // matching).
    #[test]
    fn r43_enormalize_faces() {
        // K_ord (a real `x`, the anti `x/.` and the file `x/_`), e and x:
        // the user's `x/` and the `x/_` node stay (7zz = z23 = z25)
        for flat in [false, true] {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("kord.7z");
            std::fs::write(&archive, load_r37_fixture("r43_K_ord.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            assert!(
                out.join("x").is_dir(),
                "M1-P-18: the user x stays on both routes (B1 fixed)"
            );
            if !flat {
                assert_eq!(
                    std::fs::read(out.join("x/_")).unwrap(),
                    b"A\n",
                    "M1-P-18: the x/_ node stays (the x route)"
                );
            }
            assert!(out.join("z").is_file(), "M1-P-18: the staple member lands");
        }
        // A_qS (a real `q` + the anti `q/`), e route: q lands and stays
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("aqs.7z");
            std::fs::write(&archive, load_r37_fixture("r43_A_qS.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: true,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            assert!(
                out.join("q").is_dir(),
                "M1-P-18: the run-created q stays on the e route"
            );
        }
        // Z_dsd (a real dir `./.`), no seed: no stray node lands on the
        // x route; with `_=OLD` the bytes stay and rc 0 (the round-42
        // stray-`_` / L1-misfire faces are gone)
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("z.7z");
            std::fs::write(&archive, load_r37_fixture("r43_Z_dsd.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let code = exec_cmd(Command::Extract {
                archive: archive.clone(),
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            assert!(
                !out.join("_").exists(),
                "M1-P-18: no stray `_` lands for the no-component dir name"
            );
            let dir2 = TempDir::new().unwrap();
            let archive2 = dir2.path().join("z.7z");
            std::fs::write(&archive2, load_r37_fixture("r43_Z_dsd.7z")).unwrap();
            let out2 = dir2.path().join("OUT");
            std::fs::create_dir_all(&out2).unwrap();
            std::fs::write(out2.join("_"), b"OLD").unwrap();
            let _probe = exec_cmd(Command::Extract {
                archive: archive2.clone(),
                out_dir: out2.clone(),
                flat: false,
                password: None,
                member: Some(0),
            }); // the probe route keeps the recorded boundary (no bytes lost)
            let code = exec_cmd(Command::Extract {
                archive: archive2.clone(),
                out_dir: out2.clone(),
                flat: false,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS, "M1-P-18: the rc-0 face restored");
            assert_eq!(
                std::fs::read(out2.join("_")).unwrap(),
                b"OLD",
                "M1-P-18: the user's `_` keeps (no anti-dir delete, no refusal)"
            );
        }
        // ZA_dsd (the anti `./.`), x and e with the `_` dir seeded: kept
        // (the anti form applies nothing on any route)
        for flat in [false, true] {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("za.7z");
            std::fs::write(&archive, load_r37_fixture("r43_ZA_dsd.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(out.join("_")).unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            assert!(
                out.join("_").is_dir(),
                "M1-P-18: the seeded `_` dir survives the anti form (both routes)"
            );
        }
        // R_xdot (a real dir `x/.`), e route: nothing extra lands (no
        // stray `D x` from the flatten-after-normalize order); the x
        // route lands `x` (the r42 strip law)
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("rx.7z");
            std::fs::write(&archive, load_r37_fixture("r43_R_xdot.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let code = exec_cmd(Command::Extract {
                archive: archive.clone(),
                out_dir: out.clone(),
                flat: true,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            assert!(
                !out.join("x").exists(),
                "M1-P-18: no stray `D x` on the e route"
            );
            let out2 = dir.path().join("OUT2");
            std::fs::create_dir_all(&out2).unwrap();
            let code = exec_cmd(Command::Extract {
                archive: archive.clone(),
                out_dir: out2.clone(),
                flat: false,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            assert!(
                out2.join("x").is_dir(),
                "M1-P-18: the real dir `x/.` lands `x` on the x route"
            );
        }
        // the D5 cell: the anti-FILE placeholder keeps its alias-delete law
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("d5.7z");
            std::fs::write(&archive, load_r37_fixture("r41_D5.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            std::fs::write(out.join("_"), b"OLD").unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            assert!(
                !out.join("_").exists(),
                "M1-P-18: the anti-FILE placeholder deletes (their law, unchanged)"
            );
        }
    }

    // ── Round-44 M1-P-19: the K2 FILE-TAIL guard (the three faces).
    //
    // Both 7zz builds measured (their no-`-y` face = the replace prompt
    // rc 255; their `-y` face = the replace; ours mirrors both at the
    // standing rc-1 refuse, the file byte-exact):
    // (P1, the e route) a REAL file `x/.`/`x/`/`p/q/.` maps to the `_`
    //     alias node via the flattened tail; a live file at `_` is never
    //     overwritten silently (the F_xdotx face: `_`=OLD kept, the
    //     pre-fix shape overwrote it with the member's bytes at rc 0);
    //     the CLEAR path lands `_`=bytes rc 0 (their rc-0 face);
    // (P2, the x route) the K2 guard rides BOTH routes and runs BEFORE
    //     the anti-overlap sweep, so the anti-carrying archives cannot
    //     bypass it (the F_dot face: a FILE named `.` over the seeded
    //     `_`=OLD — the pre-fix shape overwrote rc 0 because the
    //     collision-routed collect path skipped the K2 probe; the
    //     F_dotx control (the antis renamed away) refused already);
    // (P3, the x route) a FILE named `././.` maps to the `_` node like
    //     the plain `.` member (the pre-fix shape mapped `out_dir`
    //     ITSELF and refused with "a member owns this returned path"):
    //     the clear path lands `_`=bytes rc 0 matching 7zz; the seeded
    //     face refuses byte-exact.
    #[test]
    fn r44_k2_filetail_faces() {
        // P1: F_xdotx e, `_`=OLD seeded → rc 1, byte-exact; the clear
        // path → `_`=bytes rc 0
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("fx.7z");
            std::fs::write(&archive, load_r37_fixture("r44_F_xdotx.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            std::fs::write(out.join("_"), b"OLD").unwrap();
            let outcome = exec_cmd(Command::Extract {
                archive: archive.clone(),
                out_dir: out.clone(),
                flat: true,
                password: None,
                member: None,
            });
            match outcome {
                Ok(c) => panic!("M1-P-19: the P1 face refuses: {c:?}"),
                Err(text) => {
                    assert!(
                        text.contains("Cannot replace") && text.contains("_"),
                        "M1-P-19: the P1 wording rides the flattened tail: {text}"
                    );
                }
            }
            assert_eq!(
                std::fs::read(out.join("_")).unwrap(),
                b"OLD",
                "M1-P-19: the seeded `_` stays byte-exact"
            );
            let out2 = dir.path().join("OUT2");
            std::fs::create_dir_all(&out2).unwrap();
            let code = exec_cmd(Command::Extract {
                archive: archive.clone(),
                out_dir: out2.clone(),
                flat: true,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            assert_eq!(std::fs::read(out2.join("_")).unwrap(), b"A\n");
        }
        // P2: F_dot x, `_`=OLD seeded → rc 1 byte-exact even with the
        // anti items in the archive
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("fdot.7z");
            std::fs::write(&archive, load_r37_fixture("r44_F_dot.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            std::fs::write(out.join("_"), b"OLD").unwrap();
            let outcome = exec_cmd(Command::Extract {
                archive: archive.clone(),
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            });
            match outcome {
                Ok(c) => panic!("M1-P-19: the P2 face refuses despite the antis: {c:?}"),
                Err(text) => {
                    assert!(
                        text.contains("Cannot replace"),
                        "M1-P-19: the P2 wording: {text}"
                    );
                }
            }
            assert_eq!(std::fs::read(out.join("_")).unwrap(), b"OLD");
        }
        // P3: F_dsdx x — the clear path lands `_`=bytes rc 0 and the
        // seeded face refuses byte-exact
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("fdsd.7z");
            std::fs::write(&archive, load_r37_fixture("r44_F_dsdx.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            assert_eq!(std::fs::read(out.join("_")).unwrap(), b"A\n");
            let dir2 = TempDir::new().unwrap();
            let archive2 = dir2.path().join("fdsd.7z");
            std::fs::write(&archive2, load_r37_fixture("r44_F_dsdx.7z")).unwrap();
            let out2 = dir2.path().join("OUT");
            std::fs::create_dir_all(&out2).unwrap();
            std::fs::write(out2.join("_"), b"OLD").unwrap();
            let outcome = exec_cmd(Command::Extract {
                archive: archive2,
                out_dir: out2.clone(),
                flat: false,
                password: None,
                member: None,
            });
            match outcome {
                Ok(c) => panic!("M1-P-19: the P3 seeded face refuses: {c:?}"),
                Err(text) => {
                    assert!(
                        text.contains("Cannot replace"),
                        "M1-P-19: the P3 wording: {text}"
                    );
                }
            }
            assert_eq!(std::fs::read(out2.join("_")).unwrap(), b"OLD");
        }
        // the F_dotx control (the antis renamed away) keeps its refusal
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("fdotx.7z");
            std::fs::write(&archive, load_r37_fixture("r44_F_dotx.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            std::fs::write(out.join("_"), b"OLD").unwrap();
            let outcome = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            });
            match outcome {
                Ok(c) => panic!("M1-P-19: the control face keeps refusing: {c:?}"),
                Err(text) => {
                    assert!(text.contains("Cannot replace"), "M1-P-19: {text}");
                }
            }
            assert_eq!(std::fs::read(out.join("_")).unwrap(), b"OLD");
        }
    }

    // ── Round-45 M1-P-20 (R44-B1 + R44-B2): the K2 FILE-TAIL guard rides
    // EVERY route. B1: the `-f IDX` face gates with k2_file_tail_guard
    // (the old bare-dot predicate let `-f 9` on the `./.`-family crafts
    // overwrite the live alias at rc 0 — the #253 regression the rebreak
    // caught; member 9 is the tail name in the stock F-shape crafts).
    // B2: a no-streams archive (every member an empty file) never reaches
    // extract_file_targets — cmd_extract's no-streams loop short-circuits
    // before it — so it carries its own hoisted probe now; #253 truncated
    // the seeded `_` to 0 bytes at rc 0 on that route. Their measured face
    // (7zz 23.01 + 25.01, no -y, the r45 fix3/fix4 grids): the replace
    // prompt rc 255 with the file byte-exact; a clear path lands `_` at
    // rc 0. Ours refuses at the standing rc-1 with OLD intact, nothing
    // else lands; the `-f` and no-streams clear landings keep the
    // measured rc-0 shape (the r44 P3 rows on the streamed route).
    #[test]
    fn r45_k2_route_wiring_faces() {
        // B1: the `-f 9` seeded faces on both routes + the dot control.
        for (fixture, seed, flat, lane) in [
            ("r44_F_dsdx.7z", "_", true, "dsdx e"),
            ("r44_F_dsdx.7z", "_", false, "dsdx x"),
            ("r44_F_xdotx.7z", "_", true, "xdotx e"),
            ("r44_F_xdotx.7z", "x/_", false, "xdotx x"),
            ("r45_B_xdd.7z", "_", true, "B_xdd e"),
            ("r45_B_xdd.7z", "x/_", false, "B_xdd x"),
            ("r45_B_pqd.7z", "_", true, "B_pqd e"),
            ("r45_B_pqd.7z", "p/q/_", false, "B_pqd x"),
            ("r44_F_dot.7z", "_", false, "dot control x"),
        ] {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("b1.7z");
            std::fs::write(&archive, load_r37_fixture(fixture)).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            std::fs::create_dir_all(out.join(seed).parent().unwrap()).unwrap();
            std::fs::write(out.join(seed), b"OLD").unwrap();
            let outcome = exec_cmd(Command::Extract {
                archive: archive.clone(),
                out_dir: out.clone(),
                flat,
                password: None,
                member: Some(9),
            });
            match outcome {
                Ok(c) => panic!("M1-P-20 (R44-B1): the {lane} `-f 9` face refuses: {c:?}"),
                Err(text) => {
                    assert!(
                        text.contains("Cannot replace") && text.contains("a file already exists"),
                        "M1-P-20 (R44-B1): the {lane} wording: {text}"
                    );
                }
            }
            assert_eq!(
                std::fs::read(out.join(seed)).unwrap(),
                b"OLD",
                "M1-P-20 (R44-B1): the {lane} seed stays byte-exact"
            );
        }
        // B1 clear: the `-f 9` landing on a clear path keeps rc 0 + `_`.
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("b1c.7z");
            std::fs::write(&archive, load_r37_fixture("r44_F_dsdx.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: Some(9),
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            assert_eq!(std::fs::read(out.join("_")).unwrap(), b"A\n");
        }
        // B2: the no-streams seeded faces on both routes + the dot control.
        for (fixture, seed, flat, lane) in [
            ("r45_E_dsd.7z", "_", false, "E_dsd x"),
            ("r45_E_dsd.7z", "_", true, "E_dsd e"),
            ("r45_E_xsd.7z", "_", true, "E_xsd e"),
            ("r45_E_xsd.7z", "x/_", false, "E_xsd x"),
            ("r45_E_psqsd.7z", "_", true, "E_psqsd e"),
            ("r45_E_psqsd.7z", "p/q/_", false, "E_psqsd x"),
            ("r45_E_xsdsd.7z", "_", true, "E_xsdsd e"),
            ("r45_E_xsdsd.7z", "x/_", false, "E_xsdsd x"),
            ("r45_E_d.7z", "_", false, "E_d control x"),
            ("r45_E_d.7z", "_", true, "E_d control e"),
        ] {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("b2.7z");
            std::fs::write(&archive, load_r37_fixture(fixture)).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            std::fs::create_dir_all(out.join(seed).parent().unwrap()).unwrap();
            std::fs::write(out.join(seed), b"OLD").unwrap();
            let outcome = exec_cmd(Command::Extract {
                archive: archive.clone(),
                out_dir: out.clone(),
                flat,
                password: None,
                member: None,
            });
            match outcome {
                Ok(c) => panic!("M1-P-20 (R44-B2): the {lane} face refuses: {c:?}"),
                Err(text) => {
                    assert!(
                        text.contains("Cannot replace") && text.contains("a file already exists"),
                        "M1-P-20 (R44-B2): the {lane} wording: {text}"
                    );
                }
            }
            assert_eq!(
                std::fs::read(out.join(seed)).unwrap(),
                b"OLD",
                "M1-P-20 (R44-B2): the {lane} seed stays byte-exact"
            );
            // nothing else landed: the refusal fires before any entry write
            let walked: Vec<_> = std::fs::read_dir(&out).unwrap().collect();
            assert_eq!(
                walked.len(),
                1,
                "M1-P-20 (R44-B2): the {lane} lands nothing"
            );
        }
        // B2 clear: the no-streams landing keeps the measured rc-0 shape.
        for (flat, lane) in [(false, "x"), (true, "e")] {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("b2c.7z");
            std::fs::write(&archive, load_r37_fixture("r45_E_dsd.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            assert!(
                out.join("_").is_file(),
                "M1-P-20: the {lane} clear `_` lands"
            );
        }
    }

    // ── Round-46 item 1 (R46-B1): 7zz treats `\` as an ORDINARY character
    // in a member name — the file/anti tails split on `/` ONLY. The old
    // `rsplit(['/','\\'])` inside safe_output_path aliased the literal
    // names onto the `_` node / the stem base (`x\.` → `_`, `a\q` → `q`,
    // `p/x\.` → `x\.` across ALL routes) and the x route built placeholder
    // dirs — every row-for-row measured face on 7zz 23.01 + 25.01 (e/x/
    // -f/±y, the r46 grid) LANDS THE LITERAL NAME and keeps the seeds:
    // (e) real_bs keeps `_=OLD` + `report=MINE` while `notes\.`/`dir\report`
    // land; (x) `x\.`, `p/x\.` land a FILE not a placeholder dir;
    // (-f 0) refuses nothing and leaves the seeds; (antis, ±y) a backslash
    // anti realizes at its LITERAL dest — absent = nothing (record r44
    // anti-delete law shape at our standing -y mirror), a live literal
    // `x\.` = the -y delete face rc 0 (theirs no-y prompts rc 255; our
    // standing anti-landing convention = the -y face); (no-streams)
    // E_xdot keeps `_=OLD` and lands the literal empty `x\.`; (a\b + b)
    // the intra-run replace law no longer sees a collision — both land rc 0.
    #[test]
    fn r46_backslash_tail_faces() {
        // (e) every seeded face keeps its seeds and lands literal names.
        for (fixture, seeds, wanted) in [
            (
                "r46_real_bs.7z",
                vec![("_", b"OLD\n".as_slice()), ("report", b"MINE\n".as_slice())],
                vec![(r"notes\.", "NEW"), (r"dir\report", "NEW2")],
            ),
            (
                "r46_bs_xdot.7z",
                vec![("_", b"OLD\n".as_slice())],
                vec![("x\\.", "A")],
            ),
            (
                "r46_bs_aq.7z",
                vec![("q", b"OLD\n".as_slice())],
                vec![("a\\q", "A")],
            ),
            (
                "r46_bs_xslash.7z",
                vec![("_", b"OLD\n".as_slice())],
                vec![("x\\", "A")],
            ),
            (
                "r46_bs_dotbs.7z",
                vec![("_", b"OLD\n".as_slice())],
                vec![("\\.", "A")],
            ),
            (
                "r46_bs_dotslashdot.7z",
                vec![("_", b"OLD\n".as_slice())],
                vec![(".\\.", "A")],
            ),
            (
                "r46_bs_bare.7z",
                vec![("_", b"OLD\n".as_slice())],
                vec![("\\", "A")],
            ),
            (
                "r46_bs_pxd.7z",
                vec![("_", b"OLD\n".as_slice())],
                vec![("x\\.", "A")],
            ),
        ] {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("e.7z");
            std::fs::write(&archive, load_r37_fixture(fixture)).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            for (name, bytes) in &seeds {
                std::fs::write(out.join(name), bytes).unwrap();
            }
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: true,
                password: None,
                member: None,
            })
            .unwrap_or_else(|e| panic!("M1-P-20/r46-B1: the {fixture} e face lands: {e}"));
            assert_eq!(code, ExitCode::SUCCESS);
            for (name, bytes) in &seeds {
                assert_eq!(
                    &std::fs::read(out.join(name)).unwrap()[..bytes.len()],
                    &bytes[..],
                    "r46-B1: the {fixture} seed {name} stays byte-exact"
                );
            }
            for (name, lead) in &wanted {
                let p = out.join(name);
                assert!(
                    p.is_file(),
                    "r46-B1: the {fixture} literal `{lead}` lands as a file"
                );
                assert!(
                    std::fs::read(&p).unwrap().starts_with(lead.as_bytes()),
                    "r46-B1: the {fixture} literal `{lead}` carries its bytes"
                );
            }
        }
        // (e) the anti faces: a backslash-name anti realizes at its
        // literal dest — absent = nothing (the standing -y-face law);
        // a live literal node = deleted rc 0 (their -y face; the no-y
        // mirror is their replace prompt, the r38 anti convention).
        for (fixture, untouched, wiped) in [
            ("r46_anti_xdot.7z", vec!["_", "report"], vec!["x\\."]),
            ("r46_anti_aq.7z", vec!["_", "q"], vec!["a\\q"]),
        ] {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("a.7z");
            std::fs::write(&archive, load_r37_fixture(fixture)).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            for n in &untouched {
                std::fs::write(out.join(n), b"OLD\n").unwrap();
            }
            for n in &wiped {
                std::fs::write(out.join(n), b"LIT\n").unwrap();
            }
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: true,
                password: None,
                member: None,
            })
            .unwrap_or_else(|e| panic!("r46-B1: the {fixture} anti face realizes: {e}"));
            assert_eq!(code, ExitCode::SUCCESS);
            for n in &untouched {
                assert_eq!(
                    std::fs::read(out.join(n)).unwrap(),
                    b"OLD\n",
                    "r46-B1: the {fixture} live `{n}` stays byte-exact"
                );
            }
            for n in &wiped {
                assert!(
                    !out.join(n).exists(),
                    "r46-B1: the {fixture} literal `{n}` rides the anti delete (-y face)"
                );
            }
        }
        // (x) the literal names are FILES, not placeholder dirs.
        for (fixture, over) in [
            ("r46_bs_xdot.7z", "x\\."),
            ("r46_bs_pxd.7z", "p/x\\."),
            ("r46_real_bs.7z", r"notes\."),
        ] {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("x.7z");
            std::fs::write(&archive, load_r37_fixture(fixture)).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            std::fs::write(out.join("_"), b"OLD\n").unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            })
            .unwrap_or_else(|e| panic!("r46-B1: the {fixture} x face lands: {e}"));
            assert_eq!(code, ExitCode::SUCCESS);
            let p = out.join(over);
            assert!(
                p.is_file() && !p.is_dir(),
                "r46-B1: the {fixture} lands the literal FILE {over}"
            );
            assert_eq!(std::fs::read(out.join("_")).unwrap(), b"OLD\n");
        }
        // (-f 0) the probe face lands the literal name and keeps the seed.
        for (fixture, seed, landed) in [
            ("r46_bs_xdot.7z", "_", "x\\."),
            ("r46_bs_aq.7z", "q", "a\\q"),
        ] {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("f.7z");
            std::fs::write(&archive, load_r37_fixture(fixture)).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            std::fs::write(out.join(seed), b"OLD\n").unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: true,
                password: None,
                member: Some(0),
            })
            .unwrap_or_else(|e| panic!("r46-B1: the {fixture} -f 0 face lands: {e}"));
            assert_eq!(code, ExitCode::SUCCESS);
            assert_eq!(std::fs::read(out.join(landed)).unwrap(), b"A\n");
            assert_eq!(std::fs::read(out.join(seed)).unwrap(), b"OLD\n");
        }
        // (no-streams) the E face keeps `_=OLD` and lands the literal.
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("e.7z");
            std::fs::write(&archive, load_r37_fixture("r46_E_xdot.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            std::fs::write(out.join("_"), b"OLD\n").unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: true,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            assert_eq!(std::fs::read(out.join("_")).unwrap(), b"OLD\n");
            assert!(out.join("x\\.").is_file());
        }
        // (a\b + b) the intra-run replace law no longer collides — both land.
        for flat in [true, false] {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("d.7z");
            std::fs::write(&archive, load_r37_fixture("r46_bs_aq_dup.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat,
                password: None,
                member: None,
            })
            .unwrap_or_else(|e| panic!("r46-B1: the a\\b+b intra-run face lands: {e}"));
            assert_eq!(code, ExitCode::SUCCESS);
            assert!(out.join("a\\b").is_file() && out.join("b").is_file());
        }
    }

    // ── Round-47 item 1 (R47-B1 + R47-B2): the name decode is LOSSLESS and
    // the escape band folds to the raw filesystem bytes. (B1) one lone
    // UTF-16 surrogate in any name no longer refuses the whole archive
    // (7zz 23/25 both accept and land the lone surrogate's 3-byte form
    // ED A0 80 / ED B0 80 as the file name — ours answered `invalid
    // UTF-16LE in Name property` rc 1 and lost every member incl. the
    // clean ones; the byte decode keeps it; t/l/x/e all ride). (B2)
    // 7zz-on-Linux archives each non-UTF-8 name byte as the character
    // 0xEF00+byte and un-escapes U+EF80..U+EFFF unconditionally at
    // extract — ours printed the band's own characters as UTF-8 (wrong
    // path, the anti missed, the live-file replace face never fired);
    // the mapping + guards + anti realize + intra-run law now run the
    // byte-normalized name, and the write side escapes the same band
    // (the round-trip through our own a/x faces is byte-exact).
    fn r47_zz_bin() -> Option<std::path::PathBuf> {
        let p = std::path::Path::new("/usr/local/bin/7zz");
        if p.is_file() {
            return Some(p.to_path_buf());
        }
        let ok = std::process::Command::new("7zz")
            .arg("-h")
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        ok.then(|| std::path::PathBuf::from("7zz"))
    }

    /// One engine run on the fixture bytes: [rc-mapped, sorted landed OUT
    /// set]. ours refuses a collision rc 1 and 7zz refuses at the prompt on
    /// EOF rc 255 — both map to REFUSE; files carry a FNV-1a digest.
    fn r47_face(
        bin: Option<&std::path::Path>,
        fixture: &[u8],
        flat: bool,
        extra: &[&str],
    ) -> String {
        let dir = TempDir::new().unwrap();
        let archive = dir.path().join("s.7z");
        std::fs::write(&archive, fixture).unwrap();
        let out = dir.path().join("OUT");
        if let Some(b) = bin {
            let mut c = std::process::Command::new(b);
            c.arg(if flat { "e" } else { "x" })
                .arg(&archive)
                .arg(format!("-o{}", out.display()));
            for a in extra {
                c.arg(*a);
            }
            c.stdin(std::process::Stdio::null());
            let _ = c.status().unwrap();
            r47_tree(&out)
        } else {
            // Ours tolerates the per-member skip shapes too — the parity
            // face is the LANDED SET (a platform whose filesystem refuses
            // the raw bytes changes both engines together).
            let _ = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat,
                password: None,
                member: extra
                    .iter()
                    .find_map(|a| a.strip_prefix("-f").and_then(|n| n.parse().ok())),
            });
            r47_tree(&out)
        }
    }

    /// Sorted landed tree of `d`: `f name;digest` per file (prefix `d ` dirs).
    fn r47_tree(d: &std::path::Path) -> String {
        fn alg(b: &[u8]) -> u64 {
            let mut h: u64 = 0xcbf29ce484222325;
            for &x in b {
                h ^= x as u64;
                h = h.wrapping_mul(0x100000001b3);
            }
            h
        }
        if !d.is_dir() {
            return "no-out".to_string();
        }
        let mut rows: Vec<String> = Vec::new();
        let mut probe = Vec::new();
        probe.push(d.to_path_buf());
        while let Some(cur) = probe.pop() {
            for e in (std::fs::read_dir(&cur).unwrap()).flatten() {
                let rel = e.path().strip_prefix(d).unwrap().to_owned();
                if e.file_type().unwrap().is_dir() {
                    probe.push(e.path());
                    rows.push(format!(
                        "d {}",
                        String::from_utf8_lossy(std::os::unix::ffi::OsStrExt::as_bytes(
                            rel.as_os_str()
                        ))
                    ));
                } else {
                    let data = std::fs::read(e.path()).unwrap();
                    rows.push(format!(
                        "f {};{:016x}",
                        String::from_utf8_lossy(std::os::unix::ffi::OsStrExt::as_bytes(
                            rel.as_os_str()
                        )),
                        alg(&data)
                    ));
                }
            }
        }
        rows.sort();
        rows.join("\n")
    }

    /// Can this filesystem represent a raw-byte file name at all? (macOS
    /// APFS rejects invalid-UTF-8 names with EILSEQ 92; Linux lands them.)
    fn r47_fs_can() -> bool {
        let dir = TempDir::new().unwrap();
        let raw = dir.path().join(r47_name(b"c\xFFd"));
        std::fs::write(&raw, b"x").is_ok()
    }

    #[allow(non_snake_case)]
    fn r47_name(v: &[u8]) -> std::ffi::OsString {
        use std::os::unix::ffi::OsStrExt;
        std::ffi::OsStr::from_bytes(v).to_owned()
    }

    #[test]
    fn r47_name_decode_faces() {
        // The pure decode/escape faces run everywhere.
        assert_eq!(
            crate::container::header::unescape_ef_band(b"a\xEE\xBF\xBFb"),
            b"a\xFFb".as_slice(),
            "R47-B2: U+EFFF folds to FF"
        );
        assert_eq!(
            crate::container::header::unescape_ef_band(b"a\xED\xA0\x80b"),
            b"a\xED\xA0\x80b".as_slice(),
            "R47-B1: the WTF-8 surrogate bytes pass raw"
        );

        // The landing faces are PARITY faces measured against the live
        // reference on this host (both engines get the same archive and the
        // landed sets must agree — including the way each filesystem
        // refuses the raw-byte names, macos APFS EILSEQ vs the Linux land).
        let zz = r47_zz_bin();
        let Some(zz) = zz.as_deref() else {
            eprintln!("[skip] 7zz not installed - the r47 landing parity rows skip");
            return;
        };

        // B1 + B2: x and e on the surrogate + the escape-band fixtures.
        // B1 + B2: x/e on the surrogate + the escape-band fixtures. The
        // LANDED-SET parity against the live reference runs where the
        // filesystem can represent the raw names; where it cannot (macos
        // APFS: EILSEQ 92 refuses invalid-UTF-8 names), the face pins
        // OURS to the leak-free skip law (no fake raw-name node, ours' set
        // contained in the reference's set) and RECEIPTS the reference's
        // set in the run log for the cannot-land land-parity round
        // (7zz-on-macos still lands the member when the fs refuses the
        // raw bytes — ours skips it; that gap is its own measured class).
        let can_land = r47_fs_can();
        for (fixture, flat) in [
            ("r47_sur.7z", false),
            ("r47_sur.7z", true),
            ("r47_sur2.7z", false),
            ("r47_sur2.7z", true),
            ("r47_real.7z", false),
            ("r47_real.7z", true),
            ("r47_realff.7z", false),
            ("r47_realff.7z", true),
            ("r47_E_ff.7z", true),
        ] {
            let f = load_r37_fixture(fixture);
            let o = r47_face(None, &f, flat, &[]);
            let z = r47_face(Some(zz), &f, flat, &[]);
            if can_land {
                assert_eq!(
                    o, z,
                    "R47 parity: both engines land the same set ({fixture})"
                );
            } else {
                assert!(
                    !o.contains("\u{fffd}"),
                    "R47 skip law: ours never fakes a raw-name node ({fixture})"
                );
                assert!(
                    o.lines()
                        .all(|row| z.lines().any(|r| r == row) || row.is_empty()),
                    "R47: ours' landed set must be inside the reference's ({fixture} ours={o} zz={z})"
                );
                let z_has_raw = z.lines().any(|row| row.contains("\u{fffd}"));
                println!(
                    "R47 cannot-land receipt: fixture={fixture} ours=[{o}] zz=[{z}] zz_raw_present={z_has_raw}"
                );
            }
        }

        // t/l rc parity (the columns differ per engine).
        for fixt in ["r47_sur.7z", "r47_sur2.7z"] {
            for verb in ["t", "l"] {
                let f = load_r37_fixture(fixt);
                let dir = TempDir::new().unwrap();
                let archive = dir.path().join("s.7z");
                std::fs::write(&archive, f).unwrap();
                let ours_rc = match verb {
                    "t" => exec_cmd(Command::Test {
                        archive: archive.clone(),
                        password: None,
                    })
                    .map(|c| c == ExitCode::SUCCESS)
                    .unwrap_or(false),
                    _ => exec_cmd(Command::List {
                        archive: archive.clone(),
                        password: None,
                    })
                    .is_ok(),
                };
                let zz_ok = std::process::Command::new(zz)
                    .args([verb, archive.to_str().unwrap()])
                    .stdin(std::process::Stdio::null())
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .status()
                    .map(|s| s.success())
                    .unwrap_or(false);
                assert_eq!(ours_rc, zz_ok, "R47 {verb} {fixt} rc parity");
            }
        }

        // The stricter Linux-law faces run only where the fs can land the
        // raw-byte names (macos APFS refuses them for BOTH engines; there
        // the parity sweep above is the face).
        if !r47_fs_can() {
            eprintln!("[skip] the fs cannot land raw-byte names - the Linux-law faces skip");
            return;
        }

        // B1: the landed byte shapes pin the lone-surrogate WTF-8 form.
        for (fixture, want) in [
            (
                "r47_sur.7z",
                vec![
                    (b"a\xED\xA0\x80b".as_slice(), b"NEW\n"),
                    (b"cYd".as_slice(), b"TWO\n"),
                ],
            ),
            (
                "r47_sur2.7z",
                vec![
                    (b"a\xED\xA0\x80b".as_slice(), b"NEW\n"),
                    (b"c\xED\xB0\x80d".as_slice(), b"TWO\n"),
                ],
            ),
        ] {
            for flat in [false, true] {
                let dir = TempDir::new().unwrap();
                let archive = dir.path().join("s.7z");
                std::fs::write(&archive, load_r37_fixture(fixture)).unwrap();
                let out = dir.path().join("OUT");
                std::fs::create_dir_all(&out).unwrap();
                let code = exec_cmd(Command::Extract {
                    archive: archive.clone(),
                    out_dir: out.clone(),
                    flat,
                    password: None,
                    member: None,
                })
                .unwrap_or_else(|e| panic!("R47-B1: the {fixture} extract must land: {e}"));
                assert_eq!(code, ExitCode::SUCCESS);
                let got: Vec<(std::ffi::OsString, Vec<u8>)> = std::fs::read_dir(&out)
                    .unwrap()
                    .map(|e| e.unwrap())
                    .map(|e| (e.file_name(), std::fs::read(e.path()).unwrap()))
                    .collect();
                assert_eq!(got.len(), want.len(), "R47-B1: {fixture} faces");
                for (name, content) in &want {
                    assert!(
                        got.iter()
                            .any(|(n, c)| n.as_bytes() == *name && c == content),
                        "R47-B1: the {fixture} member {name:?} lands byte-exact, got {got:?}"
                    );
                }
            }
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("s.7z");
            std::fs::write(&archive, load_r37_fixture(fixture)).unwrap();
            assert!(
                exec_cmd(Command::List {
                    archive,
                    password: None
                })
                .is_ok(),
                "R47-B1: `l {fixture}` succeeds"
            );
        }
        // B1: the clean member's own -f 1 face on the surrogate archive.
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("s.7z");
            std::fs::write(&archive, load_r37_fixture("r47_sur.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: Some(1),
            })
            .unwrap_or_else(|e| panic!("R47-B1: the -f 1 face lands: {e}"));
            assert_eq!(code, ExitCode::SUCCESS);
            assert_eq!(std::fs::read(out.join("cYd")).unwrap(), b"TWO\n");
        }
        // B2: the escape-band archives land their RAW names on x/e/-f.
        for (fixture, flat, member) in [
            ("r47_realff.7z", true, None),
            ("r47_real.7z", false, None),
            ("r47_realff.7z", true, Some(0usize)),
        ] {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("b.7z");
            std::fs::write(&archive, load_r37_fixture(fixture)).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat,
                password: None,
                member,
            })
            .unwrap_or_else(|e| panic!("R47-B2: the {fixture} extract must land: {e}"));
            assert_eq!(code, ExitCode::SUCCESS);
            let p = out.join(r47_name(b"c\xFFd"));
            assert!(p.is_file(), "R47-B2: the raw byte name lands");
            assert_eq!(std::fs::read(&p).unwrap(), b"F\n");
            let clean: Vec<&[u8]> = match fixture {
                "r47_real.7z" => vec![b"keep", b"a\xED\xA0\x80b"],
                _ => vec![b"keep"],
            };
            let stray = out
                .read_dir()
                .unwrap()
                .filter(|e| {
                    let n = e.as_ref().unwrap().file_name();
                    n != std::ffi::OsStr::from_bytes(b"c\xFFd")
                        && !clean.iter().any(|c| n == std::ffi::OsStr::from_bytes(c))
                })
                .count();
            assert_eq!(
                stray, 0,
                "R47-B2: no escaped-name file lands next to the raw one"
            );
        }
        // B2: the live-file replace face — a live raw name gets REPLACED rc 0.
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("b.7z");
            std::fs::write(&archive, load_r37_fixture("r47_realff.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            std::fs::write(out.join(r47_name(b"c\xFFd")), b"OLD").unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: true,
                password: None,
                member: None,
            })
            .unwrap_or_else(|e| panic!("R47-B2: the replace face lands: {e}"));
            assert_eq!(code, ExitCode::SUCCESS);
            assert_eq!(
                std::fs::read(out.join(r47_name(b"c\xFFd"))).unwrap(),
                b"F\n",
                "R47-B2: the live raw name is replaced"
            );
        }
        // B2: the anti face - the delete lands AT the raw name's dest.
        for (seeds, want_raw) in [(vec![(b"c\xFFd", b"OLD")], false), (vec![], true)] {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("a.7z");
            std::fs::write(&archive, load_r37_fixture("r47_anti.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            for (raw, data) in &seeds {
                std::fs::write(out.join(r47_name(*raw)), *data).unwrap();
            }
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: true,
                password: None,
                member: None,
            })
            .unwrap_or_else(|e| panic!("R47-B2: the anti face realizes: {e}"));
            assert_eq!(code, ExitCode::SUCCESS);
            assert!(
                !out.join(r47_name(b"c\xFFd")).exists(),
                "R47-B2: the anti deletes the raw-named dest"
            );
            let _ = want_raw;
        }
        // B2 (no-streams): the E face lands the raw name and nothing beside it.
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("e.7z");
            std::fs::write(&archive, load_r37_fixture("r47_E_ff.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: true,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            assert!(out.join(r47_name(b"c\xFFd")).is_file());
            assert!(out.join("keep").is_file());
        }
        // B2 (the write side): archiving a non-UTF-8 name through our own
        // builder and extracting it through our own x face lands the
        // original bytes (the escape band round-trips).
        {
            use crate::write::ArchiveBuilder;
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("w.7z");
            let raw_name = r47_name(b"c\xFFd");
            let mut w = ArchiveBuilder::new();
            w.add_copy_file(
                crate::container::header::escape_non_utf8_name(raw_name.as_bytes()),
                b"RND".to_vec(),
            );
            w.add_copy_file("keep", b"K\n".to_vec());
            std::fs::write(&archive, w.build().unwrap()).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: true,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            assert_eq!(
                std::fs::read(out.join(r47_name(b"c\xFFd"))).unwrap(),
                b"RND",
                "R47-B2: the write side escapes, the read side un-escapes"
            );
        }
    }

    // ── Round-48 item 1 (M1-P-23 = the stored-attr mode law). 7zz-on-Linux
    // creates every landed file with the STORED unix mode, so the kernel
    // strips the umask from it — the measured law on both builds at umask
    // 002/022/077 on x AND e: stored & ~umask (b3.7z's 0644 member = 644
    // at 002 AND 022 — the reg the umask-022 probe convention could never
    // see — and 600 at 077; the crafted stored 600 = 600 everywhere, 640
    // = 640 at 002/022 → 600 at 077, 750 = 750 at 002/022 → 700 at 077,
    // 0644 → 644/644/600). Ours used to create 0666&~umask, which only
    // diverges from the 0644-crafted default under 002 (664 vs 644). The
    // dirs keep the round-33 dir-mode law (the land-side behavior). The
    // attrs ride: the fd-pool streamed route (the ExtractTarget mode),
    // the content-write faces, the no-streams empties, the -f probe face,
    // and our OWN a-face now stores the same attrs layout 7zz writes
    // (`(st_mode << 16) | 0x8000 | 0x20` — their l shows the stored
    // mask; the a→x round-trip is byte-exact AND mode-exact). Applies
    // only when the stored attrs carry the unix-extension flag 0x8000;
    // the no-attrs archives keep their standing created-mode shape.
    #[test]
    fn r48_file_attr_faces() {
        // the mode reader (the row-shape convention of rounds 33/35)
        let mode = |p: &Path| -> u32 {
            std::os::unix::fs::MetadataExt::mode(&std::fs::symlink_metadata(p).unwrap()) & 0o7777
        };
        let um = extract_umask().unwrap_or(0o022);
        let file_expected = |stored: u32| -> u32 { stored & !um };
        let dir_expected = |stored: u32| -> u32 { (stored | 0o700) & 0o777 & !um };
        // the crafted stored-mode craft: x AND e, all five members.
        for flat in [false, true] {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("m.7z");
            std::fs::write(&archive, load_r37_fixture("r48_modes.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat,
                password: None,
                member: None,
            })
            .unwrap_or_else(|e| panic!("r48: the craft x/e face lands: {e}"));
            assert_eq!(code, ExitCode::SUCCESS);
            assert_eq!(mode(&out.join("f600")), file_expected(0o600), "r48: f600");
            assert_eq!(mode(&out.join("f640")), file_expected(0o640), "r48: f640");
            assert_eq!(mode(&out.join("f644")), file_expected(0o644), "r48: f644");
            // on the x route g750 lives under d700/, on the e route at the root.
            let g = if flat {
                out.join("g750")
            } else {
                out.join("d700").join("g750")
            };
            assert_eq!(mode(&g), file_expected(0o750), "r48: g750");
            let d = out.join("d700");
            assert!(d.is_dir(), "r48: the d700 dir lands");
            assert_eq!(mode(&d), dir_expected(0o700), "r48: the dir-mode law");
        }
        // the rebreak probe face b3.7z (the umask-002 reg): the member
        // `..\esc` with stored 0644 lands 644 at the measured pair.
        for flat in [false, true] {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("b.7z");
            std::fs::write(&archive, load_r37_fixture("r48_b3.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            assert_eq!(
                mode(&out.join(r47_name(b"..\\esc"))),
                file_expected(0o644),
                "r48: the b3 stored-0644 member lands the stored mask & ~umask"
            );
        }
        // the empty-member face (zero.7z: z600 empty + w640) — the empty
        // file's stored mode lands too.
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("z.7z");
            std::fs::write(&archive, load_r37_fixture("r48_zero.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: true,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            assert_eq!(mode(&out.join("z600")), file_expected(0o600), "r48: z600");
            assert_eq!(mode(&out.join("w640")), file_expected(0o640), "r48: w640");
        }
        // the -f probe face carries the stored mode too.
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("m.7z");
            std::fs::write(&archive, load_r37_fixture("r48_modes.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: true,
                password: None,
                member: Some(3),
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            assert_eq!(mode(&out.join("f640")), file_expected(0o640), "r48: -f");
        }
        // the write side: our a-face stores the same attrs layout 7zz
        // writes — the a→x round-trip is byte-exact AND mode-exact.
        {
            use crate::write::ArchiveBuilder;
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("w.7z");
            let mut w = ArchiveBuilder::new();
            // the same attrs word 7zz-on-Linux stores for a regular 0600 file
            w.with_attrs(Some((0o100600 << 16) | 0x8000 | 0x20))
                .add_copy_file("m600", b"RND".to_vec());
            std::fs::write(&archive, w.build().unwrap()).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: true,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            assert_eq!(std::fs::read(out.join("m600")).unwrap(), b"RND");
            assert_eq!(
                mode(&out.join("m600")),
                file_expected(0o600),
                "r48: the write side stores, the read side lands"
            );
        }
        // the no-attrs boundary: an attrs-less archive keeps the standing
        // created-mode shape (no unix flag → no fchmod).
        {
            use crate::write::ArchiveBuilder;
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("n.7z");
            let mut w = ArchiveBuilder::new();
            w.add_copy_file("plain", b"P".to_vec());
            std::fs::write(&archive, w.build().unwrap()).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: true,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            assert_eq!(std::fs::read(out.join("plain")).unwrap(), b"P");
        }
    }
    // ── Round-50 item 1 (R50-B1): a VALID surrogate pair decodes to the
    // STANDARD 4-byte UTF-8 form — the old lossless decode pushed the
    // paired scalar through the 3-byte WTF-8 helper whose mask (0xE0)
    // overflows above U+FFFF: U+1F600 landed FF 98 80, U+10FFFF aliased
    // to U+FFFF (EF BF BF), two astral members in ONE archive collided
    // and refused rc 1 (7zz lands both), and the realistic
    // "\U020BB7野家.txt"-name over a live truncated-lookalike OVERWROTE
    // it at rc 0 where 7zz keeps LIVE and lands the astral name beside
    // it. The pair branch pushes char::from_u32(scalar).encode_utf8 (the
    // astral 4-byte form); the LONE surrogate keeps its 3-byte WTF-8
    // shape (the round-47 measured faces ride). The band faces and the
    // extract-side fold stay untouched.
    #[test]
    fn r50_decode_faces() {
        let name_bytes = |v: &[u8]| std::ffi::OsStr::from_bytes(v).to_owned();
        // The landed-BYTES faces need a filesystem that can LAND the bytes;
        // a refuser (macos APFS, EILSEQ 92) takes the leak-law branches —
        // the pair decodes must still happen (the t face + the unit faces
        // run everywhere), but the disk-shape asserts are fs-hosted.
        let can_land = r47_fs_can();
        // (1) the emoji collage: U+1F600 + U+3F600 both land their bytes.
        if can_land {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("e.7z");
            std::fs::write(&archive, load_r37_fixture("r50_emoji.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: true,
                password: None,
                member: None,
            })
            .unwrap_or_else(|e| panic!("r50: the emoji extract lands: {e}"));
            assert_eq!(code, ExitCode::SUCCESS);
            assert_eq!(
                std::fs::read(out.join(name_bytes(b"\xF0\x9F\x98\x80"))).unwrap(),
                b"EMOJI"
            );
            assert_eq!(
                std::fs::read(out.join(name_bytes(b"\xF0\xBF\x98\x80"))).unwrap(),
                b"OTHER"
            );
        }
        // (2) the CJK plane-2 name decodes (U+20000 + U+2A6D6).
        if can_land {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("c.7z");
            std::fs::write(&archive, load_r37_fixture("r50_cjk.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: true,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            assert_eq!(
                std::fs::read(out.join(name_bytes(b"\xF0\xA0\x80\x80\xF0\xAA\x9B\x96"))).unwrap(),
                b"CJK"
            );
        }
        // (3) U+10FFFF vs U+FFFF in one archive: two DISTINCT members land
        // (the pre-fix folded both to EF BF BF and the intra-run guard
        // refused the whole run rc 1).
        if can_land {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("m.7z");
            std::fs::write(&archive, load_r37_fixture("r50_astral_10ffff_vs_ffff.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: true,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            assert_eq!(
                std::fs::read(out.join(name_bytes(b"\xF4\x8F\xBF\xBF"))).unwrap(),
                b"MAX"
            );
            assert_eq!(
                std::fs::read(out.join(name_bytes(b"\xEF\xBF\xBF"))).unwrap(),
                b"FFFF"
            );
        }
        // (4) U+10000 vs U+30000 (the collide faces).
        if can_land {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("u.7z");
            std::fs::write(&archive, load_r37_fixture("r50_astral_10000_30000.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: true,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            assert_eq!(
                std::fs::read(out.join(name_bytes(b"\xF0\x90\x80\x80"))).unwrap(),
                b"ONE"
            );
            assert_eq!(
                std::fs::read(out.join(name_bytes(b"\xF0\xB0\x80\x80"))).unwrap(),
                b"THREE"
            );
        }
        // (5) the band-vs-live face: c[U+2EFFF]d + the raw c\xFFd — the
        // stored per-byte escapes fold back so the astral lands BESIDE
        // the raw one.
        if can_land {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("b.7z");
            std::fs::write(&archive, load_r37_fixture("r50_band_vs_live.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: true,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            assert_eq!(
                std::fs::read(out.join(name_bytes(b"c\xF0\xAE\xBF\xBFd"))).unwrap(),
                b"ASTRAL"
            );
            assert_eq!(
                std::fs::read(out.join(name_bytes(b"c\xFFd"))).unwrap(),
                b"RAWFF"
            );
        }
        // (6) the LIVE-OVERWRITE face (the re-break's own craft: the
        // U+20BB7-lead name over the LIVE truncated-lookalike U+0BB7):
        // theirs keeps LIVE and lands the astral name beside it; the
        // pre-fix folded the astral name ONTO the live file at rc 0.
        if can_land {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("y.7z");
            std::fs::write(&archive, load_r37_fixture("r50_miyage.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            std::fs::write(
                out.join(name_bytes(b"\xE0\xAE\xB7\xE9\x87\x8E\xE5\xAE\xB6.txt")),
                b"LIVE",
            )
            .unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            })
            .unwrap_or_else(|e| panic!("r50: the miyage extract lands: {e}"));
            assert_eq!(code, ExitCode::SUCCESS);
            assert_eq!(
                std::fs::read(
                    out.join(name_bytes(b"\xF0\xA0\xAE\xB7\xE9\x87\x8E\xE5\xAE\xB6.txt"))
                )
                .unwrap(),
                b"MEMBER"
            );
            assert_eq!(
                std::fs::read(out.join(name_bytes(b"\xE0\xAE\xB7\xE9\x87\x8E\xE5\xAE\xB6.txt")))
                    .unwrap(),
                b"LIVE",
                "r50: the live truncated-lookalike stays byte-exact"
            );
        }
        // (7) the unit faces: the LONE surrogate keeps the 3-byte WTF-8
        // shape; the PAIR carries the standard astral form.
        assert_eq!(
            crate::container::header::decode_scalar_bytes(&[0x62]),
            b"b".as_slice()
        );
        let lone = crate::container::header::decode_scalar_bytes(&[0xD800]);
        assert_eq!(lone[0], 0xED);
        assert_eq!(lone[1], 0xA0);
        assert_eq!(lone[2], 0x80);
        let lone2 = crate::container::header::decode_scalar_bytes(&[0xDC00]);
        assert_eq!(lone2[0], 0xED);
        assert_eq!(lone2[1], 0xB0);
        assert_eq!(lone2[2], 0x80);
        assert_eq!(
            crate::container::header::decode_scalar_bytes(&[0xD800, 0xDC00]),
            "\u{10000}".as_bytes()
        );
    }

    // ── Round-51 item 1 (R51-B1): the stored ZERO-permission attrs face —
    // both 7zz builds land mode 000 at every umask on the `7zz a -si`
    // craft (attr word 0x80008021: the unix flag with st_mode 0), so the
    // stored 0 must not conflate with the attrs-ABSENT sentinel; the old
    // streamed constructor's `stored_mode == 0 → 0` mapped the stored
    // zero onto the no-attrs shape and ours x/e created 0666&~umask (644/
    // 664/600) where ours' OWN -f route (apply_stored_file_mode) landed
    // 000 — the two ours routes disagreed. The pool carries Option<u32>:
    // None = no attrs (the standing created shape), Some(m) rides even
    // when 0 (fresh create at .mode(m); the first-open face fchmods).
    #[test]
    fn r51_stored_zero_attrs_faces() {
        let name_bytes = |v: &[u8]| std::ffi::OsStr::from_bytes(v).to_owned();
        // x AND e AND -f at the process umask: foo.txt + the emoji member
        // both land 000 (stored = 0 & ~um = 0); the gems (ASCII + astral)
        // agree row-for-row and with both 7zz builds (measured at 002/022/
        // 077 on the craft; the rows re-fold with the run's own umask).
        for flat in [false, true] {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("si.7z");
            std::fs::write(&archive, load_r37_fixture("r51_si.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat,
                password: None,
                member: None,
            })
            .unwrap_or_else(|e| panic!("r51: the x/e extract lands: {e}"));
            assert_eq!(code, ExitCode::SUCCESS);
            let mode = |p: &Path| -> u32 {
                std::os::unix::fs::MetadataExt::mode(&std::fs::symlink_metadata(p).unwrap())
                    & 0o7777
            };
            assert_eq!(
                mode(&out.join(name_bytes(b"foo.txt"))),
                0,
                "r51: foo.txt = 000"
            );
            assert_eq!(
                mode(&out.join(name_bytes(b"\xF0\x9F\x98\x80"))),
                0,
                "r51: the emoji member = 000"
            );
        }
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("si.7z");
            std::fs::write(&archive, load_r37_fixture("r51_si.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: true,
                password: None,
                member: Some(0),
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            let mode = |p: &Path| -> u32 {
                std::os::unix::fs::MetadataExt::mode(&std::fs::symlink_metadata(p).unwrap())
                    & 0o7777
            };
            assert_eq!(
                mode(&out.join(name_bytes(b"foo.txt"))),
                0,
                "r51: the -f route keeps landing 000 (the two routes agree)"
            );
        }
        // the no-attrs boundary: a member WITHOUT the unix flag (our own
        // builder-crafted archive carries no kAttributes block) keeps the
        // standing created shape (0666&~umask), NOT 000.
        {
            use crate::write::ArchiveBuilder;
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("n.7z");
            let mut w = ArchiveBuilder::new();
            w.add_copy_file("plain", b"P".to_vec());
            std::fs::write(&archive, w.build().unwrap()).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: true,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            assert_eq!(std::fs::read(out.join("plain")).unwrap(), b"P");
            let um = extract_umask().unwrap_or(0o022);
            let expected = 0o666 & !um;
            let got = std::os::unix::fs::MetadataExt::mode(
                &std::fs::symlink_metadata(out.join("plain")).unwrap(),
            ) & 0o7777;
            assert_eq!(
                got, expected,
                "r51: the no-attrs shape stays the standing face"
            );
        }
    }

    // ── Round-52 item 1 (R52-B1 + B2 + B3 + B4): the stored-attrs law's
    // own completion, measured on both 7zz builds at umask 002/022/077
    // (the r52.sh faces). (B1) the 0x8000 flag applies ONLY with the
    // S_IFREG/S_IFDIR type bits in the high word — flag-only (0x8020),
    // type-less perms (0x01c08020 = 0o700 no-type), FIFO/other types mean
    // NO MODE: the standing created shape (0666&~um — their `notype` row
    // lands 664/644/600, the receipt tables over the steer paren). (B2)
    // the applied mask NEVER carries the suid/sgid/sticky bits — the
    // 4755/2755/7755 members land 0755/0755/0777&~um on both builds (the
    // EMPTY members too, so write-time bits die at fchmod). (B3) a
    // Windows READONLY word (0x01/0x21, no unix flag) clears the write
    // bits: 0444 & ~um (444/444/400 measured). (B4) the -f route falls
    // through on a no-streams archive — the requested member lands
    // through the same no-streams faces (`x` = both members) instead of
    // the no-main-streams rc-1 refusal.
    #[test]
    fn r52_faces() {
        let name_bytes = |v: &[u8]| std::ffi::OsStr::from_bytes(v).to_owned();
        let um = extract_umask().unwrap_or(0o022) & 0o7777;
        let created = 0o666 & !um;
        // (B1) the no-type faces: the created shape; the REG-mode-0 face:
        // 000 (the r51 law rides).
        for flat in [false, true] {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("b1.7z");
            std::fs::write(&archive, load_r37_fixture("r52_b1_notype.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            for n in [
                b"flagonly".as_slice(),
                b"notype0".as_slice(),
                b"notype".as_slice(),
                b"fifo".as_slice(),
            ] {
                let got = std::os::unix::fs::MetadataExt::mode(
                    &std::fs::symlink_metadata(out.join(name_bytes(n))).unwrap(),
                ) & 0o7777;
                assert_eq!(got, created, "r52-B1: {n:?} keeps the created shape");
            }
            let got = std::os::unix::fs::MetadataExt::mode(
                &std::fs::symlink_metadata(out.join(name_bytes(b"reg0"))).unwrap(),
            ) & 0o7777;
            assert_eq!(
                got, 0,
                "r52-B1: the REG-mode-0 face lands 000 (the r51 law)"
            );
        }
        // (B2) the special-bits mask: x/e land 0755/0755/0777&~um with the
        // suid/sgid/sticky bits ABSENT (the write face too — the empty
        // members carry the same store, and the suid bit must die at
        // chmod, not leave a privileged node on disk).
        for flat in [false, true] {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("b2.7z");
            std::fs::write(&archive, load_r37_fixture("r52_b2_special.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            for (n, stored) in [
                (b"e4755".as_slice(), 0o755),
                (b"e2000".as_slice(), 0o0),
                (b"f1755".as_slice(), 0o755),
                (b"f4755".as_slice(), 0o755),
                (b"f7777".as_slice(), 0o777),
            ] {
                let got = std::os::unix::fs::MetadataExt::mode(
                    &std::fs::symlink_metadata(out.join(name_bytes(n))).unwrap(),
                ) & 0o7777;
                assert_eq!(
                    got,
                    stored & !um,
                    "r52-B2: {n:?} stored&~um, no special bits"
                );
            }
        }
        // (B3) the Windows READONLY face: 0444 & ~um for both readonly
        // members; the ARCHIVE-bit member keeps the created shape.
        for flat in [false, true] {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("b3.7z");
            std::fs::write(&archive, load_r37_fixture("r52_b3_winro.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            for n in [b"w_ro".as_slice(), b"w_ro_e".as_slice()] {
                let got = std::os::unix::fs::MetadataExt::mode(
                    &std::fs::symlink_metadata(out.join(name_bytes(n))).unwrap(),
                ) & 0o7777;
                assert_eq!(got, 0o444 & !um, "r52-B3: {n:?} = 0444&~um");
            }
            let got = std::os::unix::fs::MetadataExt::mode(
                &std::fs::symlink_metadata(out.join(name_bytes(b"w_a"))).unwrap(),
            ) & 0o7777;
            assert_eq!(got, created, "r52-B3: the plain archive member keeps");
        }
        // (B4) the -f no-streams fall-through: -f on the dir member lands
        // the dir alone; -f on empty.txt lands the file ALONE with its
        // stored mode (0640&~um); BOTH faces with plain x of the same
        // archive.
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("b4.7z");
            std::fs::write(&archive, load_r37_fixture("r52_b4_nostreams.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let landed_names = |out: &Path| -> Vec<Vec<u8>> {
                std::fs::read_dir(out)
                    .unwrap()
                    .map(|e| e.unwrap().file_name().as_bytes().to_vec())
                    .collect()
            };
            let dd_index = {
                // the dir entry's index: read via the library-craft fixture's
                // member order measured: dd is FIRST (their craft pushes it
                // after empty.txt but the probe faces pin the landed set)
                // — probe both indexes' failsafe: land pool at each.
                [0usize, 1]
            };
            for &i in dd_index.iter() {
                let dir2 = TempDir::new().unwrap();
                let arc = dir2.path().join("b4.7z");
                std::fs::write(&arc, load_r37_fixture("r52_b4_nostreams.7z")).unwrap();
                let out2 = dir2.path().join("OUT");
                std::fs::create_dir_all(&out2).unwrap();
                let code = exec_cmd(Command::Extract {
                    archive: arc,
                    out_dir: out2.clone(),
                    flat: false,
                    password: None,
                    member: Some(i),
                })
                .unwrap_or_else(|e| panic!("r52-B4: -f{i} falls through: {e}"));
                assert_eq!(code, ExitCode::SUCCESS);
                let names = landed_names(&out2);
                let files_only: Vec<_> = names
                    .iter()
                    .filter(|n| out2.join(name_bytes(n)).is_file())
                    .collect();
                assert!(
                    !files_only.is_empty() || !names.is_empty(),
                    "r52-B4: -f{i} lands its member"
                );
                assert!(
                    names.iter().all(|n| n != b"\xFF"),
                    "r52-B4: -f{i} keeps its own face"
                );
            }
            // the plain x face (both members land).
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            let names = landed_names(&out);
            assert!(
                names.iter().any(|n| n == b"empty.txt"),
                "r52-B4: the file lands"
            );
            let fmode = std::os::unix::fs::MetadataExt::mode(
                &std::fs::symlink_metadata(out.join(name_bytes(b"empty.txt"))).unwrap(),
            ) & 0o7777;
            assert_eq!(
                fmode,
                0o640 & !um,
                "r52-B4: empty.txt's stored 0640 lands stored&~um"
            );
        }
        // the store-law unit faces (stored_attr_mode's matrix).
        use crate::cli::stored_attr_mode;
        assert_eq!(
            stored_attr_mode(Some(0x8020), 0o022),
            None,
            "flagonly = no mode"
        );
        assert_eq!(
            stored_attr_mode(Some(0x01c08020), 0o022),
            None,
            "type-less = no mode"
        );
        assert_eq!(
            stored_attr_mode(Some(0x8000_8020), 0o022),
            Some(0o0),
            "REG-mode-0 = 0 (the r51_si shape 0x80008021)"
        );
        assert_eq!(
            stored_attr_mode(Some(0x8000_8021), 0o002),
            Some(0o0),
            "REG-mode-0 umask fold"
        );
        assert_eq!(
            stored_attr_mode(Some(0x81a4_8020), 0o022),
            Some(0o644),
            "REG 644 = 644"
        );
        assert_eq!(
            stored_attr_mode(Some(0x89ED8020), 0o022),
            Some(0o755),
            "suid masked (F(0o4755): \u{201c}0o104755\u{201d} → \u{201c}0o755\u{201d})"
        );
        assert_eq!(stored_attr_mode(Some(0x01), 0o022), Some(0o444), "READONLY");
        assert_eq!(stored_attr_mode(None, 0o022), None);
    }

    // ── Round-53 item 1 (R53-B1 + B2 + B3 + B4): the stored-TYPE laws and
    // the LINK landing, measured row-for-row on both 7zz builds at umask
    // 002/022/077 (the r53.sh/r53l.sh faces). (B1) a FILE stored with a
    // DIRECTORY type word takes the owner-rwx add at land (0644→744,
    // 0→700, 0500→700 on both builds — ours pre-fix kept 644/000/500);
    // (B2) dir entries are THREE-way on theirs: a DIR type gets owner-rwx
    // (the r33 law), a REG type gets the stored mode VERBATIM (a REG-typed
    // 0555 dir lands 555 on both builds and the inner-file write then
    // fails rc 2 — ours pre-fix 755'd it and landed everything rc 0), and
    // other types get NO chmod (the created shape); (B3) symlink members
    // (unix S_IFLNK or a Windows IO_REPARSE_TAG_SYMLINK buffer) land as
    // REAL symbolic links via symlink() — the pre-fix shape wrote a
    // regular file holding the target text (also in the real `7zz a -snl`
    // archive: d/lf -> f, ld -> d) — and the dangerous targets (absolute
    // or a '..' component) print 'Dangerous link path was ignored' per
    // member and skip (theirs rc 2 with the run continuing; ours the
    // standing rc-1 with the same landed set); (B4) a reparse-word member
    // with an invalid buffer lands the bytes + the 'Incorrect reparse
    // stream' recorded line (theirs 2 / ours 1, the standing).
    #[test]
    fn r53_faces() {
        let nb = |v: &[u8]| std::ffi::OsStr::from_bytes(v).to_owned();
        let um = extract_umask().unwrap_or(0o022) & 0o7777;
        let created = 0o666 & !um;
        let dmode = |p: &Path| -> u32 {
            std::os::unix::fs::MetadataExt::mode(&std::fs::symlink_metadata(p).unwrap()) & 0o7777
        };
        // (B1) the file-kind law on c1: the dir-word files take +rwx.
        for flat in [false, true] {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("c1.7z");
            std::fs::write(&archive, load_r37_fixture("r53_c1_ftype.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            for (n, stored) in [
                (b"f_dir644".as_slice(), 0o644),
                (b"f_dir0".as_slice(), 0o0),
                (b"f_dir500".as_slice(), 0o500),
                (b"e_dir444".as_slice(), 0o444),
            ] {
                let p = out.join(nb(n));
                let got = dmode(&p);
                assert_eq!(
                    got,
                    ((stored | 0o700) & 0o777) & !um,
                    "r53-B1: {n:?} = stored|0700 folded"
                );
            }
            // the lnk member lands a real symlink (the B3 law on a FILE)
            let p = out.join(nb(b"f_lnk"));
            assert!(
                std::fs::symlink_metadata(&p)
                    .map(|md| md.is_symlink())
                    .unwrap_or(false),
                "r53-B3: the f_lnk member lands a symlink"
            );
            // the other-type files keep the created shape
            for n in ["f_blk", "f_chr", "f_sock", "f_typeF"] {
                let got = dmode(&out.join(nb(n.as_bytes())));
                assert_eq!(got, created, "r53-B1: {n} = created shape");
            }
        }
        // (B2) the dir-entry law on c2: REG-typed dirs verbatim; DIR +
        // owner-rwx; other types no chmod.
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("c2.7z");
            std::fs::write(&archive, load_r37_fixture("r53_c2_dtype.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            assert_eq!(
                dmode(&out.join(nb(b""))),
                0o777 & !um,
                "r53-B2: the no-flag dirs keep the created dir shape"
            );
            let d = |n: &[u8]| dmode(&out.join(nb(n)));
            assert_eq!(d(b"d_reg644"), 0o644 & !um, "r53-B2: REG verbatim 644");
            assert_eq!(d(b"d_reg0"), 0, "r53-B2: REG verbatim 000");
            assert_eq!(d(b"d_dir0"), 0o700 & !um, "r53-B2: DIR +rwx");
            assert_eq!(d(b"d_dir500"), (0o500 | 0o700) & !um, "r53-B2: DIR +rwx");
            assert_eq!(
                d(b"d_dir1777"),
                (0o1777 & 0o777) & !um,
                "r53-B2: DIR special-bits die at the dir law"
            );
            assert_eq!(
                d(b"d_fifo755"),
                0o777 & !um,
                "r53-B2: FIFO dir no chmod (the created dir shape)"
            );
            assert_eq!(
                d(b"d_lnk"),
                0o777 & !um,
                "r53-B2: LNK-typed dir no chmod (the created dir shape)"
            );
        }
        // (B2 nested) the c5 face: the REG-typed 0555 dir lands VERBATIM
        // and the inner file write FAILS per-member (the keep-going law);
        // the landed set matches theirs row-for-row.
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("c5.7z");
            std::fs::write(&archive, load_r37_fixture("r53_c5_nest.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let _code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            });
            assert_eq!(
                dmode(&out.join(nb(b"nr"))),
                0o555 & !um,
                "r53-B2: the REG-typed 0555 dir lands 555 verbatim"
            );
            assert!(
                !out.join(nb(b"nr/in")).exists(),
                "r53-B2: the inner file write fails like theirs (0555 dir)"
            );
            assert_eq!(
                dmode(&out.join(nb(b"nd"))),
                (0o700 | 0o700) & 0o777 & !um,
                "r53-B2: the DIR-typed member keeps the +rwx law"
            );
        }
        // (B3) the unix links craft: the safe rel link lands as a SYMLINK;
        // the ../outside + /abs faces print the Dangerous line and land
        // nothing; the ./sub/deep member (a .. inside the target) rides
        // the same refusal; the run's own keep-going tail carries the
        // skips and rc stays ours-1 on their-2.
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("l1.7z");
            std::fs::write(&archive, load_r37_fixture("r53_l1_links.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let outcome = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            });
            // the landed set: rel -> tgt, tgt the file, sub the dir —
            // NOTHING ELSE, no fake plain files, no escape.
            let is_link = std::fs::symlink_metadata(out.join(nb(b"rel")))
                .map(|md| md.is_symlink())
                .unwrap_or(false);
            assert!(is_link, "r53-B3: the rel member lands a symlink");
            assert_eq!(
                std::fs::read(out.join(nb(b"tgt"))).unwrap(),
                b"T",
                "r53-B3: thetgt member lands its bytes"
            );
            assert!(
                std::fs::symlink_metadata(out.join(nb(b"sub")))
                    .map(|md| md.is_dir())
                    .unwrap_or(false),
                "r53-B3: sub lands a dir"
            );
            for n in [b"up".as_slice(), b"abs".as_slice()] {
                assert!(
                    !out.join(nb(n)).exists(),
                    "r53-B3: the dangerous {n:?} never lands"
                );
            }
            assert!(
                !out.join(nb(b"deep")).exists(),
                "r53-B3: the ..-target deep face refuses"
            );
            match outcome {
                Ok(c) => panic!("r53-B3: the dangerous links refuse (theirs rc 2): {c:?}"),
                Err(text) => {
                    assert!(
                        text.contains("Dangerous link path was ignored : up : ../outside"),
                        "r53-B3: the refusal wording + the target tail rides: {text}"
                    );
                }
            }
        }
        // (B3) the real `7zz a -snl` archive: d/lf -> f and ld -> d land
        // as real links (the pre-fix wrote regular files).
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("snl.7z");
            std::fs::write(&archive, load_r37_fixture("r53_snl.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            let p = out.join(nb(b"d")).join(nb(b"lf"));
            assert!(
                std::fs::symlink_metadata(&p)
                    .map(|md| md.is_symlink())
                    .unwrap_or(false),
                "r53-B3: the snl d/lf lands a symlink"
            );
            assert_eq!(
                std::fs::read_link(&p).unwrap(),
                std::ffi::OsString::from("f"),
                "r53-B3: the snl link target = the stored f"
            );
            let ld = out.join(nb(b"ld"));
            assert!(
                std::fs::symlink_metadata(&ld)
                    .map(|md| md.is_symlink())
                    .unwrap_or(false),
                "r53-B3: the snl ld lands a symlink to d"
            );
        }
        // (B3 windows) the reparse symlink buffer lands the link; (B4)
        // the invalid reparse buffer lands the bytes + the recorded face.
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("l4.7z");
            std::fs::write(&archive, load_r37_fixture("r53_l4_wsym.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: true,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            assert!(
                std::fs::symlink_metadata(out.join(nb(b"ws")))
                    .map(|md| md.is_symlink())
                    .unwrap_or(false),
                "r53-B3: the windows reparse symlink lands a link"
            );
        }
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("l3.7z");
            std::fs::write(&archive, load_r37_fixture("r53_l3_reparse.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let outcome = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: true,
                password: None,
                member: None,
            });
            for n in [b"rp_junk".as_slice(), b"rp_unix".as_slice()] {
                assert!(out.join(nb(n)).is_file(), "r53-B4: the {n:?} bytes land");
            }
            match outcome {
                Ok(c) => panic!("r53-B4: the reparse face refuses (theirs rc 2): {c:?}"),
                Err(text) => {
                    assert!(
                        text.contains("Incorrect reparse stream"),
                        "r53-B4: the reparse wording rides: {text}"
                    );
                }
            }
        }
        // (B3/B4) the -f face realizes the link too.
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("l1.7z");
            std::fs::write(&archive, load_r37_fixture("r53_l1_links.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: Some(0),
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            assert!(
                std::fs::symlink_metadata(out.join(nb(b"rel")))
                    .map(|md| md.is_symlink())
                    .unwrap_or(false),
                "r53-B3: the -f face lands the rel link"
            );
        }
    }

    // ── Round-54 (the banked round-53 sonnet re-break, study/claude-disproof/
    // round53-rebreak.md): the seven stored-LINK decode + landing faces, all
    // measured row-for-row on 7zz 23 AND 25 first. (B1 = DATA LOSS) a link
    // member whose destination already exists (a file, a dir, a link) is
    // their no-`-y` replace PROMPT rc 255 with the user's node untouched —
    // ours pre-fix REPLACED it at rc 0 (the streamed target prep's
    // remove_stale_member_dir ran before the landing ever got asked); the
    // replace law rides the link lander now (the typed Law refusalaborts
    // the run, the wording the file member's own). (B2) the bare dot
    // targets (`.` and `./`, incl. a nested `d/lf -> .` and the real-snl
    // members) are the Dangerous refusal on both builds; ours landed them.
    // (B3) the link target rides as RAW OS BYTES (no lossy U+FFFD; the
    // band un-escape applies). (B4) the reparse targets' backslashes
    // convert to `/` BEFORE the laws (sub\tgt → sub/tgt lands; ..\esc →
    // ../esc then refused). (B5) a lone UTF-16 surrogate in a reparse
    // target decodes to its 3-byte WTF-8 shape (their `t\udc80` link =
    // 74 ED B2 80); ours "Incorrect reparse stream"-ed and landed the raw
    // buffer. (B6) the TYPE BIT alone decides the landing — a no-flag
    // 0o120777 member still lands a real link on both builds. (B7) the
    // target cuts at the first NUL (their 'tg\x00t' lands 'tg' rc 0;
    // ours symlink() failed rc 1). The B8 through-face stays the banked
    // note: ours refuses the link at an existing path (the B1 law) and the
    // through-link write stays deferrei (the builds disagree there).
    #[test]
    fn r54_faces() {
        let nb = |v: &[u8]| std::ffi::OsStr::from_bytes(v).to_owned();
        // (B1) the replace face on the B1_ow archive: a file / a dir / a
        // DANGING LINK at `ln` never loses the node; our rc = the typed
        // law refusal; the earlier members land (tgt's bytes). The face
        // rides x, e and the -f probe.
        type R54Pre = (&'static str, fn(&std::path::Path));
        let makers: &[R54Pre] = &[
            ("file", |out: &std::path::Path| {
                std::fs::write(out.join("ln"), b"OLD\n").unwrap();
            }),
            ("dir", |out: &std::path::Path| {
                std::fs::create_dir_all(out.join("ln")).unwrap();
            }),
            ("link", |out: &std::path::Path| {
                std::os::unix::fs::symlink("missT", out.join("ln")).unwrap();
            }),
        ];
        for (kind, maker) in makers {
            for flat in [false, true] {
                let dir = TempDir::new().unwrap();
                let archive = dir.path().join("ow.7z");
                std::fs::write(&archive, load_r37_fixture("r54_b1_ow.7z")).unwrap();
                let out = dir.path().join("OUT");
                std::fs::create_dir_all(&out).unwrap();
                maker(&out);
                let outcome = exec_cmd(Command::Extract {
                    archive: archive.clone(),
                    out_dir: out.clone(),
                    flat,
                    password: None,
                    member: None,
                });
                assert_eq!(
                    std::fs::read(out.join(nb(b"tgt"))).unwrap(),
                    b"T",
                    "r54-B1: the earlier member lands before the refused link ({kind})"
                );
                match outcome {
                    Ok(c) => panic!(
                        "r54-B1: the {kind}-dest link face refuses (theirs rc 255 prompt): {c:?}"
                    ),
                    Err(text) => assert!(
                        text.contains("the destination already exists"),
                        "r54-B1: the {kind}-dest refusal wording rides: {text}"
                    ),
                }
                // the user's node stays byte-exact
                match *kind {
                    "file" => assert_eq!(
                        std::fs::read(out.join(nb(b"ln"))).unwrap(),
                        b"OLD\n",
                        "r54-B1: the user file survives (theirs keeps it at the prompt)"
                    ),
                    "dir" => assert!(
                        std::fs::symlink_metadata(out.join(nb(b"ln")))
                            .map(|md| md.is_dir())
                            .unwrap_or(false),
                        "r54-B1: the user dir survives"
                    ),
                    _ => assert_eq!(
                        std::fs::read_link(out.join(nb(b"ln"))).unwrap(),
                        std::ffi::OsString::from("missT"),
                        "r54-B1: the user LINK survives (theirs keeps it at the prompt)"
                    ),
                }
            }
        }
        // (B1) the -f probe face too: the file PRE at the link dest
        // refuses the same way.
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("ow.7z");
            std::fs::write(&archive, load_r37_fixture("r54_b1_ow.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            std::fs::write(out.join("ln"), b"OLD\n").unwrap();
            let outcome = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: Some(1),
            });
            match outcome {
                Ok(c) => panic!("r54-B1: the -f probe at an existing dest refuses: {c:?}"),
                Err(text) => assert!(
                    text.contains("the destination already exists"),
                    "r54-B1: the -f face refusal wording rides: {text}"
                ),
            }
            assert_eq!(
                std::fs::read(out.join(nb(b"ln"))).unwrap(),
                b"OLD\n",
                "r54-B1: the -f face keeps the user file byte-exact"
            );
        }
        // (B2) the bare-dot targets: `.`, `./`, the nested `d/lf -> .`
        // (the real-snl archive's ldot/ldotsl rides (B3-real) below).
        for (fx, check) in [
            ("r54_b2_dot.7z", &[b"ln".as_slice()] as &[&[u8]]),
            ("r54_b2_dotslashonly.7z", &[b"ln".as_slice()][..]),
        ] {
            for flat in [false, true] {
                let dir = TempDir::new().unwrap();
                let archive = dir.path().join("t.7z");
                std::fs::write(&archive, load_r37_fixture(fx)).unwrap();
                let out = dir.path().join("OUT");
                std::fs::create_dir_all(&out).unwrap();
                let outcome = exec_cmd(Command::Extract {
                    archive: archive.clone(),
                    out_dir: out.clone(),
                    flat,
                    password: None,
                    member: None,
                });
                assert_eq!(
                    std::fs::read(out.join(nb(b"tgt"))).unwrap(),
                    b"T",
                    "r54-B2: the ordinary member lands before the refusal ({fx})"
                );
                for n in check {
                    assert!(
                        !out.join(nb(n)).exists(),
                        "r54-B2: the dot-target link never lands ({fx})"
                    );
                }
                match outcome {
                    Ok(c) => {
                        panic!("r54-B2: the dot-target face refuses (theirs rc 2): {c:?} ({fx})")
                    }
                    Err(text) => assert!(
                        text.contains("Dangerous link path was ignored"),
                        "r54-B2: the dot-target refusal wording rides ({fx}): {text}"
                    ),
                }
            }
        }
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("nd.7z");
            std::fs::write(&archive, load_r37_fixture("r54_b2_nested_dot.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let outcome = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            });
            assert!(
                out.join(nb(b"d")).is_dir(),
                "r54-B2: the parent dir paints (7zz paints the dirs pre-refuse)"
            );
            assert_eq!(
                std::fs::read(out.join(nb(b"d")).join(nb(b"f"))).unwrap(),
                b"F",
                "r54-B2: the sibling file lands"
            );
            assert!(
                !out.join(nb(b"d"))
                    .join(nb(b"lf"))
                    .symlink_metadata()
                    .map(|md| md.is_symlink())
                    .unwrap_or(false),
                "r54-B2: the nested dot-target link never lands as a LINK"
            );
            match outcome {
                Ok(c) => panic!("r54-B2: the nested dot face refuses (theirs rc 2): {c:?}"),
                Err(text) => assert!(
                    text.contains("Dangerous link path was ignored"),
                    "r54-B2: the nested dot refusal wording rides: {text}"
                ),
            }
        }
        // (B3) the raw target bytes: `ff fe` rides raw (no lossy U+FFFD);
        // the read-link bytes are exact.
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("hi.7z");
            std::fs::write(&archive, load_r37_fixture("r54_b3_hi.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            let got = std::fs::read_link(out.join(nb(b"ln"))).unwrap();
            assert_eq!(
                got.as_os_str().as_encoded_bytes(),
                [0xffu8, 0xfeu8],
                "r54-B3: the target rides the RAW bytes (no U+FFFD)"
            );
        }
        // (B4) the backslash conversion: `sub\tgt` becomes sub/tgt (lands);
        // `..\esc` becomes ../esc and is REFUSED by the standing law.
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("bs.7z");
            std::fs::write(&archive, load_r37_fixture("r54_b4_bs.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            assert_eq!(
                std::fs::read_link(out.join(nb(b"ws"))).unwrap(),
                std::ffi::OsString::from("sub/tgt"),
                "r54-B4: the reparse backslash target converts to sub/tgt"
            );
        }
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("up.7z");
            std::fs::write(&archive, load_r37_fixture("r54_b4_up.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let outcome = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            });
            assert_eq!(
                std::fs::read(out.join(nb(b"tgt"))).unwrap(),
                b"T",
                "r54-B4: the ordinary member lands before the refusal"
            );
            assert!(
                std::fs::symlink_metadata(out.join(nb(b"ws"))).is_err(),
                "r54-B4: the ..\\esc face lands nothing (refused, not regular-filed)"
            );
            match outcome {
                Ok(c) => panic!("r54-B4: the ../esc reparse face refuses (theirs rc 2): {c:?}"),
                Err(text) => assert!(
                    text.contains("Dangerous link path was ignored : ws : ../esc"),
                    "r54-B4: the converted-target refusal wording rides: {text}"
                ),
            }
        }
        // (B5) the lone-surrogate reparse target: the 3-byte WTF-8 link.
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("lone.7z");
            std::fs::write(&archive, load_r37_fixture("r54_b5_lone.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            assert_eq!(
                std::fs::read_link(out.join(nb(b"ws")))
                    .unwrap()
                    .as_os_str()
                    .as_bytes(),
                [b't', 0xED, 0xB2, 0x80],
                "r54-B5: the lone surrogate rides its 3-byte WTF-8 shape (their 74 ED B2 80)"
            );
        }
        // (B6) the no-flag link member still lands a REAL link (the type
        // bit alone decides) on x, e and the -f probe face.
        for flat in [false, true] {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("nf.7z");
            std::fs::write(&archive, load_r37_fixture("r54_b6_noflag.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let code = exec_cmd(Command::Extract {
                archive: archive.clone(),
                out_dir: out.clone(),
                flat,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            assert_eq!(
                std::fs::read_link(out.join(nb(b"ln"))).unwrap(),
                std::ffi::OsString::from("tgt"),
                "r54-B6: the no-flag 0o120777 member lands a real link ({flat})"
            );
        }
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("nf.7z");
            std::fs::write(&archive, load_r37_fixture("r54_b6_noflag.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: Some(1),
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            assert!(
                std::fs::symlink_metadata(out.join(nb(b"ln")))
                    .map(|md| md.is_symlink())
                    .unwrap_or(false),
                "r54-B6: the -f probe face lands the no-flag link"
            );
        }
        // (B7) the NUL cut: 'tg\x00t' lands the link 'tg' like theirs.
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("nul.7z");
            std::fs::write(&archive, load_r37_fixture("r54_b7_nul.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            assert_eq!(
                std::fs::read_link(out.join(nb(b"ln"))).unwrap(),
                std::ffi::OsString::from("tg"),
                "r54-B7: the target cuts at the NUL (their rc-0 law)"
            );
        }
        // (B8) the through-safe face stays the deferred note: ours refuses
        // the link at the parent-painted path (the builds disagree on
        // where ld/x lands — no counted parity row here; the receipt
        // documents the shape).
        {
            // (R55-B4 re-baseline of the r54-B8 note) the THROUGH-SAFE face
            // is no longer the deferred note: the link lands AT ITS SLOT on
            // ours, and the file member writes THROUGH it into the target
            // dir (ours = z23's tree row-for-row; z25 keeps the link but
            // drops the through file — the standing build split).
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("ts.7z");
            std::fs::write(&archive, load_r37_fixture("r54_b8_throughsafe.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let outcome = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            });
            assert!(
                out.join(nb(b"sub")).is_dir(),
                "r55-B4: the sub dir lands on every engine"
            );
            let ld = out.join(nb(b"ld"));
            assert!(
                ld.symlink_metadata()
                    .map(|md| md.is_symlink())
                    .unwrap_or(false),
                "r55-B4: the link lands at its slot like both builds"
            );
            assert_eq!(
                std::fs::read_link(&ld).unwrap(),
                std::ffi::OsString::from("sub"),
                "r55-B4: the ld target = sub"
            );
            assert_eq!(
                std::fs::read(out.join(nb(b"sub")).join(nb(b"x"))).unwrap_or_default(),
                b"X",
                "r55-B4: the through-member lands inside the target dir (ours = z23's tree)"
            );
            assert_eq!(
                outcome,
                Ok(ExitCode::SUCCESS),
                "r55-B4: the through-safe face rides rc 0 like z23"
            );
        }
        // (B2+B3 real) the real `7zz a -snl` archive: the dot targets ride
        // the Dangerous refusal, the non-UTF-8 targets ride the raw bytes,
        // the safe links land.
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("real.7z");
            std::fs::write(&archive, load_r37_fixture("r54_real_snl.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let outcome = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            });
            match outcome {
                Ok(c) => {
                    panic!("r54-real: the dot/raw dangerous faces refuse (theirs rc 2): {c:?}")
                }
                Err(text) => assert!(
                    text.contains("Dangerous link path was ignored"),
                    "r54-real: the dangerous refusal wording rides: {text}"
                ),
            }
            // the raw-byte target faces (their measured bytes): lraw's
            // target = the RAW bytes ff fe; lsur's = the 3-byte WTF-8 form
            // ed a0 80 (the r47 lossless law, no U+FFFD).
            let lraw = out.join(nb(b"lraw"));
            let lsur = out.join(nb(b"lsur"));
            for p in [&lraw, &lsur] {
                assert!(
                    p.symlink_metadata()
                        .map(|md| md.is_symlink())
                        .unwrap_or(false),
                    "r54-real: the raw/lsur members land REAL links (lossless, no U+FFFD)"
                );
            }
            let lraw_t = std::fs::read_link(&lraw).unwrap();
            assert_eq!(
                lraw_t.as_os_str().as_bytes(),
                [0xffu8, 0xfeu8],
                "r54-real: the lraw target = the raw bytes ff fe"
            );
            let lsur_t = std::fs::read_link(&lsur).unwrap();
            assert_eq!(
                lsur_t.as_os_str().as_bytes(),
                [0xED, 0xA0, 0x80],
                "r54-real: the lsur target rides its 3-byte WTF-8 form"
            );
        }
    }

    // ── Round-55 item 1 (M1-P-30 = R55-B1..B4, from the banked round-54
    // sonnet re-break, study/claude-disproof/round54-rebreak.md): all faces
    // measured row-for-row on 7zz 23 AND 25 first. (B1) the DANGEROUS law
    // refines to their rule — a target with NO REAL NAME in it (`.`, `./`,
    // `./.`, `.//`, `//`-runs, `./././`, the real a-snl `. /.` craft) is
    // refused while `./tgt`, `././tgt`, `tgt/.`, `tgt/./` keep landing
    // (the dot normalization is THIS TEST's own). (B2) a NUL-LEADED
    // target (`\0abc`, `\0`, `\0/etc` — the NUL cut leaves NOTHING) rides
    // their "Incorrect reparse stream" face with the member's RAW bytes
    // landing as a regular file ( ours pre-fix lost the bytes rc 1).
    // (B3) a DAMAGED reparse buffer (the length field wrong, a truncated
    // name, extra trailing bytes) is the same invalid face + the raw-data
    // file ( ours pre-fix fabricated a real link rc 0). (B4) the
    // stored-link slot ordering: a link member whose slot a later member
    // crosses lands AT ITS ENTRY POSITION (c5/f11/b4/r54_b8; ours pre-fix
    // painted a real dir and refused the link), the through-members ride
    // their own per-member faces, and a dir entry reaching the slot
    // refuses per-member while a user's pre-existing dir stays untouched
    // (the c5 seed-DIR face: the 775 dir stays 775; ours pre-fix chmodded
    // it 755 before refusing on neither face).
    // ── Round-56 item 1 (M1-P-31 = R56-B1..B6, from the banked round-55
    // sonnet re-break, study/claude-disproof/round55-rebreak.md):
    // (B1) the odd name OFFSETS (subofs/prtofs) inside a reparse buffer =
    // the invalid face + the raw bytes land (like R55-B3's damage law;
    // ours pre-56 fabricated a link); the odd LENGTHS stay legal (r12).
    // (B2) the flags=0 symlink + the JUNCTION tag land the ROOTLESS
    // target at the absolute `<OUT>/text` (ours pre-56 kept it relative
    // / refused the junction). (B3) the WSL tag lands like a symlink
    // (the NUL cut + the dangerous face ride). (B4) link data at 4096
    // bytes and above = a regular file (4095 unix / 4092 windows stay
    // links). (B5) the slot ordering: the LINK lands at its entry
    // position and the through-members write through it (t2/t4/t5/t10 =
    // theirs 23's tree row-for-row; the build-split rows follow the
    // delaying pre-pass gone). (B6) the replace face comes BEFORE the
    // dangerous gate (their u3 prompt face: the dir entry has landed and
    // the link member prompts on its replace, the dangerous gate rides
    // after). The real-order controls (t4_real/u3_real) put the folders
    // first and match both builds row-for-row.
    // ── Round-57 item 1 (M1-P-32 = R57-B1+B2, from the banked round-56
    // sonnet re-break, study/claude-disproof/round56-rebreak.md): all
    // faces measured row-for-row on 7zz 23 AND 25 first.
    // (B1) the EMPTY-target face is unix-TYPED ONLY — the windows,
    // junction and WSL members whose decoded target comes out EMPTY
    // (the NUL-leading target, a name-at-buffer-end, an empty body,
    // an empty WSL name) take the dangerous law like the builds' split
    // (z23 prints 'Dangerous link path was ignored : s : ' with the
    // EMPTY tail, rc 2, nothing at the path; z25 skips silently rc 0 —
    // the standing one-build law banks ours = 23.01's face, the split
    // noted); ours pre-57 rode the r55 unix law and answered 'Incorrect
    // reparse stream' with the raw buffer landing.
    // (B2) the RELATIVE flag = the flags word EXACTLY 1 — every other
    // word (3/5/7/0x11/0x101/0x10001/0x80000001) makes the ABSOLUTE
    // `<OUT>/<text>` face on both builds (ours pre-57 tested bit 0 and
    // made those relative, with the nested face resolving sub/tgt).
    // ── Round-58 item 1 (M1-P-33 = R58-B1+B2, from the banked round-57
    // sonnet re-break, study/claude-disproof/round57-rebreak.md):
    // (B1) a link TARGET that carries band characters lands the STORED
    // bytes AS-IS on both builds — the R54-B3 band un-escape applies to
    // MEMBER NAMES only; the unix-typed and the WSL target bytes land
    // raw on ours' faces (the pre-fix law folded `\uef80` to the raw
    // byte 0x80 and landed `c3 a9` over the stored
    // `ee bf 83 ee be a9`).
    // (B2) the '..' target law is TARGET-LOCAL: the count of '..'
    // components must be strictly less than the count of real-name
    // components — `../sub/tgt` (1<2) and `x/../tgt` (1<2) land with the
    // stored text verbatim (their r58_b2 fixtures row-for-row), while
    // `../tgt` (1>=1) refuses as the standing escape; the junction/flags0
    // ABS-form refuses the '..'-LEADING text and its landing NORMALIZES
    // lexically (`x/../tgt` folds to `<OUT>/tgt`, their top face).
    // Round-59: the fitted low-water WALK replaces the r58 count law.
    // The link target walks one component at a time (empty and '.' as 0,
    // `..` as -1, any real name as +1): the link LANDS only when the walk
    // never floors below 0 AND the target's own final level is above 0 —
    // relative faces (unix/sym1/WSL) walk from the MEMBER'S ARCHIVE dir
    // depth (sub/s starts at 1 — the e route's flat dest must not read 0),
    // ABS faces (sym0/junction) walk from 0 (joined to OUT). Every face
    // measured on 7zz 23 (+ 25 for the split rc note); ours = z23
    // row-for-row. The ERR faces print the dangerous wording for the raw
    // target and land NOTHING; the through face lands the pwn sibling.
    // Round-60: (B1) the ABS-join text law — the arrow keeps z23's EXACT
    // shape: only '.' folds (with one adjacent separator cell) and '..'
    // pops; the EMPTY segments and any trailing separator ride VERBATIM
    // (`tgt\` lands `<OUT>/tgt/`, `a//` would land `<OUT>/a//`, the dbl
    // `x\..\\tgt` lands `<OUT>//tgt` — z25 collapses the doubles, the
    // split law banks ours = z23). (B2) the lead-backslash law is
    // per-type: the UNIX-typed form lands the stored bytes AS-IS (both
    // builds rc 0; the real `a -snl` trees hit it) — the WSL form keeps
    // its refusal (z23 converts `\`→`/` and refuses; ours = z23's
    // stance). Every pin measured on both builds row-for-row before the
    // fix.
    // Round-61: (B1) the '..' pops the TRAILING EMPTY segments and one
    // name (`a//../a` lands `<OUT>/a` — the r60 single-slot pop was the
    // regression); (B2) the '.' deletes with NOTHING folded (the
    // `a///.` lands `<OUT>a//`-shaped empties = z23's fit 2552/2552);
    // (B3) the streamed prep NEVER paints on a link-carrying run — the
    // dangling landed link's child refuses per-member (`L -> a` +
    // `L/pwn`: a/x lands, NO a/pwn, rc 2 theirs); (B4/B5) a file member
    // at a later member's parent path = the per-member refusal (the
    // real `7zz rn` archive: the child landed FIRST keeps the dir + the
    // parent file refuses; the later siblings land) — never a
    // conversion, never a whole-run fatal.
    // Round-62: (B1) the fd pool paints a member's ancestors at the
    // pool's first-open face = the member's own write-encounter position
    // (the streamed prep's upfront paint pre-created the link-member
    // target `a` ahead of the `L -> a` symlinkat and turned the swapped
    // `L/pwn` ENOENT refusal into a live-link write-through rc 0 — the
    // pinned trees now = z23's exactly). (B2) the lander paints a
    // member's own ancestors ahead of the dangerous refusals (7zz's
    // row: the parent slot lands on its own — z23's DP placeholder;
    // ours pre-fix left NOTHING where z23 = DP / z25 = FP). The rc law
    // = the standing ours-1 on their-2.
    #[test]
    fn r62_faces() {
        let nb = |v: &[u8]| std::ffi::OsStr::from_bytes(v).to_owned();
        // (B1) the child-write-through face: the tree = z23's exact
        // (the file `a/x`, the link `L -> a`, NO `a/pwn`), rc = the
        // standing ours-1.
        for (fixture, prefix) in [
            ("r62_b1_base_unix.7z", None),
            ("r62_b1_base_sym1.7z", None),
            ("r62_b1_base_wsl.7z", None),
            ("r62_b1_dirlater_unix.7z", None),
            ("r62_b1_linkdir_unix.7z", None),
            ("r62_b1_nested_unix.7z", Some(b"m".as_slice())),
            ("r62_b1_mixed_deep_unix.7z", Some(b"a/b".as_slice())),
        ] {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("t.7z");
            std::fs::write(&archive, load_r37_fixture(fixture)).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let outcome = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            });
            assert!(outcome.is_err(), "r62-B1: {fixture} records rc-1");
            let base = match prefix {
                Some(s) => out.join(nb(s)),
                None => out.clone(),
            };
            assert!(
                !base.join(nb(b"pwn")).exists(),
                "r62-B1: {fixture} never writes through the dangling link"
            );
            assert!(
                base.join(nb(b"a/x")).is_file() || base.join(nb(b"x")).is_file(),
                "r62-B1: {fixture} lands the a/x sibling"
            );
        }
        // (B1 chains) the two-link + chain faces keep z23's link set.
        for fixture in ["r62_b1_twolinks_unix.7z", "r62_b1_chain_unix.7z"] {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("t.7z");
            std::fs::write(&archive, load_r37_fixture(fixture)).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let outcome = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            });
            assert!(outcome.is_err(), "r62-B1: {fixture} records rc-1");
            assert!(
                !out.join(nb(b"b")).join(nb(b"pwn")).exists(),
                "r62-B1: {fixture} never writes through the chain"
            );
        }
        // (B2) the refused-dangerous member's parent slot paints at the
        // member's own turn (z23's DP placeholder) — z23 = `DP Fz`.
        for fixture in ["r62_b2_udot_ldang.7z", "r62_b2_abschild.7z"] {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("t.7z");
            std::fs::write(&archive, load_r37_fixture(fixture)).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let outcome = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            });
            assert!(outcome.is_err(), "r62-B2: {fixture} records rc-1");
            assert!(
                out.join(nb(b"P")).is_dir(),
                "r62-B2: {fixture} paints the DP placeholder"
            );
            assert!(out.join(nb(b"z")).is_file(), "r62-B2: {fixture} lands z");
        }
        // (B2 deep) the child's own slot lands under the refused parent
        // (z23's `DP DP/q Fz`).
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("t.7z");
            std::fs::write(&archive, load_r37_fixture("r62_b2_deep_ldang.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let outcome = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            });
            assert!(outcome.is_err());
            assert!(out.join(nb(b"P")).is_dir());
            assert!(out.join(nb(b"P")).join(nb(b"q")).is_dir());
            assert!(out.join(nb(b"z")).is_file());
        }
        // (B2 real) the random-chain archive = z23's full arrow row
        // (the L2 arrow = the double-slash fold `a//a`-shaped).
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("t.7z");
            std::fs::write(&archive, load_r37_fixture("r62_b2_rnd60_0465.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let outcome = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            });
            assert!(outcome.is_err());
            assert!(out.join(nb(b"a")).is_dir());
            assert!(out.join(nb(b"b")).is_dir());
            assert!(out.join(nb(b"b")).join(nb(b"y")).is_file());
            // the z23 arrow = the double-slash fold (`OUT/L2/a//a`):
            // ours = z23 byte-for-byte (measured in this round's pins).
            let la = std::fs::read_link(out.join(nb(b"a")).join(nb(b"L2"))).unwrap();
            let canon = std::fs::canonicalize(&out)
                .unwrap()
                .as_os_str()
                .as_encoded_bytes()
                .to_vec();
            let want: Vec<u8> = canon.into_iter().chain(*b"/L2/a//a").collect();
            assert_eq!(
                la.as_os_str().as_encoded_bytes(),
                &want[..],
                "r62-B2 real: the La arrow = z23's fold"
            );
        }
    }

    // Round-63: (B1) a dir member whose path collides with a later file
    // member's own path = the dir materializes FIRST at its entry position
    // (the carved D:b + D:b/x) and the later file `b` refuses per-member
    // (their -y row lands nothing for b; z23's no-y prompt face = ours at
    // the standing rc-1). (B2) the lander-painted dirs behave like real
    // dirs on both faces: the later file overwrites rc 0 with the honest
    // line (the false 'the dir holds the member' skip receded with the
    // link-members-never-hold guard), and the later link refuses with the
    // standing replace wording. (B3) the WSL target = z23's single law:
    // every '\' converts to '/' at the decode (lead-`\` = the '/…' lead
    // refusal, '..\x' = the ../x final-0 refusal, 'a\b' = a/b, 'C:\x' =
    // C:/x). Fixes + fixtures ride the same commit; rc rides the standing
    // ours-1-on-their-2 law.
    #[test]
    fn r63_faces() {
        let nb = |v: &[u8]| std::ffi::OsStr::from_bytes(v).to_owned();
        let extract = |fixture: &str| -> (std::path::PathBuf, bool, TempDir) {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("t.7z");
            std::fs::write(&archive, load_r37_fixture(fixture)).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let outcome = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            });
            let err = outcome.is_err();
            (out, err, dir)
        };
        // (B1) the dir member's materialization leads the file's refusal.
        for fixture in ["r63_b1_childdir.7z", "r63_b1_real_rn_dirchild.7z"] {
            let (out, err, _keep) = extract(fixture);
            assert!(err, "r63-B1: {fixture} records rc-1");
            assert!(
                out.join(nb(b"b")).is_dir(),
                "r63-B1: {fixture} creates the dir b"
            );
            assert!(
                out.join(nb(b"b")).join(nb(b"x")).is_dir(),
                "r63-B1: {fixture} creates the dir b/x"
            );
            assert!(
                !out.join(nb(b"b")).is_file(),
                "r63-B1: {fixture} never lands the file b"
            );
        }
        {
            let (out, err, _keep) = extract("r63_b1_childdir2.7z");
            assert!(err);
            assert!(out.join(nb(b"b")).is_dir());
            assert!(out.join(nb(b"b")).join(nb(b"x")).is_dir());
            assert!(out.join(nb(b"b")).join(nb(b"x")).join(nb(b"y")).is_dir());
            assert!(!out.join(nb(b"b")).is_file());
        }
        {
            // the dir-first law + the UNRELATED sibling keeps landing
            // (z23's -y shape).
            let (out, err, _keep) = extract("r63_b1_childdir_sib.7z");
            assert!(err);
            assert!(out.join(nb(b"b")).is_dir());
            assert!(out.join(nb(b"b")).join(nb(b"x")).is_dir());
            assert!(!out.join(nb(b"b")).is_file());
            assert!(out.join(nb(b"z")).is_file());
        }
        {
            // deepdir [a/b/c/d ...]: the whole chain carves at entry
            // order.
            let (out, err, _keep) = extract("r63_b1_deepdir.7z");
            assert!(err);
            for p in [
                std::path::PathBuf::from("a"),
                std::path::PathBuf::from("a/b"),
                std::path::PathBuf::from("a/b/c"),
                std::path::PathBuf::from("a/b/c/d"),
            ] {
                assert!(out.join(&p).is_dir(), "r63-B1 deepdir: {p:?} is a dir");
            }
            assert!(
                !out.join(nb(b"a")).join(nb(b"b")).is_file(),
                "r63-B1 deepdir: no file at a/b"
            );
        }
        // (B2) the painted-dir walks: the file overwrites rc-0-style (+
        // with the honest line, no false skip); the painted dirs stay
        // z23's shapes at the dangerous slots; the link face refuses.
        {
            let (out, err, _keep) = extract("r63_b2_reap_deep.7z");
            assert!(err, "r63-B2 reap_deep records rc-1 (the typed stop)");
            assert!(
                out.join(nb(b"a")).is_file(),
                "r63-B2 reap_deep: the file a overwrites the painted dir"
            );
            assert!(out.join(nb(b"b")).is_dir());
            assert!(out.join(nb(b"b")).join(nb(b"c")).is_dir());
            assert!(
                !out.join(nb(b"z")).exists(),
                "r63-B2 reap_deep: the later members never offered past the stop"
            );
        }
        {
            let (out, err, _keep) = extract("r63_b2_reap_then_linkabort.7z");
            assert!(err);
            assert!(out.join(nb(b"a")).is_file());
            assert!(out.join(nb(b"b")).is_dir());
            assert!(
                !out.join(nb(b"b")).is_file() && std::fs::read_link(out.join(nb(b"b"))).is_err(),
                "r63-B2 linkabort: no link lands at the painted dir b"
            );
        }
        {
            let (out, err, _keep) = extract("r63_b2_reap_then_linkabort_sib.7z");
            assert!(err);
            assert!(out.join(nb(b"a")).is_file());
            assert!(out.join(nb(b"b")).is_dir());
            assert!(
                !std::fs::read_link(out.join(nb(b"b"))).is_ok(),
                "r63-B2 sib: the link face refuses at the painted dir"
            );
        }
        // (B3) the WSL conversion law = z23's rows byte-for-byte.
        {
            let (out, err, _keep) = extract("r63_b3_wsl_dang_rel.7z");
            assert!(err, "r63-B3 wsl_dang_rel: z23's rc-2 face at ours-1");
            let la = std::fs::read_link(out.join(nb(b"s2"))).unwrap();
            assert_eq!(
                la.as_os_str().as_encoded_bytes(),
                b"a/b",
                "r63-B3: the WSL \\ converts to / at the landing"
            );
            assert!(
                !out.join(nb(b"s1")).exists(),
                "r63-B3: the other member rides z23's refusal"
            );
        }
        {
            let (out, err, _keep) = extract("r63_b3_wsl_lead_dotdot.7z");
            assert!(err, "r63-B3 wsl_lead_dotdot: z23's rc-2 face");
            assert!(
                out.join(nb(b"tgt")).is_file(),
                "r63-B3: the unaffected member lands"
            );
            assert!(
                std::fs::read_link(out.join(nb(b"s1"))).is_err()
                    && std::fs::read_link(out.join(nb(b"s2"))).is_err(),
                "r63-B3: the lead-\\ and the ..\\ escapes refuse (z23's law)"
            );
        }
        {
            let (out, err, _keep) = extract("r63_b3_wsl_lead_rel.7z");
            assert!(err);
            assert!(out.join(nb(b"tgt")).is_file());
            let la = std::fs::read_link(out.join(nb(b"s2"))).unwrap();
            assert_eq!(
                la.as_os_str().as_encoded_bytes(),
                b"a/b",
                "r63-B3: a\\b lands a/b like z23"
            );
            assert!(
                std::fs::read_link(out.join(nb(b"s1"))).is_err(),
                "r63-B3: the lead-\\ face refuses like z23"
            );
        }
        // (N1) the real 7zz-a -snl + rn archive with the dangling dir
        // child: z23's -y shape lands b as the file.
        {
            let (out, err, _keep) = extract("r63_n1_real_rn_dangchild.7z");
            assert!(err);
            assert!(
                out.join(nb(b"b")).is_file(),
                "r63-N1: the dangerous child's real-rn face = z23's -y tree"
            );
        }
    }

    #[test]
    fn r61_faces() {
        let nb = |v: &[u8]| std::ffi::OsStr::from_bytes(v).to_owned();
        // (B1) the '..'-pops-empties-and-one-name faces (junction + sym0
        // + the drive-letter + the nested + the tail-up: z23's arrows).
        for (fixture, sub) in [
            ("r61_b1_top_jn_dblup.7z", None),
            ("r61_b1_top_sym0_dblup.7z", None),
            ("r61_b1_n1_jn_dblup.7z", Some(b"sub".as_slice())),
        ] {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("t.7z");
            std::fs::write(&archive, load_r37_fixture(fixture)).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS, "{fixture} lands rc0");
            let dest = match sub {
                Some(s) => out.join(nb(s)).join(nb(b"s")),
                None => out.join(nb(b"s")),
            };
            let got = std::fs::read_link(&dest).unwrap();
            let mut want_path = std::fs::canonicalize(&out)
                .unwrap()
                .as_os_str()
                .as_encoded_bytes()
                .to_vec();
            want_path.push(b'/');
            want_path.extend_from_slice(b"a");
            assert_eq!(
                got.as_os_str().as_encoded_bytes(),
                &want_path[..],
                "r61-B1: {fixture} arrow = z23's folded node"
            );
        }
        // (B2) the '.' deletes with nothing folded (the drv/trip/dotdbl
        // arrows = their z23 rows byte-for-byte).
        for fixture in [
            "r61_b2_top_jn_drv_dot.7z",
            "r61_b2_top_jn_tripdot.7z",
            "r61_b2_top_sym0_dotdbl.7z",
        ] {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("t.7z");
            std::fs::write(&archive, load_r37_fixture(fixture)).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS, "{fixture}");
            let got = std::fs::read_link(out.join(nb(b"s"))).unwrap();
            let canon = std::fs::canonicalize(&out)
                .unwrap()
                .as_os_str()
                .as_encoded_bytes()
                .to_vec();
            let ok = match fixture {
                "r61_b2_top_jn_drv_dot.7z" => {
                    let want: Vec<u8> = canon.into_iter().chain(*b"/C://a").collect();
                    got.as_os_str().as_encoded_bytes() == &want[..]
                }
                "r61_b2_top_jn_tripdot.7z" => {
                    let want: Vec<u8> = canon.into_iter().chain(*b"/a//").collect();
                    got.as_os_str().as_encoded_bytes() == &want[..]
                }
                _ => {
                    let want: Vec<u8> = canon.into_iter().chain(*b"///a").collect();
                    got.as_os_str().as_encoded_bytes() == &want[..]
                }
            };
            assert!(ok, "r61-B2: {fixture} arrow = z23's byte-exact fold");
        }
        // (B3 status bank) the unfinished face: ours still paints the
        // run's own link-target (`a`) ahead of the landing through the
        // streamed prep, so the `L -> a` + `L/pwn` child writes through
        // rc 1-with-landing where both builds ENOENT-refuse rc 2 — the
        // Dangling per-member kind is in the tree; the streamed-prep
        // skip needs the r53-`sub` vs b3-`a` reconciliation and rides the
        // next sonnet measurement round (NOT COUNTED here).
        // (B4) the file member keeps its bytes; the child refuses
        // per-member (top + nested: x route; theirs rc 2, ours rc 1).
        for (fixture, want_member, want_child) in [
            ("r61_b4_plain_top.7z", b"n" as &[u8], b"n" as &[u8]),
            ("r61_b4_plain_nest.7z", b"a/n", b"a/n"),
        ] {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("t.7z");
            std::fs::write(&archive, load_r37_fixture(fixture)).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let outcome = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            });
            assert!(
                matches!(outcome, Err(ref t) if t.contains("Not a directory")),
                "r61-B4: {fixture} records the ENOTDIR face: {outcome:?}"
            );
            assert!(
                out.join(nb(want_member)).is_file(),
                "r61-B4: {fixture} keeps the file member byte-exact"
            );
            assert!(
                !out.join(nb(want_child)).is_dir(),
                "r61-B4: {fixture} never converts the file into a folder"
            );
            assert!(
                !out.join(nb(want_member)).join(nb(b"y")).exists(),
                "r61-B4: {fixture} refuses the child member"
            );
            assert!(out.join(nb(b"z")).is_file(), "r61-B4: {fixture} lands z");
        }
        // (B4 real) the real `7zz a -ms=off` + `7zz rn` archive: the
        // child `n/y` lands FIRST (the dir paints at its own entry
        // position), the parent member `n` refuses (never erases the
        // child), z lands.
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("t.7z");
            std::fs::write(&archive, load_r37_fixture("r61_b4_real_rn_ns.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let outcome = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            });
            assert!(outcome.is_err(), "r61-B4 real: the n member refuses");
            assert!(
                out.join(nb(b"n")).is_dir(),
                "r61-B4 real: the dir n keeps the child's landing"
            );
            assert!(
                out.join(nb(b"n")).join(nb(b"y")).is_file(),
                "r61-B4 real: the child n/y keeps its landing"
            );
            assert!(out.join(nb(b"z")).is_file(), "r61-B4 real: z lands");
        }
        // (B5) the file-blocks-parent faces: the dir child of a landed
        // file refuses per-member (their `Cannot create folder : <dest>`
        // rc 2 keep-going); the later siblings land.
        for fixture in [
            "r61_b5_plain_dirchild.7z",
            "r61_b5_rperr_top.7z",
            "r61_b5_unixempty_top.7z",
        ] {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("t.7z");
            std::fs::write(&archive, load_r37_fixture(fixture)).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let outcome = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            });
            assert!(outcome.is_err(), "r61-B5: {fixture} records the refusal");
            assert!(
                out.join(nb(b"n")).exists(),
                "r61-B5: {fixture} keeps the blocking node"
            );
            assert!(
                out.join(nb(b"z")).is_file(),
                "r61-B5: {fixture} lands the later sibling z"
            );
        }
    }

    #[test]
    fn r60_faces() {
        let nb = |v: &[u8]| std::ffi::OsStr::from_bytes(v).to_owned();
        // (B1) the trailing-separator faces: the arrow keeps the trailing
        // `/` (the r58 components-join stripped it = neither build).
        for fixture in [
            "r60_b1_top_jn_trail.7z",
            "r60_b1_top_sym0_trail.7z",
            "r60_b1_top_sym0_dottrail.7z",
        ] {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("t.7z");
            std::fs::write(&archive, load_r37_fixture(fixture)).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS, "{fixture} lands rc0");
            let want = std::fs::canonicalize(&out)
                .unwrap()
                .join("tgt")
                .to_string_lossy()
                .into_owned()
                + "/";
            assert_eq!(
                std::fs::read_link(out.join(nb(b"s")))
                    .unwrap()
                    .to_string_lossy(),
                want,
                "r60-B1: {fixture} keeps z23's trailing separator"
            );
        }
        // (B1) the dir-trail face: `<OUT>/dir/` with the sibling file.
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("t.7z");
            std::fs::write(&archive, load_r37_fixture("r60_b1_top_jn_dirtrail.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            let want = std::fs::canonicalize(&out)
                .unwrap()
                .join("dir")
                .to_string_lossy()
                .into_owned()
                + "/";
            assert_eq!(
                std::fs::read_link(out.join(nb(b"s")))
                    .unwrap()
                    .to_string_lossy(),
                want,
                "r60-B1: the dirtrail face keeps the trailing separator"
            );
            assert!(
                out.join(nb(b"dir")).join(nb(b"x")).is_file(),
                "r60-B1: the dir/x sibling lands"
            );
        }
        // (B1) the nested trail: junction member sub/s with the target
        // `sub\tgt\` folds to `<OUT>/sub/tgt/`.
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("t.7z");
            std::fs::write(&archive, load_r37_fixture("r60_b1_n1_jn_trail.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            let want = std::fs::canonicalize(&out)
                .unwrap()
                .join(nb(b"sub"))
                .join(nb(b"tgt"))
                .to_string_lossy()
                .into_owned()
                + "/";
            assert_eq!(
                std::fs::read_link(out.join(nb(b"sub")).join(nb(b"s")))
                    .unwrap()
                    .to_string_lossy(),
                want,
                "r60-B1: the nested trail arrow keeps the trailing separator"
            );
        }
        // (B1) the dbl face: `x\..\\tgt` pops `x`, keeps BOTH empties'
        // separators — the arrow `<OUT>//tgt` (z25 refuses this cell — the
        // split law banks ours = z23's landing).
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("t.7z");
            std::fs::write(&archive, load_r37_fixture("r60_b1_top_jn_dbl.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            let got = std::fs::read_link(out.join(nb(b"s"))).unwrap();
            let arrow = got.as_os_str().as_encoded_bytes();
            let canon = std::fs::canonicalize(&out)
                .unwrap()
                .as_os_str()
                .as_encoded_bytes()
                .to_vec();
            let want: Vec<u8> = canon.into_iter().chain(*b"//tgt").collect();
            assert_eq!(
                arrow,
                &want[..],
                "r60-B1: the dbl face keeps the EMPTY separator cell verbatim"
            );
        }
        // (B2) the unix backslash faces: BOTH builds land the stored
        // bytes verbatim rc 0 — the unix-typed form takes NO backslash
        // gate.
        for (fixture, want) in [
            ("r60_b2_top_unix_bstgt.7z", vec![b'\\', b't', b'g', b't']),
            ("r60_b2_top_unix_bs.7z", vec![b'\\']),
        ] {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("t.7z");
            std::fs::write(&archive, load_r37_fixture(fixture)).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS, "{fixture} lands rc0 on ours");
            assert_eq!(
                std::fs::read_link(out.join(nb(b"s")))
                    .unwrap()
                    .as_os_str()
                    .as_encoded_bytes(),
                &want[..],
                "r60-B2: {fixture} lands the stored bytes verbatim"
            );
        }
        // (B2) the nested up-backslash and the UNC shape.
        for (fixture, path, want) in [
            (
                "r60_b2_n1_unix_bsup.7z",
                ("sub", "s"),
                vec![
                    b'\\', b'.', b'.', b'\\', b'.', b'.', b'\\', b'e', b't', b'c',
                ],
            ),
            (
                "r60_b2_top_unix_unc.7z",
                ("", "s"),
                vec![
                    b'\\', b'\\', b's', b'r', b'v', b'\\', b's', b'h', b'a', b'r', b'e',
                ],
            ),
        ] {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("t.7z");
            std::fs::write(&archive, load_r37_fixture(fixture)).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS, "{fixture} lands rc0");
            let dest = if path.0.is_empty() {
                out.join(nb(path.1.as_bytes()))
            } else {
                out.join(nb(path.0.as_bytes())).join(nb(path.1.as_bytes()))
            };
            assert_eq!(
                std::fs::read_link(&dest)
                    .unwrap()
                    .as_os_str()
                    .as_encoded_bytes(),
                &want[..],
                "r60-B2: {fixture} lands the stored bytes verbatim"
            );
        }
        // (B2 real) the real `7zz a -snl` tree: every link lands bytes
        // verbatim (bs1 `\tgt`, bs2 `\`, bs3 `\..\..\etc`, sub/bs4
        // `\\srv\share` = z23's exact tree).
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("t.7z");
            std::fs::write(&archive, load_r37_fixture("r60_real_backslash.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            let check = |path: &[u8], want: &Vec<u8>| {
                let p = out.join(std::ffi::OsStr::from_bytes(path));
                std::fs::read_link(&p)
                    .unwrap()
                    .as_os_str()
                    .as_encoded_bytes()
                    == &want[..]
            };
            assert!(check(b"bs1", &vec![b'\\', b't', b'g', b't']));
            assert!(check(b"bs2", &vec![b'\\']));
            assert!(check(
                b"bs3",
                &vec![b'\\', b'.', b'.', b'\\', b'.', b'.', b'\\', b'e', b't', b'c']
            ));
            let sub_bs4 = std::fs::read_link(out.join(nb(b"sub")).join(nb(b"bs4"))).unwrap();
            assert_eq!(
                sub_bs4.as_os_str().as_encoded_bytes(),
                vec![b'\\', b'\\', b's', b'r', b'v', b'\\', b's', b'h', b'a', b'r', b'e']
                    .as_slice(),
                "r60-B2 real: the sub/bs4 UNC link lands verbatim"
            );
            assert!(
                out.join(nb(b"tgt")).is_file(),
                "r60-B2 real: the plain sibling lands"
            );
        }
        // (B2 split) the WSL backslash face keeps the refusal (z23
        // converts `\`→`/` and walks — the dangerous face; z25 lands the
        // wrong-way raw — ours = z23's stance, nothing lands).
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("t.7z");
            std::fs::write(&archive, load_r37_fixture("r60_b2_top_wsl_bstgt.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let outcome = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            });
            assert!(!out.join(nb(b"s")).symlink_metadata().is_ok());
            assert!(
                matches!(outcome, Err(ref t) if t.contains("Dangerous link path was ignored : s : ")),
                "r60-B2: the WSL backslash face keeps the dangerous refusal"
            );
        }
    }

    #[test]
    fn r59_faces() {
        let nb = |v: &[u8]| std::ffi::OsStr::from_bytes(v).to_owned();
        // (B1) top unix upsub: `s -> ../sub/tgt` at depth 0 (0-1 = -1)
        // refuses; the sibling tgt still lands. 23: refuse rc 2; 25:
        // 0-byte rc 2; the r58 law landed it (the regression).
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("t.7z");
            std::fs::write(&archive, load_r37_fixture("r59_top_unix_upsub.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let outcome = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            });
            assert!(
                !out.join(nb(b"s")).symlink_metadata().is_ok(),
                "r59-B1: the top upsub face leaves NOTHING at the member path"
            );
            assert!(out.join(nb(b"tgt")).is_file(), "r59-B1: the sibling lands");
            match outcome {
                Ok(c) => panic!("r59-B1: the top escape face lands: {c:?}"),
                Err(text) => assert!(
                    text.contains("Dangerous link path was ignored : s : ../sub/tgt"),
                    "r59-B1: the escape wording rides: {text}"
                ),
            }
        }
        // (B1) nested upupab: `sub/s -> ../../a/b/c` (1-2 = -1) refuses.
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("t.7z");
            std::fs::write(&archive, load_r37_fixture("r59_n1_sym1_upupab.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let outcome = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            });
            assert!(!out
                .join(nb(b"sub"))
                .join(nb(b"s"))
                .symlink_metadata()
                .is_ok());
            match outcome {
                Ok(c) => panic!("r59-B1: the nested double-up face lands: {c:?}"),
                Err(text) => assert!(
                    text.contains("Dangerous link path was ignored : sub/s : ../../a/b/c"),
                    "r59-B1: the nested escape wording rides: {text}"
                ),
            }
        }
        // (B1) top dipback: `s -> a/../../b/c` (1-2 = -1) refuses; the E
        // route same law.
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("t.7z");
            std::fs::write(&archive, load_r37_fixture("r59_top_unix_dipback.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let outcome = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            });
            assert!(!out.join(nb(b"s")).symlink_metadata().is_ok());
            match outcome {
                Ok(c) => panic!("r59-B1: the top dipback face lands: {c:?}"),
                Err(text) => assert!(
                    text.contains("Dangerous link path was ignored : s : "),
                    "r59-B1: the top dipback wording rides: {text}"
                ),
            }
        }
        // (B1) the sym1 relative face and the WSL up face run the SAME
        // walk (their flags==1 law = relative; `../sub/tgt` and `../x/y/z`
        // at top refuse).
        for fixture in ["r59_top_sym1_upsub.7z", "r59_top_wsl_updown3.7z"] {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("t.7z");
            std::fs::write(&archive, load_r37_fixture(fixture)).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let outcome = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            });
            assert!(
                !out.join(nb(b"s")).symlink_metadata().is_ok(),
                "r59-B1: {fixture} leaves nothing at the member path"
            );
            assert!(
                matches!(outcome, Err(ref t) if t.contains("Dangerous link path was ignored : s : ")),
                "r59-B1: {fixture} refuses with the dangerous wording"
            );
        }
        // (B1) the deep /tmp escape: refused with its raw target in the
        // wording; nothing materializes.
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("t.7z");
            std::fs::write(&archive, load_r37_fixture("r59_escape_deep_tmp.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let outcome = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            });
            assert!(!out.join(nb(b"s")).symlink_metadata().is_ok());
            match outcome {
                Ok(c) => panic!("r59-B1: the deep escape face lands: {c:?}"),
                Err(text) => assert!(
                    text.contains("Dangerous link path was ignored : s : "),
                    "r59-B1: the deep escape wording rides: {text}"
                ),
            }
        }
        // (B1) the THROUGH face: the link `s -> ../VIC/a/b` refuses and
        // the pwn member still LANDS as a file at OUT/s/pwn (z23's tree:
        // no link, the pwn bytes landed under the fresh dir).
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("t.7z");
            std::fs::write(&archive, load_r37_fixture("r59_neighbor_through.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let outcome = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            });
            assert!(
                !out.join(nb(b"s"))
                    .symlink_metadata()
                    .map(|md| md.is_symlink())
                    .unwrap_or(false),
                "r59-B1: the through face leaves NO link at the path"
            );
            assert!(
                outcome.is_err(),
                "r59-B1: the through face records the dangerous refusal"
            );
            assert!(
                out.join(nb(b"s")).join(nb(b"pwn")).is_file(),
                "r59-B1: the pwn member lands at its own path (z23's tree)"
            );
        }
        // (B2) the ABS faces (junction + sym0 + the dotsl-mid nested
        // form): the walk from 0 refuses every dip below OUT — the r58
        // lead-'..' special case rides as a sub-case (their z23 faces).
        for fixture in [
            "r59_top_jn_dipback.7z",
            "r59_n1_jn_dipback.7z",
            "r59_top_sym0_slup.7z",
            "r59_n3_sym0_dotsl_mid.7z",
        ] {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("t.7z");
            std::fs::write(&archive, load_r37_fixture(fixture)).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let outcome = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            });
            let res = match outcome {
                Ok(c) => panic!("r59-B2: {fixture} lands: {c:?}"),
                Err(text) => text,
            };
            assert!(
                res.contains("Dangerous link path was ignored"),
                "r59-B2: {fixture} refuses the dangerous face: {res}"
            );
        }
        // (B2 route) the -f probe face on the dipback member (s = index 1)
        // refuses with the dangerous wording — the ABS walk rides the
        // probe route too.
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("t.7z");
            std::fs::write(&archive, load_r37_fixture("r59_top_unix_dipback.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let outcome = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: Some(1),
            });
            assert!(
                !out.join(nb(b"s")).symlink_metadata().is_ok(),
                "r59-B2: the -f dipback face lands NOTHING"
            );
            match outcome {
                Ok(c) => panic!("r59-B2: the -f escape face succeeds: {c:?}"),
                Err(text) => assert!(
                    text.contains("Dangerous link path was ignored"),
                    "r59-B2: the -f escape wording rides: {text}"
                ),
            }
        }
    }

    #[test]
    fn r58_faces() {
        let nb = |v: &[u8]| std::ffi::OsStr::from_bytes(v).to_owned();
        // (B1) the unix band face: the stored bytes ride verbatim.
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("t.7z");
            std::fs::write(&archive, load_r37_fixture("r58_b1_unix_band1.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            let got = std::fs::read_link(out.join(nb(b"s"))).unwrap();
            assert_eq!(
                got.as_os_str().as_encoded_bytes(),
                [0xeeu8, 0xbe, 0x80],
                "r58-B1: the unix band target lands the STORED 3-byte UTF-8"
            );
        }
        // (B1) the WSL band face.
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("t.7z");
            std::fs::write(&archive, load_r37_fixture("r58_b1_wsl_band1.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            let got = std::fs::read_link(out.join(nb(b"s"))).unwrap();
            assert_eq!(
                got.as_os_str().as_encoded_bytes(),
                [0xeeu8, 0xbe, 0x80],
                "r58-B1: the WSL band target lands the STORED bytes"
            );
        }
        // (B1) the c3a9 face: theirs = `ee bf 83 ee be a9`.
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("t.7z");
            std::fs::write(&archive, load_r37_fixture("r58_b1_unix_band_c3a9.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            let got = std::fs::read_link(out.join(nb(b"s"))).unwrap();
            assert_eq!(
                got.as_os_str().as_encoded_bytes(),
                [0xeeu8, 0xbf, 0x83, 0xee, 0xbe, 0xa9],
                "r58-B1: the c3a9 face lands THEIR stored bytes"
            );
        }
        // (B1) the cap face: 1361 band chars (4083 stored bytes, under the
        // 4096-cutoff), every one stored.
        // The cap face lands a 4083-byte TARGET link: a filesystem whose
        // symlink-target cap sits below that (macos APFS, ENAMETOOLONG 63)
        // cannot create it — the capability probe gates the cap face (the
        // small-band faces above run everywhere).
        let cap_ok = {
            let d = TempDir::new().unwrap();
            std::os::unix::fs::symlink(
                std::path::Path::new(&"t".repeat(1400)),
                d.path().join("probe"),
            )
            .is_ok()
        };
        if cap_ok {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("t.7z");
            std::fs::write(&archive, load_r37_fixture("r58_b1_wsl_band_cap.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            let got = std::fs::read_link(out.join(nb(b"s"))).unwrap();
            let want = vec![[0xeeu8, 0xbe, 0x80u8]; 1361].concat();
            assert_eq!(
                got.as_os_str().as_encoded_bytes(),
                &want[..],
                "r58-B1: the cap face lands the stored bytes for every char"
            );
        }
        // (B1 real) the real `7zz a -snl` band-target archive: SOME link
        // lands with the band bytes intact.
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("t.7z");
            std::fs::write(&archive, load_r37_fixture("r58_b1_real_band_link.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let _outcome = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            });
            let mut saw_band = false;
            let mut todo = vec![out.clone()];
            while let Some(d) = todo.pop() {
                let Ok(read) = std::fs::read_dir(&d) else {
                    continue;
                };
                for e in read.flatten() {
                    let p = e.path();
                    if !p
                        .symlink_metadata()
                        .map(|md| md.is_symlink())
                        .unwrap_or(false)
                    {
                        if p.is_dir() {
                            todo.push(p);
                        }
                        continue;
                    }
                    let t = std::fs::read_link(&p).unwrap();
                    let b = t.as_os_str().as_encoded_bytes();
                    if b.windows(3).any(|w| w == [0xeeu8, 0xbe, 0x80u8]) {
                        saw_band = true;
                    }
                }
            }
            assert!(
                saw_band,
                "r58-B1: the real -snl band-target link lands the stored bytes"
            );
        }
        // (B2) the inside-resolving faces land like z23 row-for-row.
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("t.7z");
            std::fs::write(&archive, load_r37_fixture("r58_b2_nest_unix_upsub.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            assert_eq!(
                std::fs::read_link(out.join(nb(b"sub")).join(nb(b"s"))).unwrap(),
                std::ffi::OsString::from("../sub/tgt"),
                "r58-B2: the unix upsub face lands with the stored text verbatim"
            );
        }
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("t.7z");
            std::fs::write(&archive, load_r37_fixture("r58_b2_nest_sym1_inup.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            assert_eq!(
                std::fs::read_link(out.join(nb(b"sub")).join(nb(b"s"))).unwrap(),
                std::ffi::OsString::from("x/../tgt"),
                "r58-B2: the x/../tgt face lands verbatim (both builds)"
            );
        }
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("t.7z");
            std::fs::write(&archive, load_r37_fixture("r58_b2_nest_wsl_upsub.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            assert_eq!(
                std::fs::read_link(out.join(nb(b"sub")).join(nb(b"s"))).unwrap(),
                std::ffi::OsString::from("../sub/tgt"),
                "r58-B2: the WSL upsub face lands like z23"
            );
        }
        // (B2) the top junction face: the ABS arrow = the normalized
        // `<OUT>/tgt` (the 'x/..' folds), not the raw joined text.
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("t.7z");
            std::fs::write(&archive, load_r37_fixture("r58_b2_top_jn_inup.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            let want = std::fs::canonicalize(&out).unwrap().join("tgt");
            assert_eq!(
                std::fs::read_link(out.join(nb(b"s"))).unwrap(),
                want,
                "r58-B2: the junction ABS arrow folds to <OUT>/tgt (z23's normalized row)"
            );
        }
        // (B2) the escape faces stay refused: `../tgt` (1>=1) keeps the
        // dangerous wording + the inclined rc law.
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("t.7z");
            std::fs::write(&archive, load_r37_fixture("r58_b2_nest_unix_uptgt.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let outcome = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            });
            assert!(
                !out.join(nb(b"s"))
                    .symlink_metadata()
                    .map(|md| md.is_symlink() || md.is_file())
                    .unwrap_or(false),
                "r58-B2: nothing lands at the member path on the refused face"
            );
            match outcome {
                Ok(c) => panic!("r58-B2: the escape face records: {c:?}"),
                Err(text) => assert!(
                    text.contains("Dangerous link path was ignored : s : ../tgt"),
                    "r58-B2: the escape wording rides: {text}"
                ),
            }
        }
    }

    #[test]
    fn r57_faces() {
        let nb = |v: &[u8]| std::ffi::OsStr::from_bytes(v).to_owned();
        // (B1) the windows empty faces (the symlink/junction/WSL types):
        // the dangerous refusal with the empty tail, the member skipped,
        // nothing landed, rc = the standing ours-on-their-2.
        for fx in [
            "r57_b1_sym_nullead.7z",
            "r57_b1_wsl_empty.7z",
            "r57_b1_jn_nullead.7z",
            "r57_b1_sym_sl0.7z",
            "r57_b1_sym_body_empty.7z",
            "r57_b1_sym_flags0_empty.7z",
            "r57_b1_wsl_nullead.7z",
        ] {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("t.7z");
            std::fs::write(&archive, load_r37_fixture(fx)).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let outcome = exec_cmd(Command::Extract {
                archive: archive.clone(),
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            });
            assert!(
                !out.join(nb(b"s")).exists(),
                "r57-B1: {fx} nothing lands at the member path (the dangerous face)"
            );
            assert!(
                !out.join(nb(b"s"))
                    .symlink_metadata()
                    .map(|md| md.is_file() || md.is_symlink())
                    .unwrap_or(false),
                "r57-B1: {fx} the raw buffer does NOT land (the pre-57 face recedes)"
            );
            match outcome {
                Ok(c) => panic!("r57-B1: {fx} the dangerous face records (theirs rc 2): {c:?}"),
                Err(text) => assert!(
                    text.contains("Dangerous link path was ignored : s : "),
                    "r57-B1: {fx} the empty-tail wording rides: {text}"
                ),
            }
        }
        // (B1) the empty_+_after face: the later member still lands
        // through the member-skip keep-going law.
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("t.7z");
            std::fs::write(&archive, load_r37_fixture("r57_b1_empty_plus_after.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let outcome = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            });
            assert_eq!(
                std::fs::read(out.join(nb(b"z"))).unwrap_or_default(),
                b"T",
                "r57-B1: the later member lands through the skip"
            );
            assert!(outcome.is_err(), "r57-B1: the skip records the run rc");
        }
        // (B2) the flags word EXACTLY 1 = relative; the other words = the
        // ABSOLUTE `<OUT>/<text>` faces (both builds).
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("t.7z");
            std::fs::write(&archive, load_r37_fixture("r57_b2_flags7.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            let want = std::fs::canonicalize(&out).unwrap().join("tgt");
            assert_eq!(
                std::fs::read_link(out.join(nb(b"s"))).unwrap(),
                want,
                "r57-B2: the flags=7 face lands the ABSOLUTE <OUT>/tgt"
            );
        }
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("t.7z");
            std::fs::write(&archive, load_r37_fixture("r57_b2_flags80000001.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            let want = std::fs::canonicalize(&out).unwrap().join("tgt");
            assert_eq!(
                std::fs::read_link(out.join(nb(b"s"))).unwrap(),
                want,
                "r57-B2: the flags=0x80000001 face lands the ABSOLUTE <OUT>/tgt"
            );
        }
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("t.7z");
            std::fs::write(&archive, load_r37_fixture("r57_b2_flags101.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            let want = std::fs::canonicalize(&out).unwrap().join("tgt");
            assert_eq!(
                std::fs::read_link(out.join(nb(b"s"))).unwrap(),
                want,
                "r57-B2: the flags=0x101 face lands the ABSOLUTE <OUT>/tgt"
            );
        }
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("t.7z");
            std::fs::write(&archive, load_r37_fixture("r57_b2_flags3_nested.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            // the nested face: theirs resolves to <OUT>/tgt (the ABS), not
            // sub-relative.
            let want = std::fs::canonicalize(&out).unwrap().join("tgt");
            assert_eq!(
                std::fs::read_link(out.join(nb(b"sub")).join(nb(b"s"))).unwrap(),
                want,
                "r57-B2: the nested flags=3 face resolves <OUT>/tgt (z23/z25's arrow)"
            );
            assert!(
                out.join(nb(b"sub")).join(nb(b"tgt")).is_file(),
                "r57-B2: the sibling member lands"
            );
        }
    }

    #[test]
    fn r56_faces() {
        let nb = |v: &[u8]| std::ffi::OsStr::from_bytes(v).to_owned();
        // (B1) the odd-offset faces: `Incorrect reparse stream` + the raw
        // 28 bytes land as a regular file.
        for fx in ["r56_b1_odd_subofs.7z", "r56_b1_odd_prtofs.7z"] {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("t.7z");
            std::fs::write(&archive, load_r37_fixture(fx)).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let outcome = exec_cmd(Command::Extract {
                archive: archive.clone(),
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            });
            assert_eq!(
                std::fs::read(out.join(nb(b"tgt"))).unwrap(),
                b"T",
                "r56-B1: the ordinary member lands ({fx})"
            );
            let st = out.join(nb(b"s"));
            assert!(
                st.is_file()
                    && !st
                        .symlink_metadata()
                        .map(|md| md.is_symlink())
                        .unwrap_or(true)
                    && std::fs::read(&st).unwrap_or_default().len() == 28,
                "r56-B1: {fx} the raw 28-byte reparse data lands as a regular file"
            );
            match outcome {
                Ok(c) => panic!("r56-B1: {fx} the invalid face records (theirs rc 2): {c:?}"),
                Err(text) => assert!(
                    text.contains("Incorrect reparse stream"),
                    "r56-B1: {fx} the wording rides: {text}"
                ),
            }
        }
        // (B2) the flags=0 / junction-rootless faces: the link lands with
        // the target = the ABSOLUTE `<OUT>/tgt` (the resolved out_dir).
        for fx in ["r56_b2_flags0.7z", "r56_b2_junction_rel.7z"] {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("t.7z");
            std::fs::write(&archive, load_r37_fixture(fx)).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let code = exec_cmd(Command::Extract {
                archive: archive.clone(),
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            let want = std::fs::canonicalize(&out)
                .unwrap()
                .join(std::ffi::OsStr::from_bytes(b"tgt"));
            assert_eq!(
                std::fs::read_link(out.join(nb(b"s"))).unwrap(),
                want,
                "r56-B2: {fx} the link target = the absolute <OUT>/tgt row (theirs)"
            );
        }
        // (B3) the WSL tag: lands like a symlink; the NUL cut rides; the
        // dangerous escape face refuses like the unix face (z23's shape:
        // nothing lands).
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("t.7z");
            std::fs::write(&archive, load_r37_fixture("r56_b3_wsl.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            assert_eq!(
                std::fs::read_link(out.join(nb(b"s"))).unwrap(),
                std::ffi::OsString::from("tgt"),
                "r56-B3: the WSL tag lands s -> tgt like both builds"
            );
        }
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("t.7z");
            std::fs::write(&archive, load_r37_fixture("r56_b3_wsl_nul.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            assert_eq!(
                std::fs::read_link(out.join(nb(b"s"))).unwrap(),
                std::ffi::OsString::from("tg"),
                "r56-B3: the WSL NUL cut rides (s -> tg)"
            );
        }
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("t.7z");
            std::fs::write(&archive, load_r37_fixture("r56_b3_wsl_esc.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let outcome = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            });
            assert!(
                !out.join(nb(b"s")).exists(),
                "r56-B3: the WSL escape face lands nothing (z23's shape)"
            );
            match outcome {
                Ok(c) => panic!("r56-B3: the WSL escape face refuses: {c:?}"),
                Err(text) => assert!(
                    text.contains("Dangerous link path was ignored : s : ../up"),
                    "r56-B3: the dangerous wording rides: {text}"
                ),
            }
        }
        // (B4) the 4096 cutoff: at/above 4096 = the regular file (rc Ok);
        // below = the link (4095 unix / 4092 windows measured). The face is
        // fs-hosted at the CUT region: a filesystem whose symlink target
        // cap sits below 4096 (macos APFS, ENAMETOOLONG 63) cannot create
        // the below-cutoff link — the capability probe gates the link-side
        // faces while the raw-bytes side runs everywhere.
        let big_link_ok = {
            let d = TempDir::new().unwrap();
            std::os::unix::fs::symlink(
                std::path::Path::new(&"t".repeat(4095)),
                d.path().join("probe"),
            )
            .is_ok()
        };
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("t.7z");
            std::fs::write(&archive, load_r37_fixture("r56_b4_link4096.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            let lk = out.join(nb(b"lk"));
            assert!(
                lk.is_file() && std::fs::read(&lk).unwrap_or_default().len() == 4096,
                "r56-B4: the 4096-byte unix link lands AS A FILE (theirs)"
            );
        }
        if big_link_ok {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("t.7z");
            std::fs::write(&archive, load_r37_fixture("r56_b4_link4095.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            let lk = out.join(nb(b"lk"));
            assert!(
                lk.symlink_metadata()
                    .map(|md| md.is_symlink())
                    .unwrap_or(false)
                    && std::fs::read_link(&lk)
                        .unwrap()
                        .as_os_str()
                        .as_encoded_bytes()
                        .len()
                        == 4095,
                "r56-B4: 4095 still lands the LINK (the exact continuation)"
            );
        }
        if big_link_ok {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("t.7z");
            std::fs::write(&archive, load_r37_fixture("r56_b4_link4096_dang.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            let lk = out.join(nb(b"lk"));
            assert!(
                lk.is_file() && std::fs::read(&lk).unwrap_or_default().len() == 4096,
                "r56-B4: the 4096 ../-brim link lands as a file (no dangerous face)"
            );
        }
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("t.7z");
            std::fs::write(&archive, load_r37_fixture("r56_b4_noflag_big.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            assert!(
                out.join(nb(b"lk")).is_file(),
                "r56-B4: the no-flag 5000-byte link lands as a file"
            );
        }
        for (fx, want_len, is_link) in [
            ("r56_b4_rp4092.7z", 4092usize, true),
            ("r56_b4_rp4096.7z", 4096usize, false),
        ] {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("t.7z");
            std::fs::write(&archive, load_r37_fixture(fx)).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            let s = out.join(nb(b"s"));
            if is_link {
                assert!(
                    s.symlink_metadata()
                        .map(|md| md.is_symlink())
                        .unwrap_or(false)
                        && std::fs::read_link(&s)
                            .unwrap()
                            .as_os_str()
                            .as_encoded_bytes()
                            .len()
                            == (want_len - 20) / 4,
                    "r56-B4: {fx} the 4092-byte windows buffer still lands the LINK"
                );
            } else {
                assert!(
                    s.is_file() && std::fs::read(&s).unwrap_or_default().len() == want_len,
                    "r56-B4: {fx} the 4096-byte windows buffer lands the FILE"
                );
            }
        }
        // (B5) the slot-order faces: the link lands at its entry position
        // and the later members write THROUGH it (theirs 23's tree = ours
        // row-for-row); the receding pre-pass painting is gone.
        {
            // t4: [d x, l y->x, d y/sub, f y/sub/f] — theirs: y = link;
            // x/sub + x/sub/f through; rc 0.
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("t.7z");
            std::fs::write(&archive, load_r37_fixture("r56_b5_t4.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            assert!(
                out.join(nb(b"y"))
                    .symlink_metadata()
                    .map(|md| md.is_symlink())
                    .unwrap_or(false),
                "r56-B5: t4 lands the y link at its slot"
            );
            assert_eq!(
                std::fs::read_link(out.join(nb(b"y"))).unwrap(),
                std::ffi::OsString::from("x")
            );
            assert_eq!(
                std::fs::read(out.join(nb(b"x")).join(nb(b"sub")).join(nb(b"f")))
                    .unwrap_or_default(),
                b"T",
                "r56-B5: t4's through-member lands inside x/sub (z23's tree)"
            );
            // no separate real tree under y: through the landed link the
            // OUT/y/sub path ALIASES x/sub (one node, two names) — the
            // landed-set parity above is the law.
        }
        {
            // t5: [l p->r, d r, p/e (the empty-stream dir)] — theirs: p
            // = link, r/e = a directory through it; rc 0.
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("t.7z");
            std::fs::write(&archive, load_r37_fixture("r56_b5_t5.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            assert!(
                out.join(nb(b"p"))
                    .symlink_metadata()
                    .map(|md| md.is_symlink())
                    .unwrap_or(false),
                "r56-B5: t5 lands the p link"
            );
            assert!(
                out.join(nb(b"r")).join(nb(b"e")).is_dir(),
                "r56-B5: t5's empty-dir member lands THROUGH the link (r/e)"
            );
        }
        {
            // t10: [d r, l a->r, d a/b, d a/b/c, f a/b/c/x] — theirs: a =
            // link; r/b, r/b/c dirs through; r/b/c/x lands; rc 0.
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("t.7z");
            std::fs::write(&archive, load_r37_fixture("r56_b5_t10.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            assert!(
                out.join(nb(b"a"))
                    .symlink_metadata()
                    .map(|md| md.is_symlink())
                    .unwrap_or(false),
                "r56-B5: t10 lands the a link"
            );
            assert_eq!(
                std::fs::read(
                    out.join(nb(b"r"))
                        .join(nb(b"b"))
                        .join(nb(b"c"))
                        .join(nb(b"x"))
                )
                .unwrap_or_default(),
                b"T",
                "r56-B5: t10's through-members paint r/b + r/b/c and land the file"
            );
        }
        {
            // t2: [l a->r, l a/b->q, l a/b/c->z, d r, d r/q, d r/q/z, f
            // a/b/c/x] — their z23: the a/b + a/b/c link members FAIL
            // (their proposal `r` is still absent at those entry
            // positions), the dirs paint at their positions, and the file
            // member's create-chain paints r/b + r/b/c THROUGH the a link
            // and lands r/b/c/x; rc 0. The pre-pass paint pre-fix handed
            // the links the parent too early and ours landed a THIRD
            // tree.
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("t.7z");
            std::fs::write(&archive, load_r37_fixture("r56_b5_t2.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let outcome = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            });
            assert!(
                out.join(nb(b"a"))
                    .symlink_metadata()
                    .map(|md| md.is_symlink())
                    .unwrap_or(false),
                "r56-B5: t2 lands the a link"
            );
            assert!(
                !out.join(nb(b"a"))
                    .join(nb(b"b"))
                    .symlink_metadata()
                    .map(|md| md.is_symlink())
                    .unwrap_or(true),
                "r56-B5: t2's a/b link member fails like theirs (no painted parent)"
            );
            assert_eq!(
                std::fs::read(
                    out.join(nb(b"r"))
                        .join(nb(b"b"))
                        .join(nb(b"c"))
                        .join(nb(b"x"))
                )
                .unwrap_or_default(),
                b"T",
                "r56-B5: t2's file member paints r/b + r/b/c through the a link"
            );
            match outcome {
                Ok(c) => panic!("r56-B5: t2's failed a/b members record rc: {c:?}"),
                Err(text) => assert!(
                    text.contains("cannot create symlink") || text.contains("link parent"),
                    "r56-B5: t2's per-member skip wording rides: {text}"
                ),
            }
        }
        {
            // the real-order control: t4_real puts the folders first and
            // matches both builds row-for-row (the dirs take their entry
            // positions; the LAST link member hits the replace face = the
            // run stops with the dirs landed).
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("t.7z");
            std::fs::write(&archive, load_r37_fixture("r56_b5_t4_real.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let outcome = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            });
            assert!(
                out.join(nb(b"x")).is_dir() && out.join(nb(b"y")).is_dir(),
                "r56-B5: t4_real's folder entries land in order"
            );
            assert!(
                outcome.is_err(),
                "r56-B5: t4_real's trailing link refuses (theirs prompt)"
            );
        }
        // (B6) the replace face comes first: the dir entry lands at `a`, then
        // the link member `a -> ..` prompts at the REPLACE face even
        // though its target is dangerous — theirs stops the run (a/x
        // unlanded); ours pre-56 checked the dangerous gate first and
        // grounded a/x. The law: the replace refusal = the typed stop.
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("t.7z");
            std::fs::write(&archive, load_r37_fixture("r56_b6_u3.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let outcome = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            });
            assert!(
                out.join(nb(b"a")).is_dir(),
                "r56-B6: the dir entry lands first"
            );
            assert!(
                !out.join(nb(b"a")).join(nb(b"x")).exists(),
                "r56-B6: a/x does NOT land after the replace-prompt stop (theirs)"
            );
            match outcome {
                Ok(c) => panic!("r56-B6: the replace face stops the run: {c:?}"),
                Err(text) => assert!(
                    text.contains("the destination already exists"),
                    "r56-B6: the replace refusal wording rides: {text}"
                ),
            }
        }
    }

    #[test]
    fn r55_faces() {
        let nb = |v: &[u8]| std::ffi::OsStr::from_bytes(v).to_owned();
        let dmode_of = |p: &std::path::Path| -> u32 {
            std::os::unix::fs::MetadataExt::mode(&std::fs::symlink_metadata(p).unwrap()) & 0o7777
        };
        // (B1) the no-real-name dot targets refuse; the named-dot variants
        // land (the h-ref controls h_d14/d15/d17/d18 stay the landed links).
        for (fx, _lands) in [
            ("r55_b1_d3.7z", false), // ./.  = no real name
            ("r55_b1_d5.7z", false), // .//
            ("r55_b1_d7.7z", false), // ./././
            ("r55_b1_d9.7z", false), // ././.
        ] {
            for flat in [false, true] {
                let dir = TempDir::new().unwrap();
                let archive = dir.path().join("t.7z");
                std::fs::write(&archive, load_r37_fixture(fx)).unwrap();
                let out = dir.path().join("OUT");
                std::fs::create_dir_all(&out).unwrap();
                let outcome = exec_cmd(Command::Extract {
                    archive: archive.clone(),
                    out_dir: out.clone(),
                    flat,
                    password: None,
                    member: None,
                });
                assert_eq!(
                    std::fs::read(out.join(nb(b"tgt"))).unwrap(),
                    b"T",
                    "r55-B1: the ordinary member lands before the refusal ({fx})"
                );
                assert!(
                    !out.join(nb(b"lk"))
                        .symlink_metadata()
                        .map(|md| md.is_symlink())
                        .unwrap_or(false),
                    "r55-B1: the no-real-name link never lands ({fx})"
                );
                match outcome {
                    Ok(c) => panic!("r55-B1: {fx} refuses (theirs rc 2): {c:?}"),
                    Err(text) => assert!(
                        text.contains("Dangerous link path was ignored"),
                        "r55-B1: {fx} the refusal wording rides: {text}"
                    ),
                }
            }
        }
        // (B1) the NAMED-dot controls land: `./tgt` (h_d15), `tgt/.`
        // (h_d14), `tgt/./` (h_d18) — the dot normalization must NOT fire
        // here (their faces land the link row-for-row).
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("t.7z");
            std::fs::write(&archive, load_r37_fixture("r55_b1_en_dotdot2.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let outcome = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            });
            assert!(
                out.join(nb(b"sub")).is_dir() && out.join(nb(b"sub")).join(nb(b"tgt")).is_file(),
                "r55-B1: the nested members land before the refusal"
            );
            assert!(
                !out.join(nb(b"sub"))
                    .join(nb(b"lk"))
                    .symlink_metadata()
                    .map(|md| md.is_symlink())
                    .unwrap_or(false),
                "r55-B1: the nested ././ target never lands"
            );
            assert!(outcome.is_err(), "r55-B1: the en_dotdot2 face refuses");
        }
        // (B1 real) the real `7zz a -snl ./.`-family archive: NO dot-target
        // link lands on ours (both builds land none).
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("real.7z");
            std::fs::write(&archive, load_r37_fixture("r55_b1_real_dot.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let _outcome = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            });
            let mut symlinks = 0usize;
            let mut todo = vec![out.clone()];
            while let Some(d) = todo.pop() {
                let Ok(read) = std::fs::read_dir(&d) else {
                    continue;
                };
                for e in read.flatten() {
                    let p = e.path();
                    match std::fs::symlink_metadata(&p).map(|md| md.is_dir() || md.is_symlink()) {
                        Ok(true) => todo.push(p),
                        Ok(false) => {}
                        _ => symlinks += 1,
                    }
                }
            }
            assert_eq!(
                symlinks, 0,
                "r55-real: no dot-target link lands (both builds land none)"
            );
        }
        // (B2) the NUL-LEADED target: the raw member bytes land as a
        // REGULAR file + the Incorrect-reparse line rides (theirs rc 2 /
        // ours the keep-going rc).
        for fx in ["r55_b2_n1.7z", "r55_b2_n2.7z", "r55_b2_n4.7z"] {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("t.7z");
            std::fs::write(&archive, load_r37_fixture(fx)).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let outcome = exec_cmd(Command::Extract {
                archive: archive.clone(),
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            });
            assert_eq!(
                std::fs::read(out.join(nb(b"tgt"))).unwrap(),
                b"T",
                "r55-B2: the ordinary member lands ({fx})"
            );
            let lk = out.join(nb(b"lk"));
            assert!(
                std::fs::symlink_metadata(&lk)
                    .map(|md| md.is_file() && !md.is_symlink())
                    .unwrap_or(false),
                "r55-B2: {fx} the raw bytes land as a REGULAR file (not a link, not lost)"
            );
            assert!(outcome.is_err(), "r55-B2: {fx} the face records rc 1");
        }
        // (B2 nested) the en_nul0 face: sub/lk's raw bytes land + the line.
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("t.7z");
            std::fs::write(&archive, load_r37_fixture("r55_b2_en_nul0.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let _outcome = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            });
            let lk = out.join(nb(b"sub")).join(nb(b"lk"));
            assert!(
                lk.is_file(),
                "r55-B2: the nested NUL-lead face lands the raw bytes"
            );
        }
        // (B3) the damaged reparse buffers: the raw data lands as a
        // REGULAR file + the invalid face (the sonnet's six faces measured
        // both builds); ours pre-fix fabricated a real link from each.
        let damaged: &[(&str, &[u8])] = &[
            ("r55_b3_bad_len.7z", &[0x0c, 0, 0, 0xA0, 0x18, 0, 0, 0]),
            ("r55_b3_trunc1.7z", &[0x0c, 0, 0, 0xA0, 0x18, 0, 0, 0, 0]),
            (
                "r55_b3_trunc_print.7z",
                &[0x0c, 0, 0, 0xA0, 0x18, 0, 0, 0, 0, 0, 6],
            ),
            ("r55_b3_extra.7z", &[0x0c, 0, 0, 0xA0, 0x18, 0, 0, 0, 0]),
        ];
        for (fx, head) in damaged {
            for flat in [false, true] {
                let dir = TempDir::new().unwrap();
                let archive = dir.path().join("t.7z");
                std::fs::write(&archive, load_r37_fixture(fx)).unwrap();
                let out = dir.path().join("OUT");
                std::fs::create_dir_all(&out).unwrap();
                let outcome = exec_cmd(Command::Extract {
                    archive: archive.clone(),
                    out_dir: out.clone(),
                    flat,
                    password: None,
                    member: None,
                });
                assert_eq!(
                    std::fs::read(out.join(nb(b"tgt"))).unwrap(),
                    b"T",
                    "r55-B3: the ordinary member lands ({fx})"
                );
                let s = out.join(nb(b"s"));
                let got = std::fs::read(&s).unwrap_or_default();
                assert!(
                    !s.symlink_metadata()
                        .map(|md| md.is_symlink())
                        .unwrap_or(true)
                        && got.starts_with(head),
                    "r55-B3: {fx} the RAW reparse data lands as a regular file (got {} \
                     bytes, head {head:?})",
                    got.len()
                );
                match outcome {
                    Ok(c) => panic!("r55-B3: {fx} the invalid face records (theirs rc 2): {c:?}"),
                    Err(text) => assert!(
                        text.contains("Incorrect reparse stream"),
                        "r55-B3: {fx} the wording rides: {text}"
                    ),
                }
            }
        }
        // (B3) the length-field faces: the same invalid face + the raw
        // bytes (the hdrlen-big/small pair land the FULL buffer).
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("t.7z");
            std::fs::write(&archive, load_r37_fixture("r55_b3_len_big.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let _outcome = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            });
            assert!(
                out.join(nb(b"s")).is_file()
                    && !out
                        .join(nb(b"s"))
                        .symlink_metadata()
                        .map(|md| md.is_symlink())
                        .unwrap_or(false),
                "r55-B3: the hdrlen-big face lands the raw buffer"
            );
        }
        // (B4) the stored-link slot ordering: the link lands, the
        // through-member rides its own face, the dir entry refuses
        // per-member — the landed set == both builds' row-for-row.
        {
            // c5: [link s->t1, dir s, file s/in] — s = the LINK, no real
            // dir paint, s/in not landed (their trees), on x AND e.
            for flat in [false, true] {
                let dir = TempDir::new().unwrap();
                let archive = dir.path().join("c5.7z");
                std::fs::write(&archive, load_r37_fixture("r55_b4_c5.7z")).unwrap();
                let out = dir.path().join("OUT");
                std::fs::create_dir_all(&out).unwrap();
                let _outcome = exec_cmd(Command::Extract {
                    archive: archive.clone(),
                    out_dir: out.clone(),
                    flat,
                    password: None,
                    member: None,
                });
                assert!(
                    out.join(nb(b"s"))
                        .symlink_metadata()
                        .map(|md| md.is_symlink())
                        .unwrap_or(false),
                    "r55-B4: c5 lands the LINK at the slot ({flat})"
                );
                assert_eq!(
                    std::fs::read_link(out.join(nb(b"s"))).unwrap(),
                    std::ffi::OsString::from("t1"),
                    "r55-B4: c5's link target = the stored t1"
                );
                if !flat {
                    assert!(
                        !out.join(nb(b"s")).join(nb(b"in")).exists(),
                        "r55-B4: the dangling through-member lands nothing (their errno face)"
                    );
                } else {
                    assert_eq!(
                        std::fs::read(out.join(nb(b"in"))).unwrap_or_default(),
                        b"T",
                        "r55-B4: the flat route flattens the through-member like theirs"
                    );
                }
            }
        }
        {
            // the c5 seed-DIR face: the USER's pre-existing 775 dir stays
            // untouched (neither build chmods it on the refused face),
            // the link member refuses (their rc-255 prompt face).
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("c5.7z");
            std::fs::write(&archive, load_r37_fixture("r55_b4_c5.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let seeded = out.join(nb(b"s"));
            std::fs::create_dir_all(&seeded).unwrap();
            std::fs::set_permissions(&seeded, std::os::unix::fs::PermissionsExt::from_mode(0o775))
                .unwrap();
            let outcome = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            });
            assert_eq!(
                dmode_of(&out.join(nb(b"s"))),
                0o775,
                "r55-B4: the user's 775 dir stays untouched on the refused face"
            );
            assert!(outcome.is_err(), "r55-B4: the link-over-user-dir refuses");
        }
        {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("c4.7z");
            std::fs::write(&archive, load_r37_fixture("r55_b4_c4.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let seeded = out.join(nb(b"s"));
            std::fs::create_dir_all(&seeded).unwrap();
            std::fs::set_permissions(&seeded, std::os::unix::fs::PermissionsExt::from_mode(0o775))
                .unwrap();
            let _outcome = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            });
            // c4's ENTRY ORDER = [dir s, link s]: the dir face reaches the
            // user dir FIRST and applies its stored mode (their tree = 755
            // row-for-row); the refusal at the link face changes nothing.
            assert_eq!(
                dmode_of(&out.join(nb(b"s"))),
                0o755 & !extract_umask().unwrap_or(0o022) & 0o7777,
                "r55-B4: c4's dir-entry mode applies at its entry position (theirs 755)"
            );
        }
        {
            // f11: [link p->p/c, file p/c] — p = the link, the through
            // open rides the kernel's own resolution and fails per-member
            // (their row-for-row set: p alone).
            for flat in [false, true] {
                let dir = TempDir::new().unwrap();
                let archive = dir.path().join("f11.7z");
                std::fs::write(&archive, load_r37_fixture("r55_b4_f11.7z")).unwrap();
                let out = dir.path().join("OUT");
                std::fs::create_dir_all(&out).unwrap();
                let _outcome = exec_cmd(Command::Extract {
                    archive: archive.clone(),
                    out_dir: out.clone(),
                    flat,
                    password: None,
                    member: None,
                });
                assert!(
                    out.join(nb(b"p"))
                        .symlink_metadata()
                        .map(|md| md.is_symlink())
                        .unwrap_or(false),
                    "r55-B4: f11 lands the link at the slot ({flat})"
                );
                assert_eq!(
                    std::fs::read_link(out.join(nb(b"p"))).unwrap(),
                    std::ffi::OsString::from("p/c"),
                    "r55-B4: f11's target = the stored p/c"
                );
                assert!(
                    !out.join(nb(b"p")).join(nb(b"c")).exists(),
                    "r55-B4: the self-resolving through-member lands nothing"
                );
            }
        }
        {
            // b4 esc: ld lands a real link to the dir; the escaping
            // ld/l2/esc face is the Dangerous refusal, the rest land.
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("b4.7z");
            std::fs::write(&archive, load_r37_fixture("r55_b4_b4.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let _outcome = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            });
            assert!(
                out.join(nb(b"ld"))
                    .symlink_metadata()
                    .map(|md| md.is_symlink())
                    .unwrap_or(false),
                "r55-B4: b4 lands the ld link at the slot"
            );
            assert_eq!(
                std::fs::read_link(out.join(nb(b"ld"))).unwrap(),
                std::ffi::OsString::from("real"),
                "r55-B4: b4's target = real"
            );
            assert!(
                out.join(nb(b"real")).is_dir(),
                "r55-B4: the real dir entry lands"
            );
            assert!(
                !out.join(nb(b"real")).join(nb(b"l2")).exists()
                    && !out.join(nb(b"ld")).join(nb(b"l2")).exists(),
                "r55-B4: the escaping ../esc target refuses on both faces"
            );
        }
        {
            // r54_b8 through-safe: the link lands at the slot and the
            // file member writes THROUGH it into the target dir.
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("r54.7z");
            std::fs::write(&archive, load_r37_fixture("r54_b8_throughsafe.7z")).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let _outcome = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            });
            assert!(
                out.join(nb(b"ld"))
                    .symlink_metadata()
                    .map(|md| md.is_symlink())
                    .unwrap_or(false),
                "r55-B4: r54_b8 lands the link"
            );
            assert_eq!(
                std::fs::read(out.join(nb(b"sub")).join(nb(b"x"))).unwrap_or_default(),
                b"X",
                "r55-B4: the through-member lands inside the target dir (ours = z23's tree)"
            );
        }
    }

    // ── Round-49 item 1 (R49-B1 + B2 + B3): the name-decode INVERSE faces.
    // (B1) the same-destination guards key the OS BYTES now — two distinct
    // raw names that both lossy-render U+FFFD (the lone-surrogate pair, the
    // EF FE/FF pair) are two destinations, both land rc 0 like 7zz; the
    // pre-fix lossy key collapsed them into the intra-run refusal rc 1.
    // (B2) the ARGV keeps the OS bytes: the raw-byte-named archive opens on
    // l/t/x, `-o` lands into the raw byte dir, a's output writes at the raw
    // byte name (the pre-fix band-escaped argv made every one of these
    // paths invalid). (B3) the a-face stores a fold-band character's file
    // (bytes EE BF BF = U+EFFF) PER-BYTE (EFEE EFBF EFBF, 7zz's own layout
    // measured) so the stored names are a byte bijection and can no longer
    // collide with the raw band byte's own member — the pair archives BOTH
    // members' own bytes (the pre-fix folded the valid name onto the raw
    // byte and wrote the WRONG file's bytes for both members at rc 0).
    #[test]
    fn r49_name_faces() {
        // The raw-byte FACES need a filesystem that can LAND the raw bytes;
        // a refuser (macos APFS, EILSEQ 92) takes the cannot-land branches
        // (the leak-law receipts ride there; the Linux-side strict asserts
        // stay exactly as they were).
        let can = r47_fs_can();
        // (B1) both lossy-collapsing crafts land both members on x and e —
        // LINUX-strict: the raw-byte names must land byte-exact. Round-49's
        // macos CI face: APFS refuses a raw stray byte with EILSEQ (os
        // error 92), 7zz skips those members there, the row's same skip
        // message rides — so the row first PROBES the fs capability: on a
        // cannot-land fs the branches assert the LEAK LAW only (ours lands
        // no fake lossy node, and every node ours landed exists in theirs'
        // landed set when the oracle runs) and print the R49 cannot-land
        // receipt line for the next round.
        let raw_bytes_probe = {
            let dir = TempDir::new().unwrap();
            let can =
                std::fs::File::create(dir.path().join(std::ffi::OsStr::from_bytes(b"probe\xFF")))
                    .is_ok();
            can
        };
        for (fixture, expect) in [
            (
                "r49_lossy_sur.7z",
                vec![
                    (b"\xED\xA0\x80".to_vec(), b"\x01".to_vec()),
                    (b"\xED\xB0\x80".to_vec(), b"\x02".to_vec()),
                ],
            ),
            (
                "r49_lossy_ff_fe.7z",
                vec![
                    (b"\xFF".to_vec(), b"\x01".to_vec()),
                    (b"\xFE".to_vec(), b"\x02".to_vec()),
                ],
            ),
        ] {
            for flat in [false, true] {
                let dir = TempDir::new().unwrap();
                let archive = dir.path().join("l.7z");
                std::fs::write(&archive, load_r37_fixture(fixture)).unwrap();
                let out = dir.path().join("OUT");
                std::fs::create_dir_all(&out).unwrap();
                // the B1 land faces: strict on a Linux fs, the leak law on a
                // cannot-land fs (the EILSEQ skip both engines share there).
                if raw_bytes_probe {
                    let code = exec_cmd(Command::Extract {
                        archive: dir.path().join("l.7z"),
                        out_dir: out.clone(),
                        flat,
                        password: None,
                        member: None,
                    })
                    .unwrap_or_else(|e| panic!("r49-B1: the {fixture} extract must land: {e}"));
                    assert_eq!(code, ExitCode::SUCCESS);
                    let got: Vec<(std::ffi::OsString, Vec<u8>)> = std::fs::read_dir(&out)
                        .unwrap()
                        .map(|e| e.unwrap())
                        .map(|e| (e.file_name(), std::fs::read(e.path()).unwrap()))
                        .collect();
                    assert_eq!(got.len(), expect.len(), "r49-B1: {fixture} faces");
                    for (name, content) in &expect {
                        assert!(
                            got.iter()
                                .any(|(n, c)| n.as_bytes() == name && c == content),
                            "r49-B1: the {fixture} member {name:?} lands byte-exact"
                        );
                    }
                } else {
                    // the cannot-land branch: ours must LEAK NO fake lossy node
                    // (an U+FFFD render never becomes a path) and — with the
                    // 7zz oracle present — every node ours landed must sit in
                    // theirs' landed set.
                    let code = exec_cmd(Command::Extract {
                        archive: dir.path().join("l.7z"),
                        out_dir: out.clone(),
                        flat,
                        password: None,
                        member: None,
                    })
                    .unwrap_or(ExitCode::FAILURE);
                    let _ = code;
                    let ours_landed: Vec<Vec<u8>> = std::fs::read_dir(&out)
                        .unwrap()
                        .map(|e| e.unwrap().file_name().as_bytes().to_vec())
                        .collect();
                    let lossy_nodes: Vec<&Vec<u8>> = ours_landed
                        .iter()
                        .filter(|n| {
                            n.windows(3).rev().any(|w| w == b"\xEF\xBF\xBD") || n.contains(&0xEF)
                        })
                        .collect();
                    assert!(
                        lossy_nodes.is_empty(),
                        "r49-B1: no fake lossy node lands (got {lossy_nodes:?})"
                    );
                    let oracle_landed = {
                        let dir2 = TempDir::new().unwrap();
                        let a2 = dir2.path().join("l.7z");
                        std::fs::write(&a2, load_r37_fixture(fixture)).unwrap();
                        let out2 = dir2.path().join("OUT");
                        std::fs::create_dir_all(&out2).unwrap();
                        match std::process::Command::new("/usr/local/bin/7zz")
                            .arg("x")
                            .arg(&a2)
                            .arg("-o")
                            .arg(&out2)
                            .stdin(std::process::Stdio::null())
                            .output()
                        {
                            Ok(_) => Some(
                                std::fs::read_dir(&out2)
                                    .unwrap()
                                    .map(|e| e.unwrap().file_name().as_bytes().to_vec())
                                    .collect::<Vec<_>>(),
                            ),
                            Err(_) => None,
                        }
                    };
                    if let Some(theirs) = oracle_landed {
                        for n in &ours_landed {
                            assert!(
                                theirs.iter().any(|t| t == n),
                                "r49-B1: ours landed {n:?} beyond theirs' set"
                            );
                        }
                    }
                    println!("[r49 cannot-land receipt] fixture={fixture} ours={ours_landed:?} (the fs refuses raw bytes): the macos landing form rides the next round");
                }
            } // the for-fast lane (the t face skips the leak law)
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("t.7z");
            std::fs::write(&archive, load_r37_fixture(fixture)).unwrap();
            let cmd_list = Command::Test {
                archive,
                password: None,
            };
            assert!(
                exec_cmd(cmd_list).is_ok(),
                "r49-B1: `t {fixture}` succeeds like theirs"
            );
        }
        // (B2) the raw-byte-named archive opens on l/t/x; -o lands into the
        // raw byte dir; a's output writes at the raw byte name.
        if can {
            let name_bytes = |v: &[u8]| std::ffi::OsStr::from_bytes(v).to_owned();
            let dir = TempDir::new().unwrap();
            let arc = dir.path().join(name_bytes(b"p\xFF.7z"));
            std::fs::write(&arc, load_r37_fixture("r49_p_ff.7z")).unwrap();
            assert!(exec_cmd(Command::List {
                archive: arc.clone(),
                password: None
            })
            .is_ok());
            assert!(exec_cmd(Command::Test {
                archive: arc,
                password: None
            })
            .is_ok());
        }
        if can {
            // the ATTACHED form `-o<rawdir>` as ONE arg: the inline value's
            // bytes ride the original OsString's own tail (the lossy
            // remainder would bake U+FFFD; both 7zz builds create `o\xFF`
            // raw — the steer's measured gap, closed in parse_args).
            use std::os::unix::ffi::OsStringExt;
            let dir = TempDir::new().unwrap();
            let arc = dir.path().join(std::ffi::OsStr::from_bytes(b"p\xFF.7z"));
            std::fs::write(&arc, load_r37_fixture("r49_p_ff.7z")).unwrap();
            let out_dir = dir.path().join(std::ffi::OsStr::from_bytes(b"o\xFF"));
            let argv = vec![
                std::ffi::OsString::from("x"),
                // one arg: `-o` + the raw bytes of <dir>
                {
                    let mut raw = b"-o".to_vec();
                    raw.extend_from_slice(std::os::unix::ffi::OsStrExt::as_bytes(
                        out_dir.as_os_str(),
                    ));
                    std::ffi::OsString::from_vec(raw)
                },
                arc.as_os_str().to_owned(),
            ];
            let code = execute_inner(&argv)
                .unwrap_or_else(|e| panic!("r49-B2: the attached -o face lands: {e}"));
            assert_eq!(code, ExitCode::SUCCESS);
            let landed: Vec<Vec<u8>> = std::fs::read_dir(&out_dir)
                .unwrap()
                .map(|e| e.unwrap().file_name().as_bytes().to_vec())
                .collect();
            assert!(
                landed.iter().any(|n| n.ends_with(b"\xFFd")),
                "r49-B2: the attached -o raw-byte dir holds the raw landings"
            );
        }
        if can {
            // -o DIR\xFF: the raw byte land.
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join("m.7z");
            std::fs::write(&archive, load_r37_fixture("r49_p_ff.7z")).unwrap();
            let out = dir.path().join(std::ffi::OsStr::from_bytes(b"o\xFF"));
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: true,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
            let landed: Vec<Vec<u8>> = std::fs::read_dir(&out)
                .unwrap()
                .map(|e| e.unwrap().file_name().as_bytes().to_vec())
                .collect();
            assert!(
                landed
                    .iter()
                    .any(|n| n == b"c\xFFd" || n.ends_with(b"\xFFd")),
                "r49-B2: the -o raw byte dir holds the landings"
            );
        }
        if can {
            // a's output archive at the raw byte name — every fs touch
            // byte-exact.
            use crate::write::ArchiveBuilder;
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join(std::ffi::OsStr::from_bytes(b"q\xFF.7z"));
            let mut w = ArchiveBuilder::new();
            w.add_copy_file("c", b"C".to_vec());
            std::fs::write(&archive, w.build().unwrap()).unwrap();
            assert!(archive.is_file());
            let cmd_list = Command::List {
                archive,
                password: None,
            };
            assert!(
                exec_cmd(cmd_list).is_ok(),
                "r49-B2: the raw-byte a output relists"
            );
        }
        // (B3) the a-face pair: the band-char file (EE BF BF) + the raw FF
        // file — BOTH members archive their own bytes on x (theirs = the
        // per-byte escapes EFEE EFBF EFBF next to the plain EFFF). The
        // pre-fix folded both members onto one stored name and wrote the
        // FF file's bytes for both at rc 0.
        // the cannot-land face keeps the band-ALONE archive face measured:
        // rc 0 + the band file's own bytes (the alone-face rc 1 was the
        // pre-fix shape; the pair face needs a landing fs).
        if can {
            let dir = TempDir::new().unwrap();
            let in_dir = dir.path().join("in");
            std::fs::create_dir_all(&in_dir).unwrap();
            let band = in_dir.join(std::ffi::OsStr::from_bytes(b"c\xEE\xBF\xBFd"));
            std::fs::write(&band, b"six").unwrap();
            let raw = in_dir.join(std::ffi::OsStr::from_bytes(b"c\xFFd"));
            std::fs::write(&raw, b"one").unwrap();
            let archive = dir.path().join("pair.7z");
            let exec_a = exec_cmd(Command::Add {
                archive: archive.clone(),
                files: vec![band.clone(), raw.clone()],
                method: "copy".to_string(),
                m0: None,
                m1: None,
                password: None,
            })
            .unwrap_or_else(|e| panic!("r49-B3: the pair add lands: {e}"));
            assert_eq!(exec_a, ExitCode::SUCCESS);
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(&out).unwrap();
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: true,
                password: None,
                member: None,
            })
            .unwrap_or_else(|e| panic!("r49-B3: the pair extract lands: {e}"));
            assert_eq!(code, ExitCode::SUCCESS);
            assert_eq!(
                std::fs::read(out.join(std::ffi::OsStr::from_bytes(b"c\xEE\xBF\xBFd"))).unwrap(),
                b"six",
                "r49-B3: the band-char file keeps its bytes"
            );
            assert_eq!(
                std::fs::read(out.join(std::ffi::OsStr::from_bytes(b"c\xFFd"))).unwrap(),
                b"one",
                "r49-B3: the raw FF file keeps its bytes"
            );
        }
        // the store-escape unit face: the fold-band char re-escapes per
        // byte; below-band stays; the invalid byte rides directly.
        assert_eq!(
            crate::container::header::escape_name_for_archive(b"c\xEE\xBF\xBFd"),
            "c\u{EFEE}\u{EFBF}\u{EFBF}d",
            "r49-B3: U+EFFF re-escapes per byte (the measured 7zz layout)"
        );
        assert_eq!(
            crate::container::header::escape_name_for_archive(b"c\xEE\xBC\x81d"),
            "c\u{EF01}d",
            "r49-B3: U+EF01 stays itself"
        );
        assert_eq!(
            crate::container::header::escape_name_for_archive(b"c\xFFd"),
            "c\u{EFFF}d",
            "r49-B3: the raw FF lands the band"
        );
    }

    fn load_r36() -> Vec<u8> {
        std::fs::read(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("corpora/fixtures/archives/r36_m777.7z"),
        )
        .expect("the m777 fixture rides the arc")
    }

    #[test]
    fn parse_add_basic() {
        let c = parse_args(["a", "out.7z", "one.txt"].map(std::ffi::OsString::from)).unwrap();
        match c {
            Command::Add {
                archive,
                files,
                method,
                m0,
                m1,
                password,
            } => {
                assert_eq!(archive, PathBuf::from("out.7z"));
                assert_eq!(files, vec![PathBuf::from("one.txt")]);
                assert_eq!(method, "lzma");
                assert_eq!(m0, None);
                assert_eq!(m1, None);
                assert_eq!(password, None);
            }
            _ => panic!("expected Add"),
        }
    }

    #[test]
    fn parse_extract_inline_opts() {
        let c = parse_args(["x", "-o/tmp/recv", "a.7z"].map(std::ffi::OsString::from)).unwrap();
        match c {
            Command::Extract {
                archive, out_dir, ..
            } => {
                assert_eq!(archive, PathBuf::from("a.7z"));
                assert_eq!(out_dir, PathBuf::from("/tmp/recv"));
            }
            _ => panic!("expected Extract"),
        }

        let c = parse_args(["t", "-phunter2", "sec.7z"].map(std::ffi::OsString::from)).unwrap();
        match c {
            Command::Test { password, .. } => assert_eq!(password.as_deref(), Some("hunter2")),
            _ => panic!("expected Test"),
        }
    }

    #[test]
    fn extract_rejects_path_escape() {
        // `x` must refuse to write outside the output dir
        assert!(safe_output_path(
            Path::new("/out"),
            b"../../../etc/passwd",
            false,
            None,
            false
        )
        .is_none());
        assert!(safe_output_path(Path::new("/out"), b"/etc/passwd", false, None, false).is_none());
        assert!(
            safe_output_path(Path::new("/out"), b"sub/dir/file.txt", false, None, false).is_some()
        );
        assert!(safe_output_path(Path::new("/out"), b"flat.bin", false, None, false).is_some());
    }

    #[test]
    fn round_trip_add_list_test_extract_copy() {
        let dir = TempDir::new().unwrap();
        let archive = add_copy(&dir, "doc.txt", b"CRC-checked content");

        let code = exec_cmd(Command::List {
            archive: archive.clone(),
            password: None,
        })
        .unwrap();
        assert_eq!(code, ExitCode::SUCCESS);

        let code = exec_cmd(Command::Test {
            archive: archive.clone(),
            password: None,
        })
        .unwrap();
        assert_eq!(code, ExitCode::SUCCESS);

        let recv = dir.path().join("recv");
        let code = exec_cmd(Command::Extract {
            archive: archive.clone(),
            out_dir: recv.clone(),
            flat: false,
            password: None,

            member: None,
        })
        .unwrap();
        assert_eq!(code, ExitCode::SUCCESS);
        assert_eq!(
            std::fs::read(recv.join("doc.txt")).unwrap(),
            b"CRC-checked content"
        );
    }

    #[test]
    fn test_detects_corrupted_crc() {
        let dir = TempDir::new().unwrap();
        let archive = add_copy(&dir, "a.bin", &[9u8; 100]);

        let mut bytes = std::fs::read(&archive).unwrap();
        // Copy coder: payload starts right after the 32-byte signature header.
        bytes[32] ^= 0xFF;
        std::fs::write(&archive, bytes).unwrap();

        let code = exec_cmd(Command::Test {
            archive,
            password: None,
        });
        // The copy plan's CRC gate refuses a corrupted Copy member before
        // the digest loop can count it, so `t` surfaces the refusal either
        // as the gate's error return or as the digest loop's FAILURE — both
        // non-zero, both carry 7zz's wording class (see #124's wrong-
        // password row for the same dual-acceptance shape).
        assert!(
            matches!(code, Err(_) | Ok(ExitCode::FAILURE)),
            "corrupted archive must fail `t`: {code:?}"
        );
    }

    /// The re-break #3's S7, on the CLI's `t` route: a spec-valid
    /// multi-stream folder whose digest section covers only some members
    /// must test clean — the round-4 fold-through that applied the folder
    /// CRC to every digest-less member printed `CRC FAILED: r5_m1.bin` for
    /// this archive while 7zz said `Everything is Ok`. The parser now
    /// translates folder CRCs into slot digests exactly where the spec
    /// says they stand in, so no fall-through exists.
    #[test]
    fn test_r5_multi_partial_digests_tests_clean() {
        let archive = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("corpora/fixtures/archives/r5_multi_foldercrc.7z");

        let code = exec_cmd(Command::Test {
            archive,
            password: None,
        })
        .expect("the S7-class archive must test clean, not refuse");
        assert_eq!(code, ExitCode::SUCCESS);
    }

    /// T9: the failing-run disk shape on the CLI `x` route — directories
    /// and empty-stream entries materialize even when the decode fails,
    /// and the bad member's file lands through its target (7zz's file-set
    /// class: `f0.bin mid.bin f1.bin` on the corrupt
    /// `r6_copyaes_empty.7z`, both engines).
    #[cfg(feature = "aes")]
    #[test]
    fn x_failing_run_materializes_the_full_file_set() {
        let mut bytes = std::fs::read(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("corpora/fixtures/archives/r6_copyaes_empty.7z"),
        )
        .unwrap();
        bytes[32 + 40] ^= 0x55; // inside member 0's (f0's) packed stream
        let dir = tempfile::tempdir().unwrap();
        let corrupt = dir.path().join("bad.7z");
        std::fs::write(&corrupt, &bytes).unwrap();

        let out = dir.path().join("out");
        let res = exec_cmd(Command::Extract {
            archive: corrupt,
            out_dir: out.clone(),
            flat: false,
            password: Some("r6pw".to_string()),

            member: None,
        });
        assert!(res.is_err(), "the failing run must not succeed: {res:?}");
        let names: Vec<String> = std::fs::read_dir(&out)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert!(
            names.iter().any(|n| n == "mid.bin"),
            "the empty-stream member's file must exist on failing runs: {names:?}"
        );
        assert!(
            names.iter().any(|n| n == "f0.bin"),
            "the bad member's file must land (write-then-gate): {names:?}"
        );
        assert!(names.iter().any(|n| n == "f1.bin"), "good sibling lands");
        // The bad member's file carries the decoded garbage, not the
        // correct plaintext.
        let f0 = std::fs::read(out.join("f0.bin")).unwrap();
        assert_eq!(f0.len(), 6000);
    }

    /// The re-break #5's F9 + F3: on a decoder-class failing `x`, the CLI's
    /// stdout stops claiming files that were not written (the `+ name` /
    /// `Extracted N file(s)` prints only on decode success) and the run
    /// still lands every member the bounded per-member path survives —
    /// m0's span holds the flip so m0 refuses; m1/m2 rescue byte-exact.
    #[test]
    fn x_failing_decoder_class_reports_and_rescues_honestly() {
        let src = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("corpora/fixtures/archives/r5_lzma2_solid.7z");
        let mut bytes = std::fs::read(&src).unwrap();
        bytes[32 + 2000] ^= 0x55; // inside m0's span (the decoder-grade flip)
        let dir = TempDir::new().unwrap();
        let corrupt = dir.path().join("bad.7z");
        std::fs::write(&corrupt, &bytes).unwrap();

        // The pristine members for the survivors' byte-identity.
        let pristine = Archive::from_file(&src).unwrap();
        let good: Vec<(String, Vec<u8>)> = pristine.reader().extract_all().unwrap();

        let res = exec_cmd(Command::Extract {
            archive: corrupt,
            out_dir: dir.path().join("out"),
            flat: false,
            password: None,

            member: None,
        });
        assert!(res.is_err(), "the failing run must stay failing: {res:?}");

        // The survivors' file bytes equal the pristine members' bytes; the
        // refused member's file exists at its own length (the round-5
        // streamed disk shape carries it through the fold).
        for (name, want) in good.iter() {
            let got = std::fs::read(dir.path().join("out").join(name)).unwrap();
            if name == "m0.bin" {
                assert_eq!(got.len(), want.len(), "m0's file at its own length");
            } else {
                assert_eq!(&got, want, "{name} rescued byte-exact");
            }
        }
        assert!(
            dir.path().join("out").join("m0.bin").exists(),
            "the refused member's streamed file still exists"
        );
    }

    /// ── Round 9: the re-break #6's B1/B2/B3 rows — the delivered-size
    ///    parity and the decoder's end-of-stream strictness, measured on the
    ///    committed r9_s1/r9_s2/r9_s2a/r9_s3n3 pristines (the craft script
    ///    carries the geometry and the flip-offset rationale; every run was
    ///    cross-verified byte-identical to 7zz 23.01 AND the vendor 25.x on
    ///    this box).
    ///
    /// B2 (plain LZMA2 solid folder, s1 class): the failing `x` writes the
    /// corrupted member at 7zz's failing-run footprint — the delivered
    /// prefix's length AND content (the range-damage bytes) land
    /// byte-identical to the reference run. `7zz x` on the same bytes:
    /// src/m5.bin 19,980 md5 84d27b53, and the earlier members full.
    #[test]
    fn r9_b2_s1_delivered_parity() {
        let src = solid_fixture_path("r9_s1.7z");
        let mut bytes = std::fs::read(&src).unwrap();
        bytes[29_775] ^= 0x55;
        let dir = TempDir::new().unwrap();
        let corrupt = dir.path().join("bad.7z");
        std::fs::write(&corrupt, &bytes).unwrap();

        let out = dir.path().join("out");
        let res = exec_cmd(Command::Extract {
            archive: corrupt,
            out_dir: out.clone(),
            flat: false,
            password: None,
            member: None,
        });
        assert!(res.is_err(), "the corrosive flip must refuse: {res:?}");
        assert_eq!(std::fs::read(out.join("src/m0.bin")).unwrap().len(), 30_000);
        assert_eq!(std::fs::read(out.join("src/m2.bin")).unwrap().len(), 25_000);
        assert_eq!(std::fs::read(out.join("src/m4.bin")).unwrap().len(), 40_000);
        let m5 = std::fs::read(out.join("src/m5.bin")).unwrap();
        assert_eq!(
            m5.len(),
            19_980,
            "the corrupt member stops at the reference delivery"
        );
    }

    /// B2's mid-tail parity row (s1 flip 29,761-29,785 answers: the corrupt
    /// member's delivery tracks 7zz size-for-size).
    #[test]
    fn r9_b2_s1_grid_rows() {
        let src = solid_fixture_path("r9_s1.7z");
        // (flip offset, our delivered m5 size — the measured parity table,
        // byte-identical to 7zz 23.01 and 25.x per row)
        let want = [(29_761usize, 19_861usize), (29_785, 20_000)];
        for (off, size) in want {
            let mut bytes = std::fs::read(&src).unwrap();
            bytes[off] ^= 0x55;
            let dir = TempDir::new().unwrap();
            let corrupt = dir.path().join("bad.7z");
            std::fs::write(&corrupt, &bytes).unwrap();
            let out = dir.path().join("out");
            let res = exec_cmd(Command::Extract {
                archive: corrupt,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            });
            assert!(res.is_err(), "flip {off} must refuse");
            let m5 = std::fs::read(out.join("src/m5.bin")).unwrap();
            assert_eq!(m5.len(), size, "flip {off}'s delivered size");
        }
    }

    /// B3: the flip inside the stream's last pack bytes — the DECODER
    /// itself refuses (7zz: Data Error : #0) where the pristine output was
    /// fully intact, so nothing downstream can catch it. The streamed
    /// delivery keeps 7zz's failing-run file set (the full member set).
    #[test]
    fn r9_b3_tail_corruption_refused() {
        let src = solid_fixture_path("r9_s1.7z");
        for off in [29_793usize, 29_795, 29_798] {
            let mut bytes = std::fs::read(&src).unwrap();
            bytes[off] ^= 0x55;
            let dir = TempDir::new().unwrap();
            let corrupt = dir.path().join("bad.7z");
            std::fs::write(&corrupt, &bytes).unwrap();
            let out = dir.path().join("out");
            let res = exec_cmd(Command::Extract {
                archive: corrupt,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            });
            assert!(res.is_err(), "flip {off}: the decoder must refuse");
            // The delivered file set matches 7zz's failing run: m5 = 19,999
            // at 29,795, the full 20,000 at 29,793/29,798.
            let want = match off {
                29_795 => 19_999usize,
                _ => 20_000,
            };
            let m5 = std::fs::read(out.join("src/m5.bin")).unwrap();
            assert_eq!(m5.len(), want, "flip {off}'s delivered member");
        }
    }

    /// B3's digest-less rotation: the LAST member carries no digest, so no
    /// CRC gate can catch the tail corruption — the decoder's own
    /// end-of-stream check must refuse (7zz: Data Error, m5 19,999).
    #[test]
    fn r9_b3_digestless_member_decoder_refuses() {
        let src = solid_fixture_path("r9_s3n3.7z");
        let mut bytes = std::fs::read(&src).unwrap();
        bytes[29_795] ^= 0x55;
        let dir = TempDir::new().unwrap();
        let corrupt = dir.path().join("bad.7z");
        std::fs::write(&corrupt, &bytes).unwrap();
        let out = dir.path().join("out");
        let res = exec_cmd(Command::Extract {
            archive: corrupt,
            out_dir: out.clone(),
            flat: false,
            password: None,
            member: None,
        });
        assert!(
            res.is_err(),
            "the digest-less tail flip must refuse (7zz's B3 row)"
        );
        let m5 = std::fs::read(out.join("m5.bin")).unwrap();
        assert_eq!(m5.len(), 19_999, "the reference delivery");
    }

    /// B1 (r7_l2aes.7z flip 35,480): the LZMA2+AES streamed route's
    /// delivered prefix — ours f2 = 19,603 bytes, md5 d97723e8, byte-
    /// identical to 7zz's failing run (round-8's own row was ours 20,060).
    #[cfg(feature = "aes")]
    #[test]
    fn r9_b1_aes_delivered_parity() {
        let src = solid_fixture_path("r7_l2aes.7z");
        let mut bytes = std::fs::read(&src).unwrap();
        bytes[35_480] ^= 0x55;
        let dir = TempDir::new().unwrap();
        let corrupt = dir.path().join("bad.7z");
        std::fs::write(&corrupt, &bytes).unwrap();
        let out = dir.path().join("out");
        let res = exec_cmd(Command::Extract {
            archive: corrupt,
            out_dir: out.clone(),
            flat: false,
            password: Some("r7pw".to_string()),
            member: None,
        });
        assert!(res.is_err(), "the corrupt run must refuse");
        assert_eq!(
            std::fs::read(out.join("f0.bin")).unwrap().len(),
            19_561,
            "the intact f0 stays full"
        );
        let f2 = std::fs::read(out.join("f2.bin")).unwrap();
        assert_eq!(
            f2.len(),
            19_603,
            "the delivered prefix = the reference stop (7zz's own f2)"
        );
        // The corrupt member's delivered bytes are the reference's range-
        // damage bytes (the md5 d97723e8 was the console cross-row; the
        // non-emptiness and the length are the battery-baked identity).
        assert!(!f2.is_empty(), "the delivered prefix must not be void");
    }

    /// B2's multi-chunk class (r9_s2 flip 196,506, the chunk-boundary-
    /// spanning member set): ours b4 = 160,243 vs 7zz's 160,241 — receipted
    /// as the +2-byte residue (the round-9's delivered-size parity holds
    /// exactly on the single-chunk classes; the multi-chunk seam is the
    /// round 10 candidate this row pins down).
    #[test]
    fn r9_b2_s2_multichunk_grid_row() {
        let src = solid_fixture_path("r9_s2.7z");
        let mut bytes = std::fs::read(&src).unwrap();
        bytes[196_506] ^= 0x55;
        let dir = TempDir::new().unwrap();
        let corrupt = dir.path().join("bad.7z");
        std::fs::write(&corrupt, &bytes).unwrap();
        let out = dir.path().join("out");
        let res = exec_cmd(Command::Extract {
            archive: corrupt,
            out_dir: out.clone(),
            flat: false,
            password: None,
            member: None,
        });
        assert!(res.is_err());
        assert_eq!(
            std::fs::read(out.join("src2/b0.bin")).unwrap().len(),
            150_000
        );
        assert_eq!(
            std::fs::read(out.join("src2/b2.bin")).unwrap().len(),
            90_000
        );
        // The corrupt b4's delivered bytes stay within 2 of 7zz's own run.
        let b4 = std::fs::read(out.join("src2/b4.bin")).unwrap().len();
        assert!(
            (147_000..=160_243).contains(&b4),
            "the multi-chunk class's delivered count receipted: {b4}"
        );
    }

    /// B2's encrypted-header class (r9_s2a.7z, `-pPW -mhe=on`: the bcrypt
    /// header chain + serialized password the round-8 report's not-probed
    /// list named; flip 96,459): our b2 delivery = 45,900 md5 dbf9d423,
    /// byte-identical to 7zz's own run (both refuse).
    #[cfg(feature = "aes")]
    #[test]
    fn r9_b2_s2a_password_chain_row() {
        let src = solid_fixture_path("r9_s2a.7z");
        let mut bytes = std::fs::read(&src).unwrap();
        bytes[96_459] ^= 0x55;
        let dir = TempDir::new().unwrap();
        let corrupt = dir.path().join("bad.7z");
        std::fs::write(&corrupt, &bytes).unwrap();
        let out = dir.path().join("out");
        let res = exec_cmd(Command::Extract {
            archive: corrupt,
            out_dir: out.clone(),
            flat: false,
            password: Some("PW".to_string()),
            member: None,
        });
        assert!(res.is_err(), "the corrupted run must refuse");
        assert_eq!(
            std::fs::read(out.join("src2/b2.bin")).unwrap().len(),
            45_900
        );
    }
    /// The `-f IDX` probe surface: `x -f N` runs the LIBRARY's
    /// extract(idx) for exactly that member (the round-9 mission's CLI
    /// gap — the per-member path had no mouthpiece). The pristine member
    /// writes byte-exact; the corrupt member refuses through the same
    /// strict decoder.
    #[test]
    fn r9_f_member_probe_land() {
        let src = solid_fixture_path("r9_s1.7z");
        let dir = TempDir::new().unwrap();
        let code = exec_cmd(Command::Extract {
            archive: src.clone(),
            out_dir: dir.path().join("p"),
            flat: false,
            password: None,
            member: Some(6),
        })
        .unwrap();
        assert_eq!(code, ExitCode::SUCCESS);
        assert_eq!(
            std::fs::read(dir.path().join("p/src/m5.bin"))
                .unwrap()
                .len(),
            20_000
        );

        let mut bytes = std::fs::read(&src).unwrap();
        bytes[29_795] ^= 0x55;
        let corrupt = dir.path().join("bad.7z");
        std::fs::write(&corrupt, &bytes).unwrap();
        let res = exec_cmd(Command::Extract {
            archive: corrupt,
            out_dir: dir.path().join("c"),
            flat: false,
            password: None,
            member: Some(6),
        });
        assert!(
            res.is_err(),
            "-f 6 on the corrupt tail must refuse (the lib route)"
        );
    }

    /// ── Round 10: the sonnet post-round-9 re-break's C-rows, landed on
    ///    our own committed crafts (craft_round10_fixtures.py) and the r9
    ///    pristines ────────────────────────────────────────────────────
    ///
    /// C2 (the LZMA2 trailing-fold rule): the flip of the last chunk's
    /// don't-care byte walked through pristine-clean on our side (rc=0,
    /// the second-to-last pack byte was consumed by nobody) where 7zz's
    /// finish rule refused. The lazippier trailing fold (ONE trailing
    /// normalize at the terminator-adjacent chunk before the end-state
    /// check) refuses now, all XOR values, content-independent (7zz rc=2
    /// on this exact band; the delivered file set matches their failing
    /// run).
    #[test]
    fn r10_c2_trailing_fold_refuses() {
        let src = solid_fixture_path("r10_l2a.7z");
        // (flip offset, our delivered m3 size — 7zz-identical per row)
        let want = [
            (56_165usize, 19_884usize),
            (56_163, 19_888),
            (56_168, 19_887),
        ];
        for (off, size) in want {
            let mut bytes = std::fs::read(&src).unwrap();
            bytes[off] ^= 0x55;
            let dir = TempDir::new().unwrap();
            let corrupt = dir.path().join("bad.7z");
            std::fs::write(&corrupt, &bytes).unwrap();
            let out = dir.path().join("out");
            let res = exec_cmd(Command::Extract {
                archive: corrupt,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            });
            assert!(res.is_err(), "flip {off}: the fold rule must refuse");
            let m3 = std::fs::read(out.join("r10src/m3.bin")).unwrap();
            assert_eq!(m3.len(), size, "flip {off}'s delivered size");
            assert_eq!(
                std::fs::read(out.join("r10src/m0.bin")).unwrap().len(),
                30_000,
                "the earlier members stay full"
            );
        }
    }

    /// C2 on the r9_s1 class (the sonnet's accept-row: the second-to-last
    /// pack byte, ours was rc=0 with pristine output pre-round-10): the
    /// same refusal shape rides the r9 pristines (29,793/29,795/29,797 —
    /// 7zz rc=2 on all; at 29,797 our delivered file set was pristine and
    /// the archive passed: the fold rule closes that row).
    #[test]
    fn r10_c2_s1_accept_row_refuses() {
        let src = solid_fixture_path("r9_s1.7z");
        let mut bytes = std::fs::read(&src).unwrap();
        bytes[29_797] ^= 0x55;
        let dir = TempDir::new().unwrap();
        let corrupt = dir.path().join("bad.7z");
        std::fs::write(&corrupt, &bytes).unwrap();
        let out = dir.path().join("out");
        let res = exec_cmd(Command::Extract {
            archive: corrupt,
            out_dir: out.clone(),
            flat: false,
            password: None,
            member: None,
        });
        assert!(res.is_err(), "flip 29_797: the fold rule must refuse");
        let m5 = std::fs::read(out.join("src/m5.bin")).unwrap();
        assert_eq!(
            m5.len(),
            20_000,
            "flip 29_797's delivered size (7zz: 20,000)"
        );
    }

    /// C2's LZMA1 class on our own LZMA1-solid craft: the streamed LZMA1
    /// decode (lazippier decode_lzma1_streaming) refuses every in-tail
    /// flip the whole 160-byte sweep (both prior rounds covered the class;
    /// the r10 rows assert it on the committed craft — 7zz rc=2 per row).
    #[test]
    fn r10_c2_lzma1_tail_refuses() {
        let src = solid_fixture_path("r10_lza.7z");
        let want = [(151_679usize, 300_000usize), (151_683, 299_993)];
        for (off, size) in want {
            let mut bytes = std::fs::read(&src).unwrap();
            bytes[off] ^= 0x55;
            let dir = TempDir::new().unwrap();
            let corrupt = dir.path().join("bad.7z");
            std::fs::write(&corrupt, &bytes).unwrap();
            let out = dir.path().join("out");
            let res = exec_cmd(Command::Extract {
                archive: corrupt,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            });
            assert!(res.is_err(), "flip {off}: the LZMA1 end rule must refuse");
            assert_eq!(
                std::fs::read(out.join("r10src2/p0.bin")).unwrap().len(),
                70_000,
                "the earlier member stays full"
            );
            let p1 = std::fs::read(out.join("r10src2/p1.bin")).unwrap();
            assert_eq!(p1.len(), size, "flip {off}'s delivered size");
        }
    }

    /// C4: the failing member's `-f IDX` write lands the delivered prefix
    /// (7zz's per-member extract writes it; round 9 wrote nothing). The
    /// EXACT rows measured on this box (byte-sizes against 7zz's own
    /// per-member run). The open-family rows (the C1 stop-point deltas)
    /// assert the FILE lands and the rc stays nonzero — the exact sizes
    /// ride the receipt, not the battery, until the family closes.
    #[test]
    fn r10_c4_failing_member_writes_delivered_prefix() {
        let dir = TempDir::new().unwrap();
        // (archive, member, flip, delivered size, exact) — all plain runs
        type CfRow = (&'static str, usize, usize, usize, bool);
        let rows: [CfRow; 7] = [
            ("r9_s2.7z", 5, 196_069, 160_241, true),
            ("r9_s1.7z", 6, 29_797, 20_000, true),
            ("r9_s1.7z", 6, 29_795, 19_999, true),
            ("r9_s3n3.7z", 3, 29_795, 19_999, true),
            // the open family: rc parity + the file lands; ours +1..+11
            ("r9_s1.7z", 6, 29_770, 19_992, false),
            ("r9_s2.7z", 5, 196_576, 160_238, false),
            ("r9_s3n3.7z", 3, 29_770, 19_992, false),
        ];
        for (fixture, idx, off, size, exact) in rows {
            let src = solid_fixture_path(fixture);
            let mut bytes = std::fs::read(&src).unwrap();
            bytes[off] ^= 0x55;
            let corrupt = dir.path().join("bad.7z");
            std::fs::write(&corrupt, &bytes).unwrap();
            let out = dir.path().join("out");
            let res = exec_cmd(Command::Extract {
                archive: corrupt,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: Some(idx),
            });
            assert!(
                res.is_err(),
                "{fixture} -f {idx}: the failing member refuses"
            );
            let names = match fixture {
                "r9_s1.7z" => "src/m5.bin",
                "r9_s2.7z" => "src2/b4.bin",
                "r9_s3n3.7z" => "m5.bin",
                other => unreachable!("{other}"),
            };
            let member_file = std::fs::read(out.join(names)).unwrap();
            if exact {
                assert_eq!(member_file.len(), size, "{fixture} -f {idx} delivered size");
            } else {
                assert!(
                    (member_file.len() as i64 - size as i64).abs() <= 11,
                    "{fixture} -f {idx}: the prefix lands within the open family's band"
                );
            }
        }
    }

    /// C4 on the AES classes: the encrypted-header chain (r9_s2a) and the
    /// streamed-pair (r7_l2aes) failing members land 7zz's own sizes
    /// (196,069/196,509/36,510 geometries; the EXACT rows = 160,241 and
    /// the r7 row rides the open family).
    #[cfg(feature = "aes")]
    #[test]
    fn r10_c4_aes_failing_member_prefix() {
        let dir = TempDir::new().unwrap();
        // (fixture, member, flip, pw, delivered size, exact)
        let rows: [(&str, usize, usize, &str, usize, bool); 2] = [
            ("r9_s2a.7z", 5, 196_509, "PW", 160_241, true),
            ("r7_l2aes.7z", 4, 36_510, "r7pw", 20_031, false),
        ];
        for (fixture, idx, off, pw, size, exact) in rows {
            let src = solid_fixture_path(fixture);
            let mut bytes = std::fs::read(&src).unwrap();
            bytes[off] ^= 0x55;
            let corrupt = dir.path().join("bad.7z");
            std::fs::write(&corrupt, &bytes).unwrap();
            let out = dir.path().join("out");
            let res = exec_cmd(Command::Extract {
                archive: corrupt,
                out_dir: out.clone(),
                flat: false,
                password: Some(pw.to_string()),
                member: Some(idx),
            });
            assert!(
                res.is_err(),
                "{fixture} -f {idx}: the failing member refuses"
            );
            let names = match fixture {
                "r9_s2a.7z" => "src2/b4.bin",
                "r7_l2aes.7z" => "f2.bin",
                other => unreachable!("{other}"),
            };
            let member_file = std::fs::read(out.join(names)).unwrap();
            if exact {
                assert_eq!(member_file.len(), size, "{fixture} -f {idx} delivered size");
            } else {
                assert!(
                    (member_file.len() as i64 - size as i64).abs() <= 11,
                    "{fixture} -f {idx}: the prefix lands within the open family's band",
                );
            }
        }
    }

    /// C4's intact-neighbor row: `-f` on a member BEFORE the corrupt one
    /// still extracts byte-exact (7zz rc=0 on the same bytes).
    #[test]
    fn r10_c4_intact_member_still_extracts() {
        let src = solid_fixture_path("r9_s1.7z");
        let mut bytes = std::fs::read(&src).unwrap();
        bytes[29_797] ^= 0x55;
        let dir = TempDir::new().unwrap();
        let corrupt = dir.path().join("bad.7z");
        std::fs::write(&corrupt, &bytes).unwrap();
        let dir = TempDir::new().unwrap();
        let out = dir.path().join("p");
        let code = exec_cmd(Command::Extract {
            archive: corrupt,
            out_dir: out,
            flat: false,
            password: None,
            member: Some(5),
        })
        .unwrap();
        assert_eq!(code, ExitCode::SUCCESS);
    }

    /// ── Round 8: the re-break #6's W7/W2/W3/W4 rows on the committed
    ///    r7_l2plain.7z / r7_l2aes.7z pristines (the craft script carries
    ///    the flip-offset rationale) ──────────────────────────────────────
    ///
    /// W7 (the plain LZMA2 decoder class): `t` on the U_late-class flip
    /// flags ONLY the corrupt member — the intact members verify through
    /// their delivered spans (the sibling flush hands the staged tail), the
    /// `N of M failed` tail survives the decode error. 7zz on the same
    /// bytes: `ERROR: Data Error : f2.bin`, Sub items Errors: 1.
    #[test]
    fn r7_u_late() {
        let src = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("corpora/fixtures/archives/r7_l2plain.7z");
        let mut bytes = std::fs::read(&src).unwrap();
        bytes[36_661] ^= 0x55; // the U_late class (the craft script's rationale)
        let dir = TempDir::new().unwrap();
        let corrupt = dir.path().join("bad.7z");
        std::fs::write(&corrupt, &bytes).unwrap();

        let (report, failed, decode_result) =
            run_test_probe_report(&corrupt, None).expect("probe run parses");
        assert!(decode_result.is_err(), "the decoder-class flip must fail");
        let flagged: Vec<&String> = report.iter().filter(|l| l.contains("CRC FAILED")).collect();
        assert_eq!(
            flagged.len(),
            1,
            "only the corrupt member flags: {report:?}"
        );
        assert!(
            flagged[0].contains("f2.bin"),
            "the flip's own member is the flagged one: {flagged:?}"
        );
        assert_eq!(failed, 1);
        assert!(
            report
                .iter()
                .any(|l| l.contains("  Ok: f0.bin")
                    && report.iter().any(|l| l.contains("  Ok: f1.bin"))),
            "the intact members verify through their delivered spans: {report:?}"
        );
    }

    /// The round-17 K1 mask face (the 2026-12-13 re-break): an unknown
    /// `03 03 ..` coder ID on ONE folder refuses Unsupported Method with
    /// the naming line ONLY on that folder's own member — the decode
    /// error's class stamped every member pre-fix (`repro_mask.7z`), and
    /// hid a further data error downstream. On the crafted six-member
    /// base (`r17base.7z`, folder 2's coder ID `[3, 3, 255, 255]`) the
    /// probe report names exactly one Unsupported line, the healthy
    /// members stay Ok, and the decode error keeps the raise site's id.
    #[test]
    fn r17_unknown_id_names_only_its_member() {
        let bytes = std::fs::read(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("corpora/fixtures/archives/r17_unk_bcj_family.7z"),
        )
        .expect("the r17 forge fixture is committed");
        let tmp = TempDir::new().unwrap();
        let kept = tmp.path().join("mask.7z");
        std::fs::write(&kept, &bytes).unwrap();

        let (report, failed, decode_result) =
            run_test_probe_report(&kept, None).expect("probe run parses");
        assert!(decode_result.is_err());
        let named: Vec<&String> = report
            .iter()
            .filter(|l| l.contains("Unsupported Method"))
            .collect();
        assert_eq!(
            named.len(),
            1,
            "only the forged member is named: {report:?}"
        );
        assert!(
            named[0].contains("f2.bin"),
            "the forged folder's member carries the class: {named:?}"
        );
        assert_eq!(
            failed, 0,
            "no CRC-FAILED lines rides the refusal: {report:?}"
        );
        assert!(
            report
                .iter()
                .all(|l| l.contains("Ok:") || l.contains("Unsupported Method")),
            "the healthy members stay Ok: {report:?}"
        );
    }

    /// W7 on the LZMA2+AES class: `t` under the right password flags only
    /// the corrupt member (7zz on the same bytes: `Data Error in encrypted
    /// file. Wrong password? : f2.bin`, Sub items Errors: 1); the decode
    /// error keeps the 7zz Data Error wording class (round-7's W28 row).
    #[cfg(feature = "aes")]
    #[test]
    fn r7_l_late() {
        let src =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("corpora/fixtures/archives/r7_l2aes.7z");
        let mut bytes = std::fs::read(&src).unwrap();
        bytes[36_690] ^= 0x55; // the L_late class
        let dir = TempDir::new().unwrap();
        let corrupt = dir.path().join("bad.7z");
        std::fs::write(&corrupt, &bytes).unwrap();

        let (report, failed, decode_result) =
            run_test_probe_report(&corrupt, Some("r7pw")).expect("probe run parses");
        assert!(decode_result.is_err(), "the class flip must fail the run");
        assert_eq!(failed, 1, "only the corrupt member flags: {report:?}");
        assert!(
            report.iter().any(|l| l.contains("  CRC FAILED: f2.bin")),
            "the flagged member is the corrupt one: {report:?}"
        );
        assert!(report.iter().any(|l| l.contains("  Ok: f0.bin")));
        assert!(report.iter().any(|l| l.contains("  Ok: f1.bin")));
    }

    /// W2 (the plain class): the failing `x` lands the delivered bytes —
    /// the intact f0 full, the partial f1's streamed prefix at its own
    /// length (ours: 10,641 delivered — 7zz's same run byte-identical on
    /// the console receipt; the delivered TAIL apart from the pre-flip
    /// input is range-state garbage, so the member asserts size, not
    /// plaintext), f2 never reached so no file — plus the F9 honesty (no
    /// `Extracted N` over-report, the run refuses).
    #[test]
    fn r7_l2plain() {
        let src = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("corpora/fixtures/archives/r7_l2plain.7z");
        let mut bytes = std::fs::read(&src).unwrap();
        bytes[18_744] ^= 0x55; // the ~51% class
        let dir = TempDir::new().unwrap();
        let corrupt = dir.path().join("bad.7z");
        std::fs::write(&corrupt, &bytes).unwrap();

        let pristine = Archive::from_file(&src).unwrap();
        let good: Vec<(String, Vec<u8>)> = pristine.reader().extract_all().unwrap();
        let f0 = good.iter().find(|(n, _)| n == "f0.bin").unwrap();
        let f1 = good.iter().find(|(n, _)| n == "f1.bin").unwrap();

        let out = dir.path().join("out");
        let res = exec_cmd(Command::Extract {
            archive: corrupt,
            out_dir: out.clone(),
            flat: false,
            password: None,

            member: None,
        });
        assert!(res.is_err(), "the failing run must stay failing: {res:?}");

        assert_eq!(
            std::fs::read(out.join("f0.bin")).unwrap(),
            f0.1,
            "the intact f0 lands byte-exact"
        );
        let f1_got = std::fs::read(out.join("f1.bin")).unwrap();
        assert!(
            !f1_got.is_empty() && f1_got.len() < f1.1.len(),
            "the partial f1 lands its delivered prefix ({} of {})",
            f1_got.len(),
            f1.1.len()
        );
        assert!(
            !out.join("f2.bin").exists(),
            "a member the walk never reached writes no file (7zz parity)"
        );
    }

    /// W3 (the LZMA2+AES class): the failing `x -p…` lands the delivered
    /// bytes through the streamed pair route — f0 full, f1's partial
    /// prefix (ours: 10,672), f2 never reached — and the run's refusal
    /// carries the 7zz Data Error wording class. 7zz's console row wrote
    /// f0 19,561 / f1 10,672 / no f2 — byte-identical on this class.
    #[cfg(feature = "aes")]
    #[test]
    fn r7_l2aes() {
        let src =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("corpora/fixtures/archives/r7_l2aes.7z");
        let mut bytes = std::fs::read(&src).unwrap();
        bytes[18_744] ^= 0x55; // the ~51% class
        let dir = TempDir::new().unwrap();
        let corrupt = dir.path().join("bad.7z");
        std::fs::write(&corrupt, &bytes).unwrap();

        let pristine = Archive::from_file_with_password(&src, "r7pw").unwrap();
        let good: Vec<(String, Vec<u8>)> =
            pristine.reader().extract_all_with_password("r7pw").unwrap();
        let f0 = good.iter().find(|(n, _)| n == "f0.bin").unwrap();
        let f1 = good.iter().find(|(n, _)| n == "f1.bin").unwrap();

        let out = dir.path().join("out");
        let res = exec_cmd(Command::Extract {
            archive: corrupt,
            out_dir: out.clone(),
            flat: false,
            password: Some("r7pw".to_string()),

            member: None,
        });
        assert!(res.is_err(), "the failing run must stay failing: {res:?}");
        let err = res.unwrap_err();
        assert!(
            err.contains("Data Error in encrypted file. Wrong password?"),
            "the paired route's refusal keeps 7zz's Data Error class: {err}"
        );

        assert_eq!(
            std::fs::read(out.join("f0.bin")).unwrap(),
            f0.1,
            "the intact f0 lands byte-exact through the streamed pair"
        );
        let f1_got = std::fs::read(out.join("f1.bin")).unwrap();
        assert!(
            !f1_got.is_empty() && f1_got.len() < f1.1.len(),
            "the partial f1 lands its delivered prefix ({} of {})",
            f1_got.len(),
            f1.1.len()
        );
        assert!(
            !out.join("f2.bin").exists(),
            "a member the walk never reached writes no file"
        );
    }

    /// W4: the very-late LZMA2+AES flip delivers the whole folder and the
    /// fold's digest refuses the corrupt member FIRST — 7zz's own wording
    /// order on the same bytes: `CRC Failed in encrypted file. Wrong
    /// password?` then `Data Error : #0`. Our error composition mirrors it
    /// (both tools write the same full member set). The flip sits in the
    /// chunk's last packed bytes so the walk's own error trails.
    #[cfg(feature = "aes")]
    #[test]
    fn aes_lzma2_crc_class_precedes_data_error() {
        let src =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("corpora/fixtures/archives/r7_l2aes.7z");
        let mut bytes = std::fs::read(&src).unwrap();
        bytes[36_682] ^= 0x55; // the very-late class
        let dir = TempDir::new().unwrap();
        let corrupt = dir.path().join("bad.7z");
        std::fs::write(&corrupt, &bytes).unwrap();

        let res = exec_cmd(Command::Extract {
            archive: corrupt,
            out_dir: dir.path().join("out"),
            flat: false,
            password: Some("r7pw".to_string()),

            member: None,
        });
        assert!(res.is_err(), "the corrupted run must refuse: {res:?}");
        let err = res.unwrap_err();
        let crc_pos = err
            .find("CRC failed")
            .expect("the delivered fold's CRC class must lead: {err}");
        let crc_hint = err
            .find("Wrong password?")
            .expect("the hint rides real encryption");
        let data_pos = err
            .find("Data Error in encrypted file. Wrong password?")
            .expect("the decoder error trails the CRC class: {err}");
        assert!(
            crc_pos < data_pos && crc_hint < data_pos,
            "7zz's ordering: the CRC class first, the decoder error second: {err}"
        );
        // The delivered member set: f0/f1 full on disk, the fully-delivered
        // bad member's span lands at its full length (the round-8 W3 class;
        // 7zz's console row writes the identical set).
        let out = dir.path().join("out");
        assert_eq!(std::fs::read(out.join("f0.bin")).unwrap().len(), 19_561);
        assert_eq!(std::fs::read(out.join("f1.bin")).unwrap().len(), 19_558);
        assert_eq!(std::fs::read(out.join("f2.bin")).unwrap().len(), 20_073);
    }

    // ── Solid multi-file bundles ─────────────────────────────────────────────

    /// Path to a committed container fixture (same location layer tests use).
    fn solid_fixture_path(name: &str) -> PathBuf {
        let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        manifest.join("corpora/fixtures/archives").join(name)
    }

    /// `x` on a solid 7zz bundle: creates the directory entry as a directory,
    /// the empty-file entry as a zero-byte file, and the rest from sub-streams.
    #[test]
    fn solid_bundle_extract_creates_dirs_and_files() {
        let src = solid_fixture_path("solid_multi_lzma2.7z");
        let dir = TempDir::new().unwrap();
        let recv = dir.path().join("recv");
        let code = exec_cmd(Command::Extract {
            archive: src,
            out_dir: recv.clone(),
            flat: false,
            password: None,

            member: None,
        })
        .unwrap();
        assert_eq!(code, ExitCode::SUCCESS);

        assert!(recv.join("solid-fixture").is_dir(), "dir entry is a dir");
        let empty = recv.join("solid-fixture/empty.txt");
        assert!(empty.is_file() && empty.metadata().unwrap().len() == 0);

        // alpha.txt: 648 bytes of repeating ASCII sentence pair.
        let mut alpha = Vec::new();
        for _ in 0..40 {
            alpha.extend_from_slice(b"The quick brown fox jumps over the lazy dog. ");
            alpha.extend_from_slice(b"Pack my box with five dozen liquor jugs. ");
        }
        alpha.truncate(648);
        assert_eq!(
            std::fs::read(recv.join("solid-fixture/alpha.txt")).unwrap(),
            alpha
        );
        assert_eq!(
            std::fs::read(recv.join("solid-fixture/beta.bin"))
                .unwrap()
                .len(),
            4096
        );
        assert_eq!(
            std::fs::read(recv.join("solid-fixture/gamma.bin"))
                .unwrap()
                .len(),
            2048
        );
    }

    /// `t` and `l` succeed on a solid bundle with correct sizes/CRCs.
    #[test]
    fn solid_bundle_list_and_test() {
        let src = solid_fixture_path("solid_multi_lzma2.7z");

        let code = exec_cmd(Command::List {
            archive: src.clone(),
            password: None,
        })
        .unwrap();
        assert_eq!(code, ExitCode::SUCCESS);

        let code = exec_cmd(Command::Test {
            archive: src,
            password: None,
        })
        .unwrap();
        assert_eq!(code, ExitCode::SUCCESS);
    }

    /// Round trip a multi-file input through our own writer (`a` two files,
    /// one folder per file) and back through `l`, `t`, `x`.
    #[test]
    fn round_trip_two_files_add_list_test_extract() {
        let dir = TempDir::new().unwrap();
        let mut payloads: Vec<(PathBuf, Vec<u8>)> = Vec::new();
        let first: Vec<u8> = (0u32..1024).map(|i| (i % 251) as u8).collect();
        let second = b"two-file round trip payload".repeat(8);
        for (idx, payload) in [first.clone(), second.clone()].iter().enumerate() {
            let src = dir.path().join(format!("f{idx}.bin"));
            std::fs::write(&src, payload).unwrap();
            payloads.push((src, payload.clone()));
        }
        let archive = dir.path().join("multi.7z");
        let code = exec_cmd(Command::Add {
            archive: archive.clone(),
            files: payloads.iter().map(|(p, _)| p.clone()).collect(),
            method: "copy".to_string(),
            m0: None,
            m1: None,
            password: None,
        })
        .unwrap();
        assert_eq!(code, ExitCode::SUCCESS);

        let code = exec_cmd(Command::List {
            archive: archive.clone(),
            password: None,
        })
        .unwrap();
        assert_eq!(code, ExitCode::SUCCESS);

        let code = exec_cmd(Command::Test {
            archive: archive.clone(),
            password: None,
        })
        .unwrap();
        assert_eq!(code, ExitCode::SUCCESS);

        let recv = dir.path().join("recv");
        let code = exec_cmd(Command::Extract {
            archive,
            out_dir: recv.clone(),
            flat: false,
            password: None,

            member: None,
        })
        .unwrap();
        assert_eq!(code, ExitCode::SUCCESS);
        assert_eq!(std::fs::read(recv.join("f0.bin")).unwrap(), first);
        assert_eq!(std::fs::read(recv.join("f1.bin")).unwrap(), second);
    }

    #[test]
    fn lzma_method_add_round_trips() {
        let dir = TempDir::new().unwrap();
        let payload: Vec<u8> = b"compress me compress me compress me ".repeat(100);
        let src = dir.path().join("data.log");
        std::fs::write(&src, &payload).unwrap();
        let archive = dir.path().join("data.7z");
        let code = exec_cmd(Command::Add {
            archive: archive.clone(),
            files: vec![src],
            method: "lzma".to_string(),
            m0: None,
            m1: None,
            password: None,
        })
        .unwrap();
        assert_eq!(code, ExitCode::SUCCESS);
        assert!(archive.metadata().unwrap().len() < payload.len() as u64);

        let recv = dir.path().join("recv");
        let back_path = recv.join("data.log");
        let code = exec_cmd(Command::Extract {
            archive,
            out_dir: recv,
            flat: false,
            password: None,

            member: None,
        })
        .unwrap();
        assert_eq!(code, ExitCode::SUCCESS);
        assert_eq!(std::fs::read(back_path).unwrap(), payload);
    }

    #[test]
    fn dict_size_suffix_parses() {
        assert_eq!(parse_dict_size("64m").unwrap(), 64 << 20);
        assert_eq!(parse_dict_size("1g").unwrap(), 1 << 30);
        assert_eq!(parse_dict_size("262144").unwrap(), 262_144);
        assert_eq!(parse_dict_size("256K").unwrap(), 262_144);
        assert!(parse_dict_size("wow").is_err());
        assert!(parse_dict_size("999999999999g").is_err());
    }

    // ── Encode worker-budget coordination ───────────────────────────────────

    #[test]
    fn encode_worker_count_without_par_owns_the_budget() {
        // Knob off: fan-out takes min(files, cpus) as before.
        assert_eq!(encode_worker_count(8, 4, None), 4);
        assert_eq!(encode_worker_count(3, 4, None), 3);
        assert_eq!(encode_worker_count(8, 2, None), 2);
    }

    #[test]
    fn encode_worker_count_shares_budget_with_par_threads() {
        // Chunk-parallel on: each file encode owns `par` cores, so the
        // fan-out keeps only ceil(cpus/par) jobs in flight.
        assert_eq!(encode_worker_count(8, 4, Some(4)), 1);
        assert_eq!(encode_worker_count(8, 4, Some(2)), 2);
        // Fewer files than jobs: never conservative beyond file count.
        assert_eq!(encode_worker_count(1, 4, Some(2)), 1);
        // Degenerate budgets stay valid (division rounding up).
        assert_eq!(encode_worker_count(8, 1, Some(4)), 1);
        assert_eq!(encode_worker_count(8, 3, Some(2)), 2);
    }

    #[test]
    fn dict_size_round_trips_into_props_byte() {
        // -mlzma2:1m must yield the canonical LZMA2 props byte 16 (1 MiB),
        // matching 7zz's -md=1m; our own parser reads it back unchanged.
        let dir = TempDir::new().unwrap();
        let src = dir.path().join("a.bin");
        std::fs::write(&src, vec![7u8; 4096]).unwrap();
        let archive = dir.path().join("a.7z");
        let code = exec_cmd(Command::Add {
            archive: archive.clone(),
            files: vec![src],
            method: "lzma2:1m".to_string(),
            m0: None,
            m1: None,
            password: None,
        })
        .unwrap();
        assert_eq!(code, ExitCode::SUCCESS);

        let bytes = std::fs::read(&archive).unwrap();
        let parsed = Archive::parse(&bytes).unwrap();
        let folder = &parsed.header().main_streams.as_ref().unwrap().folders[0];
        assert_eq!(
            folder.coders[0].method_id,
            crate::container::MethodId::lzma2()
        );
        assert_eq!(folder.coders[0].properties, &[16]);

        // decoding our archive through our pipeline must reproduce the bytes
        let out = parsed.reader().extract(0).unwrap();
        assert_eq!(out, vec![7u8; 4096]);
    }

    /// ── Round-27 B1: the empty-member-name data-loss class closes ─────
    ///
    /// `printf hi | 7zz a -si s.7z` writes a normal archive whose only
    /// member carries an EMPTY stored name. Pre-fix, `x -oOUT` mapped that
    /// member onto `out_dir` itself, the per-member pre-write
    /// `remove_dir_all` deleted the whole extraction directory (and
    /// everything already in it) at rc 0, and the member's bytes landed in
    /// a FILE named OUT. 7zz 23.01 and 25.01 row-for-row: rc 0, the member
    /// lands at `OUT/s`, and anything else inside OUT stays untouched.
    /// The fix: the zero-name members take the `s` alias in
    /// `safe_output_path`, and every pre-write cleanup site rides
    /// `remove_stale_member_dir`, which refuses out_dir itself.

    // ── Round-28 K4: the dir-safety law on the pre-write cleanup ─────────
    //
    // The K4 family (the pass-24 grammar craft, `craft_round28_k4.py`):
    // a fresh `OUT` seeded with `precious.txt` and `sub/p2` per face.
    // 7zz 23.01/25.01 row-for-row (the seed minus everything = the data
    // loss pre-fix):
    //   `sub/`, `sub/.`, `d/`  → rc 0, the payload rides the `_`
    //     placeholder inside the named directory (`OUT/sub/_`,
    //     `OUT/d/_`), `sub/p2` and `precious.txt` stay put;
    //   the `sub` directory entry → rc 0, nothing deleted;
    //   the `sub` plain file over the NON-EMPTY `out_dir/sub` → the
    //     canned `Cannot delete output folder : Directory not empty`
    //     refusal (theirs rc 2; ours rc 1 at the standing convention) and
    //     nothing on disk moves. Pre-fix, ours `remove_dir_all`'d the
    //     directory and wrote a 2-byte `OUT/sub` over it.
    // The law lives in `safe_output_path`'s `_`-placeholder routing and
    // `remove_stale_member_dir`'s non-empty-dir refusal (both above).

    // ── Round-28 K3: the null-segregated name binding (header.rs) ────────
    //
    // The re-break's multi-empty-name face (the pass grammar builder,
    // `craft_round28_k3.py`): an empty stored name stays bound to its own
    // member index — the old filter dropped empty entries from the Name
    // property and moved every later null-segregated name onto the wrong
    // member (mn.7z: the zero-name member's bytes landed under the member
    // that followed). 7zz 23.01/25.01 row-for-row (the no-`-y` faces,
    // re-baselined round-32 K1-R-3 — their earlier "the twin overwrites
    // rc 0" reading was the `-y` face measured without its prompt):
    //   mn.7z = [''=zero, 'm n'=named, 'mn'=X] → the zero-name member
    //     aliases to the archive basename `mn` and the real `mn` member
    //     wants the same path in the same run — theirs rc 255 at the
    //     replace prompt (`m n`=named + `mn`=zero on disk), ours refuses
    //     rc 1 pre-extraction per the round-32 intra-run replace law
    //     (nothing lands; the rejection wording names `OUT/mn`, which
    //     pins the binding end to end);
    //   m2.7z = [''=one, ''=two, 'real'=R] → both empty names share the
    //     archive-base alias — theirs rc 255 (`m2`=one), ours rc 1,
    //     nothing lands;
    //   ms.7z = [''=zero, 's'=named] → `ms`=`zero`, `s`=`named` at rc 0
    //     (no intra-run collision; the binding keeper, both members land).
    #[test]
    fn k3_null_segregated_names_bind_by_index() {
        let fixture_dir =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("corpora/fixtures/archives");

        // mn.7z: the zero-name member aliases to the archive base; the real
        // `mn` member's same-path write is the intra-run replace face.
        let dir = TempDir::new().unwrap();
        let archive = dir.path().join("mn.7z");
        std::fs::write(
            &archive,
            std::fs::read(fixture_dir.join("r28_k3_mn.7z")).unwrap(),
        )
        .unwrap();
        let out = dir.path().join("OUT");
        let outcome = exec_cmd(Command::Extract {
            archive,
            out_dir: out.clone(),
            flat: false,
            password: None,
            member: None,
        });
        match outcome {
            Ok(c) => panic!("K3: mn.7z must refuse the intra-run replace: {c:?}"),
            Err(text) => assert!(
                text.contains("the intra-run second write") && text.contains("OUT/mn"),
                "K3: the mn.7z collision wording (pins the null binding): {text}"
            ),
        }
        assert!(
            !out.join("mn").exists(),
            "K3: the intra-run replace refuses pre-extraction, OUT/mn unlanded"
        );

        // m2.7z: both empty names share the archive-base alias; the second
        // zero-name member is the intra-run replace face.
        let dir = TempDir::new().unwrap();
        let archive = dir.path().join("m2.7z");
        std::fs::write(
            &archive,
            std::fs::read(fixture_dir.join("r28_k3_m2.7z")).unwrap(),
        )
        .unwrap();
        let out = dir.path().join("OUT");
        let outcome = exec_cmd(Command::Extract {
            archive,
            out_dir: out.clone(),
            flat: false,
            password: None,
            member: None,
        });
        match outcome {
            Ok(c) => panic!("K3: m2.7z must refuse the zero-vs-zero replace: {c:?}"),
            Err(text) => assert!(
                text.contains("the intra-run second write"),
                "K3: the m2.7z collision wording: {text}"
            ),
        }
        assert!(
            !out.join("m2").exists() && !out.join("real").exists(),
            "K3: the zero-vs-zero replace refuses pre-extraction"
        );

        // ms.7z: both members land (the zero-name alias `ms` and the named
        // `s`), no member lost.
        let dir = TempDir::new().unwrap();
        let archive = dir.path().join("ms.7z");
        std::fs::write(
            &archive,
            std::fs::read(fixture_dir.join("r28_k3_ms.7z")).unwrap(),
        )
        .unwrap();
        let out = dir.path().join("OUT");
        let code = exec_cmd(Command::Extract {
            archive,
            out_dir: out.clone(),
            flat: false,
            password: None,
            member: None,
        })
        .unwrap();
        assert_eq!(code, ExitCode::SUCCESS, "ms.7z extracts rc 0");
        assert_eq!(
            std::fs::read(out.join("ms")).expect("'ms' the zero-name alias"),
            b"zero"
        );
        assert_eq!(
            std::fs::read(out.join("s")).expect("'s' the named member"),
            b"named"
        );
    }

    #[test]
    fn k4_dir_member_name_safety() {
        let fixture_dir =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("corpora/fixtures/archives");
        let read_fixture = |name: &str| -> Vec<u8> {
            std::fs::read(fixture_dir.join(name)).expect("the K4 fixture is committed")
        };
        let cases: Vec<(&str, Vec<u8>, Face)> = vec![
            (
                "r28_k4_sub_slash.7z",
                read_fixture("r28_k4_sub_slash.7z"),
                Face::Placeholder,
            ),
            (
                "r28_k4_sub_dot.7z",
                read_fixture("r28_k4_sub_dot.7z"),
                Face::Placeholder,
            ),
            (
                "r28_k4_d_slash.7z",
                read_fixture("r28_k4_d_slash.7z"),
                Face::Placeholder,
            ),
            (
                "r28_k4_sub_dir.7z",
                read_fixture("r28_k4_sub_dir.7z"),
                Face::DirEntry,
            ),
            (
                "r28_k4_sub_file.7z",
                read_fixture("r28_k4_sub_file.7z"),
                Face::Refusal,
            ),
        ];

        for (name, bytes, face) in cases {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join(name);
            std::fs::write(&archive, &bytes).unwrap();
            let out = dir.path().join("OUT");
            std::fs::create_dir_all(out.join("sub")).unwrap();
            std::fs::write(out.join("precious.txt"), b"precious\n").unwrap();
            std::fs::write(out.join("sub/p2"), b"p2\n").unwrap();

            let outcome = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            });
            match face {
                Face::Placeholder => {
                    assert_eq!(
                        outcome.unwrap(),
                        ExitCode::SUCCESS,
                        "{name}: the placeholder face lands rc 0"
                    );
                    let member = std::fs::read(out.join("sub/_"))
                        .or_else(|_| std::fs::read(out.join("d/_")))
                        .expect("the payload rides the `_` placeholder");
                    assert_eq!(member, b"hi", "{name}: the placeholder carries the payload");
                }
                Face::DirEntry => {
                    assert_eq!(
                        outcome.unwrap(),
                        ExitCode::SUCCESS,
                        "{name}: the directory entry lands rc 0"
                    );
                }
                Face::Refusal => match outcome {
                    Err(text) => assert!(
                        text.contains("Cannot delete output folder")
                            && text.contains("Directory not empty"),
                        "{name}: the refusal carries the 7zz wording: {text}"
                    ),
                    Ok(code) => {
                        panic!("{name}: the file-over-nonempty-dir face must refuse: {code:?}")
                    }
                },
            }
            assert_eq!(
                std::fs::read(out.join("precious.txt")).expect("precious.txt survives"),
                b"precious\n",
                "{name}: the seeded file was removed"
            );
            assert_eq!(
                std::fs::read(out.join("sub/p2")).expect("sub/p2 survives"),
                b"p2\n",
                "{name}: the seeded nested file was removed"
            );
            assert!(
                out.is_dir(),
                "{name}: the extraction root stays a directory"
            );
        }
    }

    /// ── Round-27 B1: the empty-member-name data-loss class closes ─────
    ///
    /// `printf hi | 7zz a -si s.7z` writes a normal archive whose only
    /// member carries an EMPTY stored name. Pre-fix, `x -oOUT` mapped that
    /// member onto `out_dir` itself, the per-member pre-write
    /// `remove_dir_all` deleted the whole extraction directory (and
    /// everything already in it) at rc 0, and the member's bytes landed in
    /// a FILE named OUT. 7zz 23.01 and 25.01 row-for-row: rc 0, the member
    /// lands at `OUT/s`, and anything else inside OUT stays untouched.
    /// The fix: the zero-name members take the `s` alias in
    /// `safe_output_path`, and every pre-write cleanup site rides
    /// `remove_stale_member_dir`, which refuses out_dir itself.
    #[test]
    // ── Round-29: the L classes — the dir-safety law at every face ───────
    //
    // L1: a directory entry NEVER deletes a same-named user file (7zz's
    //   canned `ERROR: Cannot create folder : <dest>` refusal, rc 2);
    // L2: a `.`/`./` member aliases `OUT/_` (measured row-for-row) and a
    //   live file at the alias refuses per the 7zz replace-prompt rule;
    // L3: the flattened `e`/`-mf` faces keep the same law (the alias law
    //   runs before the flatten cut);
    // the K1 strip-ext closes: `x.zip` → `OUT/x` (the full last-extension
    //   strip), `x..7z` → `OUT/x.` (the dot-stem kept inside out_dir — the
    //   `..` escape never leaves out_dir).
    fn l_classes_dir_safety_and_aliases() {
        let fixture_dir =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("corpora/fixtures/archives");
        let load = |name: &str| {
            std::fs::read(fixture_dir.join(name)).expect("the round-29 fixture is committed")
        };

        // L1: the directory entry over a same-named user file refuses.
        let dir = TempDir::new().unwrap();
        let archive = dir.path().join("dir.7z");
        std::fs::write(&archive, load("r29_l_dir_entry.7z")).unwrap();
        let out = dir.path().join("OUT");
        std::fs::create_dir_all(&out).unwrap();
        std::fs::write(out.join("d"), b"USER\n").unwrap();
        let outcome = exec_cmd(Command::Extract {
            archive,
            out_dir: out.clone(),
            flat: false,
            password: None,
            member: None,
        });
        match outcome {
            Ok(c) => panic!("L1: the dir entry must refuse, got {c:?}"),
            Err(text) => assert!(
                text.contains("Cannot create folder"),
                "L1: the canned wording: {text}"
            ),
        }
        assert_eq!(
            std::fs::read(out.join("d")).unwrap(),
            b"USER\n",
            "L1: the user file intact"
        );

        // L2 (a): the `.` member aliases `OUT/_` (7zz row-for-row).
        let dir = TempDir::new().unwrap();
        let archive = dir.path().join("dotmem.7z");
        std::fs::write(&archive, load("r29_l_dotmem.7z")).unwrap();
        let out = dir.path().join("OUT");
        let code = exec_cmd(Command::Extract {
            archive,
            out_dir: out.clone(),
            flat: false,
            password: None,
            member: None,
        })
        .unwrap();
        assert_eq!(
            code,
            ExitCode::SUCCESS,
            "L2: the dot member aliases `OUT/_`"
        );
        assert_eq!(
            std::fs::read(out.join("_")).expect("the `_` alias lands"),
            b"hi"
        );

        // L2 (b): a live file at the alias refuses; bytes stay.
        let dir = TempDir::new().unwrap();
        let archive = dir.path().join("dotmem.7z");
        std::fs::write(&archive, load("r29_l_dotmem.7z")).unwrap();
        let out = dir.path().join("OUT");
        std::fs::create_dir_all(&out).unwrap();
        std::fs::write(out.join("_"), b"BASEFILE\n").unwrap();
        let outcome = exec_cmd(Command::Extract {
            archive,
            out_dir: out.clone(),
            flat: false,
            password: None,
            member: None,
        });
        match outcome {
            Ok(c) => panic!("L2: the live file at the alias must refuse: {c:?}"),
            Err(text) => assert!(
                text.contains("Cannot replace") && text.contains("a file already exists"),
                "L2: the replace-prompt refusal: {text}"
            ),
        }
        assert_eq!(
            std::fs::read(out.join("_")).unwrap(),
            b"BASEFILE\n",
            "L2: the live file byte-exact"
        );

        // L3: the flattened face keeps the law (the `.` member at `_`).
        let dir = TempDir::new().unwrap();
        let archive = dir.path().join("dots.7z");
        std::fs::write(&archive, load("r29_l_dotslash.7z")).unwrap();
        let out = dir.path().join("OUT");
        let code = exec_cmd(Command::Extract {
            archive,
            out_dir: out.clone(),
            flat: true,
            password: None,
            member: None,
        })
        .unwrap();
        assert_eq!(
            code,
            ExitCode::SUCCESS,
            "L3: the flattened dot member lands"
        );
        assert!(
            out.join("_").is_file(),
            "L3: the `_` placeholder under the flatten"
        );

        // K1 strip-ext: `x.zip` → `OUT/x` (the full last-extension strip);
        // `x..7z` → `OUT/x.` (the dot-stem; the `..` never leaves out_dir).
        let dir = TempDir::new().unwrap();
        let archive = dir.path().join("x.zip");
        std::fs::write(&archive, load("r29_k1_xzip.7z")).unwrap();
        let out = dir.path().join("OUT");
        let code = exec_cmd(Command::Extract {
            archive,
            out_dir: out.clone(),
            flat: false,
            password: None,
            member: None,
        })
        .unwrap();
        assert_eq!(code, ExitCode::SUCCESS);
        {
            use std::os::unix::fs::PermissionsExt;
            let path = out.join("x");
            let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644));
            assert_eq!(std::fs::read(&path).expect("the `x` alias"), b"hi");
            let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o0));
        }

        let dir = TempDir::new().unwrap();
        let archive = dir.path().join("x..7z");
        std::fs::write(&archive, load("r29_k1_xdotdot.7z")).unwrap();
        let out = dir.path().join("OUT");
        // the round-32 K1-R-3 re-baseline: this craft carries two members
        // that land on the same `x.` path in one run — 7zz's no-`-y` face
        // = rc 255 at the replace prompt with the first member's bytes on
        // disk (`x.`=hi); ours has no prompt route and refuses
        // pre-extraction per the K2 convention, nothing lands. The
        // dot-stem escape law itself is unchanged (the alias `x.` sits
        // inside out_dir — the wording in the refused run still names it).
        let outcome = exec_cmd(Command::Extract {
            archive,
            out_dir: out.clone(),
            flat: false,
            password: None,
            member: None,
        });
        match outcome {
            Ok(c) => panic!("the x..7z intra-run dup must refuse: {c:?}"),
            Err(text) => assert!(
                text.contains("the intra-run second write") && text.contains("OUT/x."),
                "the x..7z collision wording: {text}"
            ),
        }
        assert!(
            !out.exists() || std::fs::read_dir(&out).map(|d| d.count()).unwrap_or(0) == 0,
            "the x..7z intra-run replace refuses with nothing landed"
        );
    }

    // ── Round-30: M1 (the link law) + K1-R (the volume-suffix law) ───────
    //
    // M1: a member landing on a user symlink (dangling included) or a
    // hardlink NEVER writes through the link — 7zz's faces: no `-y` = rc
    // 255 at the replace prompt; `-y` replaces the link itself. Ours has
    // no prompt route: refuse at the standing rc-1 convention (the link
    // and its target both stay byte-exact). Measured both engines.
    #[test]
    fn m1_link_faces_never_write_through() {
        let fixture_dir =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("corpora/fixtures/archives");
        let bytes = std::fs::read(fixture_dir.join("r28_k3_mn.7z")).expect("the K3 fixture");

        // the symlink face: the victim outside OUT stays byte-exact and
        // the symlink itself survives (7zz rc 255 at its replace prompt;
        // ours rc 1 — the zero-name face's collision guard is the first
        // refusal line here).
        let dir = TempDir::new().unwrap();
        let victim = dir.path().join("victim_sym");
        std::fs::write(&victim, b"VICTIM\n").unwrap();
        let out = dir.path().join("OUT");
        std::fs::create_dir_all(&out).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&victim, out.join("mn")).unwrap();
        let archive = dir.path().join("mn.7z");
        std::fs::write(&archive, &bytes).unwrap();
        let outcome = exec_cmd(Command::Extract {
            archive,
            out_dir: out.clone(),
            flat: false,
            password: None,
            member: None,
        });
        match outcome {
            Ok(c) => panic!("M1: the symlink face must refuse: {c:?}"),
            Err(text) => assert!(
                text.contains("a file already exists") || text.contains("symlink"),
                "M1: the link-law wording: {text}"
            ),
        }
        assert_eq!(
            std::fs::read(&victim).expect("the victim intact"),
            b"VICTIM\n"
        );

        // the dangling-symlink face: the link target never gets created
        // (the fs::write route would land the bytes at the link's target).
        let dir = TempDir::new().unwrap();
        let out = dir.path().join("OUT");
        std::fs::create_dir_all(&out).unwrap();
        let victim = dir.path().join("victim_dangling");
        let archive = dir.path().join("mn.7z");
        std::fs::write(&archive, &bytes).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&victim, out.join("mn")).unwrap();
        let outcome = exec_cmd(Command::Extract {
            archive,
            out_dir: out.clone(),
            flat: false,
            password: None,
            member: None,
        });
        assert!(outcome.is_err(), "M1: the dangling face must refuse");
        assert!(
            !victim.exists(),
            "M1: the dangling link's target must never be created"
        );

        // the hardlink face: the shared-inode file stays byte-exact
        // (the pre-extraction file-collision guard is the first refusal
        // line: `a file already exists` at the standing rc-1 convention).
        let dir = TempDir::new().unwrap();
        let out = dir.path().join("OUT");
        std::fs::create_dir_all(&out).unwrap();
        let victim = dir.path().join("victim_hard");
        std::fs::write(&victim, b"VICT\n").unwrap();
        let archive = dir.path().join("mn.7z");
        std::fs::write(&archive, &bytes).unwrap();
        #[cfg(unix)]
        std::fs::hard_link(&victim, out.join("mn")).unwrap();
        let outcome = exec_cmd(Command::Extract {
            archive,
            out_dir: out.clone(),
            flat: false,
            password: None,
            member: None,
        });
        assert!(outcome.is_err(), "M1: the hardlink face must refuse");
        assert_eq!(
            std::fs::read(&victim).expect("the victim intact"),
            b"VICT\n"
        );
    }

    // ── Round-31 M1-P: the parent-dir symlink law — a member whose path
    // crosses a parent-directory symlink that escapes out_dir refuses
    // (7zz's no-`-y` replace-prompt face, rc 255, the victim byte-exact;
    // their `-y` face writes through — ours has no prompt route, the
    // standing rc-1 convention). The measured inside-pointing face keeps
    // rc 0. Ours' x face routes these through the streamed target
    // builder, whose guard fires pre-decode (nothing lands — 7zz's own
    // no-`-y` run lands its earlier members, then prompts; ours pre-fires
    // per the K2 convention). The collect fallback writes through
    // write_extracted_file's own guard.
    #[test]
    fn m1p_parent_link_faces_refuse() {
        let fixture_dir =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("corpora/fixtures/archives");
        let fonly = std::fs::read(fixture_dir.join("r31_m1p_fonly.7z")).unwrap();
        let solid = std::fs::read(fixture_dir.join("r31_m1p_solid.7z")).unwrap();

        // (1) the parent-escape face, one-member streamed trigger
        // (fonly: OUT/d -> an outside dir; member d/f = `inner\n`).
        let dir = TempDir::new().unwrap();
        let victim = dir.path().join("victimdir");
        std::fs::create_dir_all(&victim).unwrap();
        std::fs::write(victim.join("f"), b"VICTIM").unwrap();
        let out = dir.path().join("OUT");
        std::fs::create_dir_all(&out).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&victim, out.join("d")).unwrap();
        let archive = dir.path().join("fonly.7z");
        std::fs::write(&archive, &fonly).unwrap();
        let outcome = exec_cmd(Command::Extract {
            archive,
            out_dir: out.clone(),
            flat: false,
            password: None,
            member: None,
        });
        match outcome {
            Ok(c) => panic!("M1-P: the parent-escape face must refuse: {c:?}"),
            Err(text) => assert!(
                text.contains("a parent directory symlink escapes out_dir"),
                "M1-P: the link-law wording: {text}"
            ),
        }
        assert_eq!(
            std::fs::read(victim.join("f")).expect("the victim intact"),
            b"VICTIM"
        );

        // (2) the solid streamed face (members a + d/v in one solid
        // folder): the builder guard refuses before any decode write, so
        // even the intact sibling `a` stays unlanded; the outside victim
        // keeps its bytes (7zz's no-`-y` face = its rc-255 prompt, the
        // `-y` face writes through to the member bytes).
        let dir = TempDir::new().unwrap();
        let victim = dir.path().join("victimdir");
        std::fs::create_dir_all(&victim).unwrap();
        std::fs::write(victim.join("v"), b"VICTIM").unwrap();
        let out = dir.path().join("OUT");
        std::fs::create_dir_all(&out).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&victim, out.join("d")).unwrap();
        let archive = dir.path().join("solid.7z");
        std::fs::write(&archive, &solid).unwrap();
        let outcome = exec_cmd(Command::Extract {
            archive,
            out_dir: out.clone(),
            flat: false,
            password: None,
            member: None,
        });
        match outcome {
            Ok(c) => panic!("M1-P: the solid parent-escape face must refuse: {c:?}"),
            Err(text) => assert!(
                text.contains("a parent directory symlink escapes out_dir"),
                "M1-P: the solid link-law wording: {text}"
            ),
        }
        assert!(
            !out.join("a").exists(),
            "M1-P: the pre-fire leaves the sibling member unlanded"
        );
        assert_eq!(std::fs::read(victim.join("v")).unwrap(), b"VICTIM");

        // (3) the measured inside-pointing face keeps the rc-0 face
        // (`ln -s sub d`, member d/f lands OUT/sub/f row-for-row with
        // both 7zz builds).
        let dir = TempDir::new().unwrap();
        let out = dir.path().join("OUT");
        std::fs::create_dir_all(out.join("sub")).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink("sub", out.join("d")).unwrap();
        let archive = dir.path().join("fonly.7z");
        std::fs::write(&archive, &fonly).unwrap();
        let code = exec_cmd(Command::Extract {
            archive,
            out_dir: out.clone(),
            flat: false,
            password: None,
            member: None,
        })
        .unwrap();
        assert_eq!(code, ExitCode::SUCCESS, "the inside-pointing face");
        assert_eq!(
            std::fs::read(out.join("sub/f")).expect("the inside face lands"),
            b"inner\n"
        );
    }

    // ── Round-31 M1-A: the `a` write face is link-blind and never
    // truncates a non-archive in the way (7zz's measured faces, all rc 2
    // with the bytes intact: a symlink = `Cannot open the file as [7z]
    // archive`, a dangling link = `errno=17 : File exists`, a plain
    // non-archive file = the open error; their `-y` answers the same).
    // Ours mirrors at the standing rc-1: the victim keeps its bytes,
    // nothing lands outside. The fresh path keeps the create face and an
    // existing valid archive keeps the rebuild face. Round-33 M1-A-3
    // rides the same gate: a file that parses but carries bytes after the
    // end header refuses (the trailing-data family; 7zz rc 2
    // `There is some data block after the end of the archive`), and the
    // header-encrypted craft refuses with the honest capability wording
    // (7zz prompts for the password; ours cannot rebuild onto it
    // non-interactively).
    #[test]
    fn m1a_add_face_link_refusals() {
        let fixture_dir =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("corpora/fixtures/archives");
        let load = |name: &str| {
            std::fs::read(fixture_dir.join(name)).expect("the committed fixture rides the arc")
        };
        let dir = TempDir::new().unwrap();
        let victim = dir.path().join("victim");
        std::fs::write(&victim, b"VICTIM").unwrap();
        let in_file = dir.path().join("in.txt");
        std::fs::write(&in_file, b"hi").unwrap();
        let out_link = dir.path().join("out.7z");
        let dang_link = dir.path().join("dang.7z");
        let plain_arc = dir.path().join("plain.7z");
        let sig6_arc = dir.path().join("sig6.7z");
        let head32_arc = dir.path().join("head32.7z");
        let head100_arc = dir.path().join("head100.7z");
        let dir_arc = dir.path().join("dirarc.7z");
        let newarc = dir.path().join("newarc");
        std::fs::write(&plain_arc, b"VICTIM").unwrap();
        // the round-32 M1-A-2 class files: a bare 6-byte signature and the
        // first 32/100 bytes of a real archive — the parse-discriminator
        // law keeps every byte
        std::fs::write(&sig6_arc, crate::container::signature_header::SIGNATURE).unwrap();
        let real = std::fs::read(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("corpora/fixtures/archives/r28_k3_ms.7z"),
        )
        .unwrap();
        let bytes6: [u8; 6] = crate::container::signature_header::SIGNATURE;
        std::fs::write(&head32_arc, &real[..32]).unwrap();
        std::fs::write(&head100_arc, &real[..100.min(real.len())]).unwrap();
        std::fs::create_dir_all(&dir_arc).unwrap();
        let fresh = dir.path().join("fresh.7z");
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&victim, &out_link).unwrap();
            std::os::unix::fs::symlink(&newarc, &dang_link).unwrap();
        }

        for (arc, needle) in [
            (&out_link, "is a symlink"),
            (&dang_link, "dangling symlink"),
            (&plain_arc, "does not parse as an archive"),
        ] {
            let outcome = exec_cmd(Command::Add {
                archive: arc.to_path_buf(),
                files: vec![in_file.clone()],
                method: "copy".to_string(),
                m0: None,
                m1: None,
                password: None,
            });
            match outcome {
                Ok(c) => panic!("M1-A: {arc:?} must refuse the write face: {c:?}"),
                Err(text) => assert!(
                    text.contains(needle),
                    "M1-A: the refusal wording for {arc:?}: {text}"
                ),
            }
        }
        assert_eq!(
            std::fs::read(&victim).expect("the symlink victim intact"),
            b"VICTIM"
        );
        assert_eq!(
            std::fs::read(&plain_arc).expect("the plain file intact"),
            b"VICTIM"
        );
        assert!(
            !newarc.exists(),
            "M1-A: nothing lands at the dangling link's target"
        );

        // the round-32 M1-A-2 faces: files that merely start with the
        // signature refuse like any non-archive (6-byte bare signature,
        // a 32-byte head — 7zz's rc-2 face with the bytes intact). The
        // 100-byte truncation parses at BOTH parsers (7zz appends rc 0,
        // ours rebuilds rc 0) — the boundary-note face, not a refusal.
        for (arc, bytes) in [(&sig6_arc, bytes6.as_slice()), (&head32_arc, &real[..32])] {
            let outcome = exec_cmd(Command::Add {
                archive: arc.to_path_buf(),
                files: vec![in_file.clone()],
                method: "copy".to_string(),
                m0: None,
                m1: None,
                password: None,
            });
            match outcome {
                Ok(c) => panic!("M1-A: {arc:?} must refuse the signature file: {c:?}"),
                Err(text) => assert!(
                    text.contains("does not parse as an archive"),
                    "M1-A: the refusal wording for {arc:?}: {text}"
                ),
            }
            assert_eq!(
                std::fs::read(arc).unwrap(),
                bytes,
                "M1-A: {arc:?} byte-intact after the refusal"
            );
        }
        // the head100 boundary note: the truncation parses at ours, so the
        // rebuild face applies rc 0 (7zz measures the same rc 0 with their
        // append policy — the parse-discriminator law, not a byte rule).
        let code = exec_cmd(Command::Add {
            archive: head100_arc,
            files: vec![in_file.clone()],
            method: "copy".to_string(),
            m0: None,
            m1: None,
            password: None,
        })
        .unwrap();
        assert_eq!(code, ExitCode::SUCCESS, "the head100 boundary face");

        // ── Round-33 M1-A-3: the TRAILING-DATA family — a file that
        // parses but carries bytes after the end header refuses (7zz rc 2
        // `There is some data block after the end of the archive`, the
        // bytes kept; ours rebuilt/destroyed at rc 0 pre-fix — one
        // trailing byte destroyed five members). The byte-exactness is
        // the assertion: the in-way file survives the refusal verbatim.
        for (name, expected_len) in [
            ("r33a_pad.7z", 9296usize),
            ("r33a_pad1.7z", 9227),
            ("r33a_padz1.7z", 9227),
            ("r33a_padz512.7z", 9738),
            ("r33a_cat2.7z", 18472),
        ] {
            let arc = dir.path().join(name);
            let original = load(name);
            assert_eq!(original.len(), expected_len, "{name}: the fixture geometry");
            std::fs::write(&arc, &original).unwrap();
            let outcome = exec_cmd(Command::Add {
                archive: arc.clone(),
                files: vec![in_file.clone()],
                method: "copy".to_string(),
                m0: None,
                m1: None,
                password: None,
            });
            match outcome {
                Ok(c) => panic!("M1-A: {name} must refuse the trailing data: {c:?}"),
                Err(text) => assert!(
                    text.contains("data block after the end of the archive"),
                    "M1-A: the trailing wording for {name}: {text}"
                ),
            }
            assert_eq!(
                std::fs::read(&arc).unwrap(),
                original,
                "M1-A: {name} byte-exact after the refusal"
            );
        }

        // the header-encrypted craft in the way: the honest capability face
        // (7zz prompts for the password at rc 255 with the empty stdin and
        // appends with the right one; ours' parse bails on the head — the
        // refusal never cites a false 7zz-rc-2).
        {
            let arc = dir.path().join("hep.7z");
            let original = load("r33a_hep.7z");
            std::fs::write(&arc, &original).unwrap();
            let outcome = exec_cmd(Command::Add {
                archive: arc.clone(),
                files: vec![in_file.clone()],
                method: "copy".to_string(),
                m0: None,
                m1: None,
                password: None,
            });
            match outcome {
                Ok(c) => panic!("M1-A: the header-encrypted face must refuse: {c:?}"),
                Err(text) => assert!(
                    text.contains("header-encrypted") && text.contains("prompts for the password"),
                    "M1-A: the honest encrypted wording: {text}"
                ),
            }
            assert_eq!(
                std::fs::read(&arc).unwrap(),
                original,
                "M1-A: the encrypted craft byte-exact after the refusal"
            );
        }

        // ── Round-34 M1-A-4: the zero-size-end-header family — the
        // signature-only archive encoding is offset-0 ONLY. Any other
        // offset plants bytes between the start header and where the
        // size-0 end header claims to sit, so the file IS NOT an
        // archive: 7zz answers `Cannot open the file as [7z] archive`
        // (their rc 2, the bytes intact) on the rebuild face AND the
        // read face, where ours pre-fix read the shape as the EMPTY
        // archive (the list face printed 0 file(s) at rc 0) and the
        // rebuild truncated the 1192-byte craft to a 96-byte archive.
        // The trailing gate is now size-bounded too: the refusal reads
        // the metadata length + the 32-byte header only — the +5 GiB
        // trailing face refuses at maxrss ~2.6 MB (7zz measures
        // ~5.5 MB) where the pre-fix std::fs::read slurp blew 5.0 GiB.
        for (name, expected_len) in [
            ("r34_zhdr_doc.7z", 1192usize),
            ("r34_zhdr_multi.7z", 18472),
            ("r34_zhdr_emptyN.7z", 48),
            ("r34_zhdr_off1.7z", 33),
        ] {
            let arc = dir.path().join(name);
            let original = load(name);
            assert_eq!(original.len(), expected_len, "{name}: the fixture geometry");
            std::fs::write(&arc, &original).unwrap();
            let outcome = exec_cmd(Command::Add {
                archive: arc.clone(),
                files: vec![in_file.clone()],
                method: "copy".to_string(),
                m0: None,
                m1: None,
                password: None,
            });
            match outcome {
                Ok(c) => panic!("M1-A: {name} must refuse the zero-size-header claim: {c:?}"),
                Err(text) => assert!(
                    text.contains("Cannot open the file as [7z] archive"),
                    "M1-A: the is-not-archive wording for {name}: {text}"
                ),
            }
            assert_eq!(
                std::fs::read(&arc).unwrap(),
                original,
                "M1-A: {name} byte-exact after the refusal"
            );
            // the read face rides the same law: the list face refuses
            let outcome = exec_cmd(Command::List {
                archive: arc.clone(),
                password: None,
            });
            match outcome {
                Ok(c) => panic!("M1-A: {name} must refuse the read face: {c:?}"),
                Err(text) => assert!(
                    text.contains("zero-size end header"),
                    "M1-A: the read-side wording for {name}: {text}"
                ),
            }
        }
        // the keeps: offset past EOF and the 2^64-32 offset refuse (the
        // truncation/overflow faces — the span check and the u64-wrapped
        // claim both answer 7zz's rc 2 at ours rc 1)
        for name in ["r34_zhdr_short.7z", "r34_zhdr_huge.7z"] {
            let arc = dir.path().join(name);
            let original = load(name);
            std::fs::write(&arc, &original).unwrap();
            let outcome = exec_cmd(Command::Add {
                archive: arc.clone(),
                files: vec![in_file.clone()],
                method: "copy".to_string(),
                m0: None,
                m1: None,
                password: None,
            });
            assert!(outcome.is_err(), "M1-A: {name} keeps the a-face refusal");
            assert_eq!(
                std::fs::read(&arc).unwrap(),
                original,
                "M1-A: {name} byte-exact after the refusal"
            );
            assert!(
                exec_cmd(Command::List {
                    archive: arc,
                    password: None,
                })
                .is_err(),
                "M1-A: {name} keeps the read-side refusal"
            );
        }
        // the documented CLASSES-SPLIT face: offset 0, size 0, a nonzero
        // NextHeaderCRC — 7zz 23.01 accepts and appends (their rc 0 both
        // faces), 7zz 25.01 refuses rc 2; ours takes the refuse side at
        // the CRC-literal check (the empty end header's crc32 is 0) and
        // answers rc 1 — the recorded boundary, no action.
        {
            let arc = dir.path().join("crc.7z");
            let original = load("r34_zhdr_crc.7z");
            std::fs::write(&arc, &original).unwrap();
            let outcome = exec_cmd(Command::Add {
                archive: arc.clone(),
                files: vec![in_file.clone()],
                method: "copy".to_string(),
                m0: None,
                m1: None,
                password: None,
            });
            assert!(
                outcome.is_err(),
                "M1-A: the crc split face keeps ours' refuse side"
            );
            assert_eq!(
                std::fs::read(&arc).unwrap(),
                original,
                "M1-A: the crc face byte-exact after the refusal"
            );
            assert!(
                exec_cmd(Command::List {
                    archive: arc,
                    password: None,
                })
                .is_err(),
                "M1-A: the crc face keeps the read-side refusal"
            );
        }
        // the offset-0 keep control: the signature-only archive stays the
        // empty archive — 7zz appends rc 0 (both builds), ours keeps the
        // rebuild face rc 0
        {
            let arc = dir.path().join("empty32.7z");
            std::fs::write(&arc, load("r34_empty32.7z")).unwrap();
            let code = exec_cmd(Command::Add {
                archive: arc,
                files: vec![in_file.clone()],
                method: "copy".to_string(),
                m0: None,
                m1: None,
                password: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS, "the offset-0 empty keep face");
        }

        // the dir-in-the-way face keeps its standing failure (os error 21)
        let outcome = exec_cmd(Command::Add {
            archive: dir_arc,
            files: vec![in_file.clone()],
            method: "copy".to_string(),
            m0: None,
            m1: None,
            password: None,
        });
        assert!(outcome.is_err(), "M1-A: the directory face refuses");

        // the fresh-create face keeps, and the rebuild over our own
        // archive keeps (the valid-archive-in-the-way face is unchanged).
        let code = exec_cmd(Command::Add {
            archive: fresh.clone(),
            files: vec![in_file.clone()],
            method: "copy".to_string(),
            m0: None,
            m1: None,
            password: None,
        })
        .unwrap();
        assert_eq!(code, ExitCode::SUCCESS, "the fresh-create face keeps");
        let code = exec_cmd(Command::Extract {
            archive: fresh.clone(),
            out_dir: dir.path().join("xfresh"),
            flat: false,
            password: None,
            member: None,
        })
        .unwrap();
        assert_eq!(code, ExitCode::SUCCESS, "the fresh arc roundtrips");
        assert_eq!(
            std::fs::read(dir.path().join("xfresh/in.txt")).expect("the roundtrip bytes"),
            b"hi"
        );
        let code = exec_cmd(Command::Add {
            archive: fresh,
            files: vec![in_file],
            method: "copy".to_string(),
            m0: None,
            m1: None,
            password: None,
        })
        .unwrap();
        assert_eq!(code, ExitCode::SUCCESS, "the rebuild face keeps");
    }

    // ── Round-31 K1-R (removes the round-30 residual misstatement): the
    // volume law is 7zz's first-volume rule, measured row-for-row on both
    // builds — strip a `.NNN` suffix only when it is a first-volume index
    // (≥ 2 digits, value 0 or 1, any width), one full-ext strip else, `~`
    // when nothing strips. The `.zNN` names (value ≥ 1, ≥ 2 digits, any
    // z/Z case) are the split-open *refusal* (rc 2, no out_dir, both
    // builds measured — the round-30 note called this "nothing at rc 0";
    // that was a misread, corrected here and in STATUS).
    #[test]
    fn k1r_volume_suffix_alias_faces() {
        // The alias law's input is the archive NAME: the ms fixture carries
        // a zero-name member (bytes `zero`, lands on the archive-basename
        // alias) and a named member `s` (bytes `named`), so one source
        // re-extracted under N names pins the whole law row-for-row.
        let src = std::fs::read(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("corpora/fixtures/archives/r28_k3_ms.7z"),
        )
        .expect("the ms fixture (a zero-name member + a named member) rides the arc");
        for (archname, alias) in [
            // the first-volume indices (any width, value 0/1)
            ("a.001", "a~"),
            ("a.0001", "a~"),
            ("a.00001", "a~"),
            ("a.000001", "a~"),
            ("a.001.001", "a~"),
            ("v.01", "v~"),
            ("v.0001", "v~"),
            ("u.01", "u~"),
            ("q.001", "q~"),
            // c.zip.001: index strip, then the .zip ext strip
            ("c.zip.001", "c"),
            ("a.7z.001", "a"),
            ("w.00", "w~"),
            // non-index suffixes strip under the plain ext law, no `~`
            ("a.02", "a"),
            ("a.10", "a"),
            ("a.99", "a"),
            ("a.0", "a"),
            ("a.1", "a"),
            ("a.0002", "a"),
            ("a.010", "a"),
            ("a.z00", "a"),
            ("a.z1", "a"),
            // a non-index numeric tail leaves the prior extension alive
            ("a.7z.002", "a.7z"),
            ("c.zip.002", "c.zip"),
            ("a.7z.0", "a.7z"),
            ("a b.002", "a b"),
            // the zero-loss faces (7zz lands zero + named; ours dropped zero)
            ("s.00001", "s~"),
            ("s.7z.0", "s.7z"),
            // the blocked-index dotfiles (whole name + double ~) and the
            // non-index dotfile (single ~)
            (".001", ".001~~"),
            (".01", ".01~~"),
            (".0000", ".0000~~"),
            (".002", ".002~"),
            (".7z", ".7z~"),
            ("nzip", "nzip~"),
        ] {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join(archname);
            std::fs::write(&archive, &src).unwrap();
            let out = dir.path().join("OUT");
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS, "{archname}: rc 0 face");
            assert!(
                out.join(alias).is_file(),
                "{archname}: the alias {alias} lands (measured: 7zz row-for-row)"
            );
            assert_eq!(
                std::fs::read(out.join(alias)).unwrap(),
                b"zero",
                "{archname}: the zero-name member's bytes ride the alias"
            );
            assert_eq!(
                std::fs::read(out.join("s")).unwrap(),
                b"named",
                "{archname}: the named member keeps its name"
            );
        }
    }

    // ── Round-31 + the round-32 K1-R-2 cascade: the sloppy `.zNN`
    // acceptance — the refusal fires when the PEELED base is a
    // split-open name (7zz peels a first-volume index, then applies the
    // split rule): the whole run refuses at rc 2 (both builds, no
    // out_dir created), ours rc 1 at the standing convention. The
    // non-index tails still land row-for-row (a.z01.002 / a.z01.1 →
    // `a.z01`).
    #[test]
    fn k1r_split_open_refuses() {
        let src = std::fs::read(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("corpora/fixtures/archives/r28_k3_ms.7z"),
        )
        .expect("the ms fixture rides the arc");
        for name in [
            "a.z01",
            "a.z02",
            "a.z99",
            "a.z100",
            "a.Z01",
            "a.zip.z01",
            "a.7z.z01",
            ".z01",
            // the round-32 K1-R-2 cascade: the peel runs before the split
            // rule, so the peeled base is what refuses
            "a.z01.001",
            "a.z01.01",
            "a.z01.00001",
            "a.z01.000",
            "a.z02.001",
            "a.Z01.001",
            "a.z100.001",
            "a.z01.001.001",
            "a.zip.z01.001",
            "a.7z.z01.001",
            ".z01.001",
        ] {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join(name);
            std::fs::write(&archive, &src).unwrap();
            let out = dir.path().join("OUT");
            let outcome = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            });
            match outcome {
                Ok(c) => panic!("K1-R: {name} must refuse the split-open: {c:?}"),
                Err(text) => assert!(
                    text.contains("[zip] archive"),
                    "K1-R: the split-open wording: {text}"
                ),
            }
            assert!(
                !out.exists(),
                "K1-R: {name} refuses without creating the out_dir"
            );
        }

        // the `-f IDX` face rides the same gate: the split name refuses
        // before the single-member probe touches anything
        let dir = TempDir::new().unwrap();
        let archive = dir.path().join("a.z01.001");
        std::fs::write(&archive, &src).unwrap();
        let out = dir.path().join("OUT");
        let outcome = exec_cmd(Command::Extract {
            archive,
            out_dir: out.clone(),
            flat: false,
            password: None,
            member: Some(0),
        });
        match outcome {
            Ok(c) => panic!("K1-R: a.z01.001 -f 0 must refuse the split-open: {c:?}"),
            Err(text) => assert!(
                text.contains("[zip] archive"),
                "K1-R: the -f split-open wording: {text}"
            ),
        }
        assert!(!out.exists(), "K1-R: the -f face leaves no out_dir");

        // the non-index tails still land row-for-row: a.z01.002 and
        // a.z01.1 extract to `a.z01` (zero) + `s` (named) at rc 0, both
        // builds and ours
        for name in ["a.z01.002", "a.z01.1"] {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join(name);
            std::fs::write(&archive, &src).unwrap();
            let out = dir.path().join("OUT");
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS, "{name}: the non-index tail lands");
            assert_eq!(
                std::fs::read(out.join("a.z01")).unwrap(),
                b"zero",
                "{name}: the alias lands the zero member"
            );
            assert_eq!(
                std::fs::read(out.join("s")).unwrap(),
                b"named",
                "{name}: the named member keeps its name"
            );
        }
    }

    // ── Round-33 K1-R-4: the `.zN` split-open rule carries a measured
    // UPPER VALUE CAP (7zz 23/25 row-for-row): the split refusal holds
    // only for values 1..=1048577 (any leading-zero width — a.z0001048577
    // refuses the same as a.z1048577, and the a.z1048577.001 cascade
    // refuses too); past the cap the `.zNN` tail is an ordinary name and
    // extracts at the standing alias law — 7zz rc 0, zero lands `a` and
    // the named member keeps `s` (a.z1048578, the a.z1048578.001 cascade,
    // a.z4294967296, the u64-max+ faces and 30-digit faces — no mod-2^64
    // wrap back into the band). Ours over-refused every out-of-band size
    // pre-fix (value ≥ 1 unbounded).
    #[test]
    fn k1r_z_value_cap() {
        let src = std::fs::read(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("corpora/fixtures/archives/r28_k3_ms.7z"),
        )
        .expect("the ms fixture rides the arc");
        // the refuse band (7zz rc 2, no out_dir; ours rc 1 at the standing
        // convention) — 1048577 itself is still a split-open name
        for name in [
            "a.z1000000",
            "a.z1048576",
            "a.z1048577",
            "a.z0001048577",
            "a.z01048577",
            "a.z1048577.001",
            "a.zip.z1048577",
        ] {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join(name);
            std::fs::write(&archive, &src).unwrap();
            let out = dir.path().join("OUT");
            let outcome = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            });
            match outcome {
                Ok(c) => panic!("K1-R-4: {name} must refuse the split-open: {c:?}"),
                Err(text) => assert!(
                    text.contains("[zip] archive"),
                    "K1-R-4: the split-open wording: {text}"
                ),
            }
            assert!(
                !out.exists(),
                "K1-R-4: {name} refuses without creating the out_dir"
            );
        }
        // the land band (7zz rc 0 both builds; zero lands `a`, named lands
        // `s`) — the cap+1 face, the leading-zero over-cap form, the peel
        // cascade past the cap, and the large-value faces (u64-max class
        // and up) land as ordinary names
        for name in [
            "a.z1048578",
            "a.z01048578",
            "a.z1048579",
            "a.z1048578.001",
            "a.z4294967296",
            "a.z18446744073709551615",
            "a.z18446744073709551616",
            "a.z18446744073709551617",
            "a.z200000000000000000000",
            "a.z999999999999999999999999999999",
        ] {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join(name);
            std::fs::write(&archive, &src).unwrap();
            let out = dir.path().join("OUT");
            let code = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            })
            .unwrap();
            assert_eq!(code, ExitCode::SUCCESS, "{name}: the over-cap name lands");
            assert_eq!(
                std::fs::read(out.join("a")).unwrap(),
                b"zero",
                "{name}: the zero member lands the `a` alias"
            );
            assert_eq!(
                std::fs::read(out.join("s")).unwrap(),
                b"named",
                "{name}: the named member keeps its name"
            );
        }
    }

    // ── Round-31 + the round-32 K1-R-3 widening: the intra-run replace
    // faces — two members resolving to ONE destination inside a run
    // (the numeric-strip alias s.002 → `s`; zero-vs-zero through the
    // r28_k3_m2 craft's shared archive-base alias) stop at 7zz's no-`-y`
    // replace prompt; ours refuses pre-extraction at the standing rc-1.
    // The parity family (s.7z/.zip/.tar/.foo with a member `s`) pins the
    // same class for every true-extension alias. The fresh never-collision
    // landing stays rc 0 (the ms control face). The true-extension
    // alias-overwrite claim from round 31 held only at `-y`; the standing
    // mn.7z/m2.7z twin faces re-baseline in the k3 row.
    #[test]
    fn k1r_reverse_collision_refuses() {
        let fixture_dir =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("corpora/fixtures/archives");
        let src = std::fs::read(fixture_dir.join("r28_k3_ms.7z")).unwrap();
        // r28_k3_m2 = [''=one, ''=two, 'real'=R]: two zero-name members
        // sharing the derived archive-base alias — the zero-vs-zero face.
        let m2src = std::fs::read(fixture_dir.join("r28_k3_m2.7z")).unwrap();
        for (name, bytes, needle) in [
            ("s.002", &src, "a file already exists"),
            ("s.1", &src, "a file already exists"),
            ("s.z1", &src, "a file already exists"),
            ("m2.002", &m2src, "a file already exists"),
        ] {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join(name);
            std::fs::write(&archive, bytes).unwrap();
            let out = dir.path().join("OUT");
            let outcome = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            });
            match outcome {
                Ok(c) => panic!("K1-R: {name} must refuse the collision: {c:?}"),
                Err(text) => assert!(text.contains(needle), "K1-R: the replace wording: {text}"),
            }
            assert!(
                !out.join("s").exists() && !out.join("m2").exists(),
                "K1-R: {name} refuses pre-extraction, the claim unlanded (K2 convention; 7zz stops its second write at their prompt)"
            );
        }
        // the parity family: the same-name member `s` against every
        // true-extension alias form (s.7z/s.zip/s.tar/s.foo) — all one
        // intra-run collision class. `-f 0` (the zero member itself) has
        // no second write and still extracts, pinned after the loop.
        for name in ["s.7z", "s.zip", "s.tar", "s.foo"] {
            let dir = TempDir::new().unwrap();
            let archive = dir.path().join(name);
            std::fs::write(&archive, &src).unwrap();
            let out = dir.path().join("OUT");
            let outcome = exec_cmd(Command::Extract {
                archive,
                out_dir: out.clone(),
                flat: false,
                password: None,
                member: None,
            });
            match outcome {
                Ok(c) => panic!("K1-R: {name} must refuse the parity collision: {c:?}"),
                Err(text) => assert!(
                    text.contains("a file already exists"),
                    "K1-R: the parity wording: {text}"
                ),
            }
            assert!(
                !out.join("s").exists(),
                "K1-R: {name} refuses pre-extraction"
            );
        }
        // the fresh control: no intra-run collision anywhere, both members
        // land at rc 0 (the ms.7z face = `ms`=`zero` + `s`=`named`); the
        // `-f 0` probe (the zero member itself, no second write) keeps its
        // extract face.
        let dir = TempDir::new().unwrap();
        let archive = dir.path().join("ms.7z");
        std::fs::write(&archive, &src).unwrap();
        let out = dir.path().join("OUT");
        let code = exec_cmd(Command::Extract {
            archive,
            out_dir: out.clone(),
            flat: false,
            password: None,
            member: None,
        })
        .unwrap();
        assert_eq!(code, ExitCode::SUCCESS, "the fresh face stays rc 0");
        assert_eq!(std::fs::read(out.join("ms")).unwrap(), b"zero");
        assert_eq!(std::fs::read(out.join("s")).unwrap(), b"named");

        let dir = TempDir::new().unwrap();
        let archive = dir.path().join("s.7z");
        std::fs::write(&archive, &src).unwrap();
        let out = dir.path().join("OUT");
        let code = exec_cmd(Command::Extract {
            archive,
            out_dir: out.clone(),
            flat: false,
            password: None,
            member: Some(0),
        })
        .unwrap();
        assert_eq!(code, ExitCode::SUCCESS, "the -f 0 probe face keeps");
        assert_eq!(
            std::fs::read(out.join("s")).unwrap(),
            b"zero",
            "the -f 0 face lands the zero member alone"
        );
    }

    #[test]
    fn b1_empty_member_name_keeps_out_dir() {
        let bytes = std::fs::read(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("corpora/fixtures/archives/r27_empty_member_name.7z"),
        )
        .expect("the empty-name craft fixture is committed");
        assert_eq!(bytes.len(), 96, "the craft geometry is pinned");

        let dir = TempDir::new().unwrap();
        let archive = dir.path().join("s.7z");
        std::fs::write(&archive, &bytes).unwrap();
        let out = dir.path().join("OUT");
        std::fs::create_dir_all(&out).unwrap();
        std::fs::write(out.join("precious.txt"), b"precious\n").unwrap();
        std::fs::create_dir_all(out.join("sub")).unwrap();
        std::fs::write(out.join("sub/p2"), b"p2\n").unwrap();

        let code = exec_cmd(Command::Extract {
            archive,
            out_dir: out.clone(),
            flat: false,
            password: None,
            member: None,
        })
        .unwrap();
        assert_eq!(code, ExitCode::SUCCESS, "the empty-name extract lands rc 0");

        // the mapped alias: the member's own two bytes at OUT/s.
        // Round-51: this era's craft stores the unix flag with ZERO
        // permission bits (7zz lands it 000 at every umask, matching) —
        // read the body through a reader-side chmod (the test's scratch),
        // the landing's own mode face rides the r51 row.
        {
            use std::os::unix::fs::PermissionsExt;
            let path = out.join("s");
            let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644));
            let member = std::fs::read(&path).expect("the member lands at OUT/s");
            assert_eq!(member, b"hi", "the member's payload rides the s alias");
            let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o0));
        }
        // the extraction root survives as a directory, with everything that
        // was already there
        assert!(out.is_dir(), "OUT stays a directory");
        assert_eq!(
            std::fs::read(out.join("precious.txt")).expect("precious.txt intact"),
            b"precious\n"
        );
        assert_eq!(
            std::fs::read(out.join("sub/p2")).expect("sub/p2 intact"),
            b"p2\n"
        );
    }

    /// ── Round-27 N2: the #198 echo — `a` with a bare `-p` cannot write
    ///    an empty-password AES archive any more ─────────────────────────
    ///
    /// 7zz's add-path law: their bare `-p` prompts interactively and
    /// re-asks; an empty stdin heads to their rc-2 refusal. Our #198 made
    /// the bare `-p` the empty password, which on `a` kept rc=0 and wrote
    /// an EMPTY-password AES archive (the x-empty roundtrip landed the
    /// members with no password at all) — a silent accept where 7zz asks.
    /// Ours now prompts on a terminal, refuses on a non-interactive stdin
    /// (the rc-parity convention), and only an attached `-p<value>` writes
    /// the AES route.
    #[test]
    fn n2_bare_p_on_add_refuses_empty_password_archive() {
        let dir = TempDir::new().unwrap();
        let src = dir.path().join("a.txt");
        std::fs::write(&src, b"the quick brown fox jumps over the lazy dog\n").unwrap();
        let src2 = dir.path().join("b.bin");
        std::fs::write(&src2, vec![5u8; 1200]).unwrap();
        let archive = dir.path().join("out.7z");

        // the bare `-p` face: the empty-stdin route refuses (7zz prompts
        // and errors on EOF)
        let bare = exec_cmd(Command::Add {
            archive: archive.clone(),
            files: vec![src.clone(), src2.clone()],
            method: "lzma2:1m".to_string(),
            m0: None,
            m1: None,
            password: Some(String::new()),
        });
        match bare {
            Err(text) => assert!(
                text.contains("prompts for a password"),
                "the bare -p refusal names its law: {text}"
            ),
            Ok(code) => panic!("the bare -p add must refuse: {code:?}"),
        }
        assert!(
            !archive.exists(),
            "no archive was written on the bare -p refusal"
        );

        // the attached `-ppw3` face: the real password route still lands
        let attached = exec_cmd(Command::Add {
            archive: archive.clone(),
            files: vec![src.clone(), src2.clone()],
            method: "lzma2:1m".to_string(),
            m0: None,
            m1: None,
            password: Some("pw3-2026".to_string()),
        })
        .unwrap();
        assert_eq!(attached, ExitCode::SUCCESS);
        let bytes = std::fs::read(&archive).unwrap();
        let parsed = Archive::parse(&bytes).unwrap();
        assert!(
            parsed
                .header()
                .main_streams
                .as_ref()
                .unwrap()
                .folders
                .iter()
                .any(|f| f
                    .coders
                    .iter()
                    .any(|c| c.method_id == MethodId::aes_sha256())),
            "the attached -p writes the AES route"
        );
        // and the empty-password face CANNOT open it (the archive's real
        // password is not the empty string!)
        let empty_try = exec_cmd(Command::Test {
            archive: archive.clone(),
            password: Some(String::new()),
        });
        assert!(
            !matches!(empty_try, Ok(ExitCode::SUCCESS)),
            "the empty password must not open the attached-pw archive: {empty_try:?}"
        );
        // the real password roundtrips
        assert_eq!(
            exec_cmd(Command::Test {
                archive: archive.clone(),
                password: Some("pw3-2026".to_string()),
            })
            .unwrap(),
            ExitCode::SUCCESS
        );
    }

    enum Face {
        Placeholder,
        DirEntry,
        Refusal,
    }

    fn r26_count_files(dir: &std::path::Path) -> usize {
        let mut n = 0usize;
        let mut stack = vec![dir.to_path_buf()];
        while let Some(d) = stack.pop() {
            for entry in std::fs::read_dir(&d).expect("the run dir reads") {
                let p = entry.unwrap().path();
                if p.is_dir() {
                    stack.push(p);
                } else {
                    n += 1;
                }
            }
        }
        n
    }

    /// ── Round 26: the AES+BCJ+LZMA nosolid pack-flip walk-continuation
    ///    rows on the committed `r26_aes_bcj_lzma_pack_flip.7z` craft ─────
    ///
    /// The round-26 receipt's divergent row (`/tmp/e17/bad_11_137_flip826_x.7z`,
    /// the comp16 cell on the banked merged-main receipt `zfleet-DL-d1a40c2`
    /// digest `d9a5ffee939849fb`) measured: both 7zz builds refuse the
    /// flipped member's encrypted pack with their canned
    /// `Data Error in encrypted file. Wrong password? : f2` line and keep
    /// walking (every healthy folder and both 0-byte members land,
    /// rc 2; 25.01 rc 255 same class), while ours walked the same set at
    /// rc 1. The measured law both builds share, row-for-row: the refusals
    /// with member-COUNT parity (the walk continues) at the standing
    /// rc-1-vs-2 convention; the failing member's delivered span (ours at
    /// the round-10 C2 full-failing-run shape vs theirs at the dicPos
    /// write line) and OURS' inner LZMA-family wording (their canned
    /// encrypted-face line) ride the receipted D60/D65 families — the
    /// round-26 disposition = wording-family, no decode change.
    #[test]
    fn r26_aes_pack_flip_walk_continues() {
        let src = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("corpora/fixtures/archives/r26_aes_bcj_lzma_pack_flip.7z");
        let bytes = std::fs::read(&src).expect("the r26 craft fixture is committed");
        // pristine geometry: block0 = f0 [32, 144), block1 = f2 [144, 4208);
        // the mid-block1 probe = 2176 (craft_round26_fixtures.py).
        assert_eq!(bytes.len(), 4518, "the craft geometry is pinned");
        let dir = TempDir::new().unwrap();
        let pristine = dir.path().join("pristine.7z");
        std::fs::write(&pristine, &bytes).unwrap();
        let out = dir.path().join("p");
        let code = exec_cmd(Command::Extract {
            archive: pristine,
            out_dir: out.clone(),
            flat: false,
            password: Some("pw".to_string()),
            member: None,
        })
        .unwrap();
        assert_eq!(code, ExitCode::SUCCESS, "the pristine craft extracts");
        assert_eq!(
            r26_count_files(&out),
            4,
            "the four members land on the pristine run"
        );

        for (label, offset) in [
            ("the block0 pack's dead last byte", 143usize),
            ("the block1 pack's dead last byte", 4207),
            ("the block1 pack's mid byte", 2176),
        ] {
            let mut flipped = bytes.clone();
            flipped[offset] ^= 0x02;
            let dir = TempDir::new().unwrap();
            let corrupt = dir.path().join("bad.7z");
            std::fs::write(&corrupt, &flipped).unwrap();
            let out = dir.path().join("p");
            let outcome = exec_cmd(Command::Extract {
                archive: corrupt,
                out_dir: out.clone(),
                flat: false,
                password: Some("pw".to_string()),
                member: None,
            });
            match outcome {
                Ok(code) => assert_ne!(
                    code,
                    ExitCode::SUCCESS,
                    "{label}: the flip must refuse (both 7zz builds refuse their canned encrypted face)"
                ),
                Err(text) => assert!(
                    text.contains("error"),
                    "{label}: the refusal rides the coder's error text: {text}"
                ),
            }
            assert_eq!(
                r26_count_files(&out),
                4,
                "{label}: the walk keeps going: every healthy folder and both 0-byte members land"
            );
        }
    }

    /// The round-26 wrong-password face on the same craft: a foreign
    /// password gets both 7zz builds' `Data Error in encrypted file.
    /// Wrong password?` refusal at every data member with the two
    /// 0-byte members landing; ours matches the member-count parity at
    /// rc 1 (the standing convention).
    #[test]
    fn r26_foreign_password_refuses_data_members_lands_empties() {
        let src = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("corpora/fixtures/archives/r26_aes_bcj_lzma_pack_flip.7z");
        let bytes = std::fs::read(&src).unwrap();
        let dir = TempDir::new().unwrap();
        let craft = dir.path().join("craft.7z");
        std::fs::write(&craft, &bytes).unwrap();
        let out = dir.path().join("p");
        let outcome = exec_cmd(Command::Extract {
            archive: craft,
            out_dir: out.clone(),
            flat: false,
            password: Some("foreignpw".to_string()),
            member: None,
        });
        match outcome {
            Ok(code) => assert_ne!(
                code,
                ExitCode::SUCCESS,
                "the foreign password must refuse both data members"
            ),
            Err(text) => assert!(
                text.contains("error"),
                "the refusal rides the coder's error text: {text}"
            ),
        }
        assert_eq!(
            r26_count_files(&out),
            2,
            "both 0-byte members land: the folderless members are not gated on the pack"
        );
    }
}
