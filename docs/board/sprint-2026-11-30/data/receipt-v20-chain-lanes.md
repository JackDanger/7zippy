| member | bytes | ratio us/7zz | encode us/7zz | decode us/best-7zz |
|---|---:|---:|---:|---:|
| silesia/ooffice | 5.9 MB | 1.000 | 1.20 | 1.41 |
| silesia/reymont | 6.3 MB | 0.989 | 1.23 | 1.38 |
| silesia/sao | 6.9 MB | 1.000 | 1.21 | 1.47 |
| silesia/x-ray | 8.1 MB | 1.001 | 1.20 | 1.57 |
| silesia/xml | 5.1 MB | 0.937 | 1.85 | 1.24 |
| squishy/armexe.elf | 1.1 MB | 0.998 | 1.28 | 1.31 |
| squishy/engine.wasm | 847.9 kB | 1.001 | 1.30 | 1.27 |
| squishy/markup.xml | 7.6 MB | 0.974 | 1.30 | 1.36 |
| squishy/minjs.min.js | 3.4 MB | 0.994 | 1.36 | 1.34 |
| squishy/photo.jpg | 6.2 MB | 1.000 | 1.14 | 1.45 |
| squishy/symbols.dwarf | 1.0 MB | 0.998 | 1.31 | 1.25 |
| squishy/winexe.exe | 3.9 MB | 1.037 | 1.42 | 1.36 |

**Geomeans over 12 OK cells:**

- archive size (ours/7zz): 0.994
- encode wall (ours/7zz): 1.31
- decode wall (ours/best 7zz): 1.36

**x walls (extract-to-disk, both engines; `t` sits beside them in the main table; ADVERSARIAL_REVIEW F2).** Receipt note: `7zippy x` does not CRC-verify (src/cli.rs::cmd_extract — the only CLI CRC gate is cmd_test), `7zz x` does; `exact` is the untimed diff -r against a truth copy.

| member | x wall us/7zz | us exact / 7zz exact |
|---|---:|---|
| silesia/ooffice | 1.406 | ok / ok |
| silesia/reymont | 1.340 | ok / ok |
| silesia/sao | 1.436 | ok / ok |
| silesia/x-ray | 1.532 | ok / ok |
| silesia/xml | 1.204 | ok / ok |
| squishy/armexe.elf | 1.275 | ok / ok |
| squishy/engine.wasm | 1.239 | ok / ok |
| squishy/markup.xml | 1.333 | ok / ok |
| squishy/minjs.min.js | 1.283 | ok / ok |
| squishy/photo.jpg | 1.433 | ok / ok |
| squishy/symbols.dwarf | 1.219 | ok / ok |
| squishy/winexe.exe | 1.334 | ok / ok |

- x wall geomean (ours/7zz): 1.333

_env: commit e0203a9af00d, Neoverse-V1, 4 cores, aarch64, 7zz 7-Zip (z) 25.01 (arm64) : Copyright (c) 1999-2025 Igor Pavlov : 2025-08-03, dict 1m, levels [5], codecs lzma2 lzma ppmd bzip2 deflate deflate64 delta bcj_x86 aes_lzma2 chain_arm chain_bcj chain_delta, repeat 2, max_mb 9, large_mb 0, 2026-12-04T23:49:26+00:00_

**Thread-scaling (multi-file fan-out cell):**

| CPU count | encode 7zz (ms) | encode us (ms) | us/7zz |
|---:|---:|---:|---:|
| 1 | 13,644 | 15,725 | 1.15 |
| 2 | 5,808 | 7,335 | 1.26 |
| 3 | 5,358 | 6,786 | 1.27 |
| 4 | 3,373 | 5,594 | 1.66 |

- decode (max 4 CPUs): 7zz 301 ms vs us 417 ms (1.38x); bundle: 27.5 MB in, 11.9 MB 7zz archive

**Chain thread-scaling (`-m0=<filter> -m1=lzma2` two-coder fan-out, CENSUS_CHAIN_MULTI; ours rides #71's fragment queue via XZIPPY_PAR_THREADS, 7zz rides -mmt):**

**chain_arm:**

| CPU count | encode 7zz (ms) | encode us (ms) | us/7zz |
|---:|---:|---:|---:|
| 1 | 9,130 | 11,448 | 1.25 |
| 2 | 5,716 | 8,473 | 1.48 |
| 3 | 6,310 | 7,212 | 1.14 |
| 4 | 3,303 | 6,207 | 1.88 |

- decode (max 4 CPUs): 7zz 249 ms vs us 533 ms (2.14x); bundle: 27.5 MB in, 12.0 MB 7zz archive

**chain_bcj:**

| CPU count | encode 7zz (ms) | encode us (ms) | us/7zz |
|---:|---:|---:|---:|
| 1 | 9,118 | 12,007 | 1.32 |
| 2 | 5,795 | 8,756 | 1.51 |
| 3 | 3,972 | 3,361 | 0.85 |
| 4 | 1,957 | 3,304 | 1.69 |

- decode (max 4 CPUs): 7zz 126 ms vs us 275 ms (2.19x); bundle: 27.5 MB in, 11.6 MB 7zz archive


### Codec lanes (CENSUS_CODECS)

**lzma** (writer: both)

| member | ratio us/7zz | encode us/7zz | decode us/best-7zz | x us/7zz | x byte-exact |
|---|---:|---:|---:|---:|---|
| silesia/ooffice | 1.155 | 1.747 | 1.49 | 1.436 | ok |
| silesia/reymont | 1.297 | 0.518 | 1.52 | 1.508 | ok |
| silesia/sao | 1.091 | 2.669 | 1.47 | 1.449 | ok |
| silesia/x-ray | 1.113 | 2.267 | 1.39 | 1.380 | ok |
| silesia/xml | 1.129 | 0.640 | 1.27 | 1.243 | ok |
| squishy/armexe.elf | 1.152 | 2.016 | 1.34 | 1.302 | ok |
| squishy/engine.wasm | 1.134 | 1.384 | 1.24 | 1.173 | ok |
| squishy/markup.xml | 1.149 | 0.738 | 1.44 | 1.404 | ok |
| squishy/minjs.min.js | 1.186 | 1.035 | 1.39 | 1.358 | ok |
| squishy/photo.jpg | 1.010 | 4.529 | 1.39 | 1.379 | ok |
| squishy/symbols.dwarf | 1.199 | 1.127 | 1.27 | 1.257 | ok |
| squishy/winexe.exe | 1.233 | 1.693 | 1.40 | 1.386 | ok |

- archive ratio: 1.152
- encode wall (ours/7zz): 1.415
- decode wall (ours/best 7zz): 1.38
- x wall (ours/7zz): 1.35

**ppmd** (writer: both)

| member | ratio us/7zz | encode us/7zz | decode us/best-7zz | x us/7zz | x byte-exact |
|---|---:|---:|---:|---:|---|
| silesia/ooffice | 1.000 | 0.975 | 0.98 | 0.946 | ok |
| silesia/reymont | 1.000 | 1.061 | 1.01 | 0.982 | ok |
| silesia/sao | 1.000 | 0.958 | 0.93 | 0.905 | ok |
| silesia/x-ray | 1.000 | 0.949 | 0.95 | 0.929 | ok |
| silesia/xml | 1.000 | 1.090 | 1.01 | 0.985 | ok |
| squishy/armexe.elf | 1.000 | 0.983 | 0.94 | 0.913 | ok |
| squishy/engine.wasm | 1.000 | 0.992 | 0.95 | 0.963 | ok |
| squishy/markup.xml | 1.000 | 1.060 | 1.04 | 0.953 | ok |
| squishy/minjs.min.js | 1.000 | 1.036 | 0.96 | 1.020 | ok |
| squishy/photo.jpg | 1.000 | 0.910 | 0.90 | 0.908 | ok |
| squishy/symbols.dwarf | 1.000 | 0.942 | 0.93 | 0.940 | ok |
| squishy/winexe.exe | 1.037 | 1.021 | 1.00 | 1.009 | ok |

- archive ratio: 1.003
- encode wall (ours/7zz): 0.997
- decode wall (ours/best 7zz): 0.97
- x wall (ours/7zz): 0.95

**bzip2** (writer: both)

| member | ratio us/7zz | encode us/7zz | decode us/best-7zz | x us/7zz | x byte-exact |
|---|---:|---:|---:|---:|---|
| silesia/ooffice | 1.000 | 0.806 | 2.27 | 2.179 | ok |
| silesia/reymont | 1.000 | 0.644 | 1.55 | 1.509 | ok |
| silesia/sao | 1.000 | 1.054 | 2.05 | 2.048 | ok |
| silesia/x-ray | 1.000 | 0.945 | 1.81 | 1.690 | ok |
| silesia/xml | 1.000 | 0.732 | 1.31 | 1.258 | ok |
| squishy/armexe.elf | 1.000 | 0.805 | 1.63 | 1.575 | ok |
| squishy/engine.wasm | 1.000 | 0.807 | 1.47 | 1.444 | ok |
| squishy/markup.xml | 1.000 | 0.728 | 1.53 | 1.515 | ok |
| squishy/minjs.min.js | 0.998 | 0.704 | 1.77 | 1.717 | ok |
| squishy/photo.jpg | 1.000 | 1.193 | 2.31 | 2.252 | ok |
| squishy/symbols.dwarf | 0.998 | 0.680 | 1.57 | 1.547 | ok |
| squishy/winexe.exe | 1.035 | 0.699 | 2.07 | 2.138 | ok |

- archive ratio: 1.003
- encode wall (ours/7zz): 0.803
- decode wall (ours/best 7zz): 1.75
- x wall (ours/7zz): 1.71

**deflate** (writer: both)

| member | ratio us/7zz | encode us/7zz | decode us/best-7zz | x us/7zz | x byte-exact |
|---|---:|---:|---:|---:|---|
| silesia/ooffice | 1.021 | 0.226 | 0.42 | 0.450 | ok |
| silesia/reymont | 1.100 | 0.126 | 0.46 | 0.477 | ok |
| silesia/sao | 1.017 | 0.336 | 0.45 | 0.480 | ok |
| silesia/x-ray | 1.041 | 0.285 | 0.41 | 0.429 | ok |
| silesia/xml | 1.026 | 0.096 | 0.70 | 0.723 | ok |
| squishy/armexe.elf | 1.018 | 0.248 | 0.55 | 0.568 | ok |
| squishy/engine.wasm | 1.028 | 0.230 | 0.57 | 0.573 | ok |
| squishy/markup.xml | 1.026 | 0.120 | 0.44 | 0.483 | ok |
| squishy/minjs.min.js | 1.035 | 0.162 | 0.47 | 0.514 | ok |
| squishy/photo.jpg | 0.998 | 0.548 | 0.59 | 0.618 | ok |
| squishy/symbols.dwarf | 1.024 | 0.175 | 0.61 | 0.601 | ok |
| squishy/winexe.exe | 1.055 | 0.190 | 0.42 | 0.455 | ok |

- archive ratio: 1.032
- encode wall (ours/7zz): 0.204
- decode wall (ours/best 7zz): 0.50
- x wall (ours/7zz): 0.52

**deflate64** (writer: both)

| member | ratio us/7zz | encode us/7zz | decode us/best-7zz | x us/7zz | x byte-exact |
|---|---:|---:|---:|---:|---|
| silesia/ooffice | 1.054 | 0.627 | 1.61 | 1.610 | ok |
| silesia/reymont | 1.204 | 0.263 | 1.76 | 1.685 | ok |
| silesia/sao | 1.046 | 0.946 | 1.90 | 1.835 | ok |
| silesia/x-ray | 1.039 | 1.031 | 1.44 | 1.416 | ok |
| silesia/xml | 1.122 | 0.211 | 2.02 | 1.850 | ok |
| squishy/armexe.elf | 1.049 | 0.652 | 1.40 | 1.338 | ok |
| squishy/engine.wasm | 1.086 | 0.552 | 1.28 | 1.279 | ok |
| squishy/markup.xml | 1.092 | 0.295 | 1.71 | 1.632 | ok |
| squishy/minjs.min.js | 1.097 | 0.365 | 1.54 | 1.486 | ok |
| squishy/photo.jpg | 0.999 | 2.059 | 1.95 | 1.891 | ok |
| squishy/symbols.dwarf | 1.073 | 0.409 | 1.35 | 1.302 | ok |
| squishy/winexe.exe | 1.105 | 0.519 | 1.53 | 1.483 | ok |

- archive ratio: 1.079
- encode wall (ours/7zz): 0.537
- decode wall (ours/best 7zz): 1.61
- x wall (ours/7zz): 1.55

**delta** (writer: 7zz_only; decode-side only, ours rides 7zz's archive)

| member | ratio us/7zz | encode us/7zz | decode us/best-7zz | x us/7zz | x byte-exact |
|---|---:|---:|---:|---:|---|
| silesia/ooffice | - | - | 1.52 | 1.461 | ok |
| silesia/reymont | - | - | 1.55 | 1.490 | ok |
| silesia/sao | - | - | 1.52 | 1.487 | ok |
| silesia/x-ray | - | - | 1.54 | 1.468 | ok |
| silesia/xml | - | - | 1.64 | 1.471 | ok |
| squishy/armexe.elf | - | - | 1.39 | 1.349 | ok |
| squishy/engine.wasm | - | - | 1.35 | 1.325 | ok |
| squishy/markup.xml | - | - | 1.52 | 1.474 | ok |
| squishy/minjs.min.js | - | - | 1.47 | 1.438 | ok |
| squishy/photo.jpg | - | - | 2.44 | 1.581 | ok |
| squishy/symbols.dwarf | - | - | 1.37 | 1.337 | ok |
| squishy/winexe.exe | - | - | 1.52 | 1.466 | ok |

- decode wall (ours/best 7zz): 1.55
- x wall (ours/7zz): 1.44

**bcj_x86** (writer: 7zz_only; decode-side only, ours rides 7zz's archive)

| member | ratio us/7zz | encode us/7zz | decode us/best-7zz | x us/7zz | x byte-exact |
|---|---:|---:|---:|---:|---|
| silesia/ooffice | - | - | 1.49 | 1.475 | ok |
| silesia/reymont | - | - | 1.56 | 1.491 | ok |
| silesia/sao | - | - | 1.51 | 1.499 | ok |
| silesia/x-ray | - | - | 1.61 | 1.585 | ok |
| silesia/xml | - | - | 1.52 | 1.472 | ok |
| squishy/armexe.elf | - | - | 1.35 | 1.326 | ok |
| squishy/engine.wasm | - | - | 1.33 | 1.288 | ok |
| squishy/markup.xml | - | - | 1.58 | 1.514 | ok |
| squishy/minjs.min.js | - | - | 1.46 | 1.423 | ok |
| squishy/photo.jpg | - | - | 1.47 | 1.456 | ok |
| squishy/symbols.dwarf | - | - | 1.31 | 1.264 | ok |
| squishy/winexe.exe | - | - | 1.91 | 1.394 | ok |

- decode wall (ours/best 7zz): 1.50
- x wall (ours/7zz): 1.43

**aes_lzma2** (writer: 7zz_only; decode-side only, ours rides 7zz's archive)

| member | ratio us/7zz | encode us/7zz | decode us/best-7zz | x us/7zz | x byte-exact |
|---|---:|---:|---:|---:|---|
| silesia/ooffice | - | - | 1.93 | 1.874 | ok |
| silesia/reymont | - | - | 2.11 | 2.024 | ok |
| silesia/sao | - | - | 1.90 | 1.854 | ok |
| silesia/x-ray | - | - | 1.93 | 1.874 | ok |
| silesia/xml | - | - | 2.35 | 2.246 | ok |
| squishy/armexe.elf | - | - | 2.38 | 2.351 | ok |
| squishy/engine.wasm | - | - | 2.48 | 2.150 | ok |
| squishy/markup.xml | - | - | 2.08 | 1.990 | ok |
| squishy/minjs.min.js | - | - | 2.19 | 2.105 | ok |
| squishy/photo.jpg | - | - | 1.91 | 1.867 | ok |
| squishy/symbols.dwarf | - | - | 2.52 | 2.455 | ok |
| squishy/winexe.exe | - | - | 1.74 | 2.883 | ok |

- decode wall (ours/best 7zz): 2.11
- x wall (ours/7zz): 2.12

**chain_arm** (writer: both)

| member | ratio us/7zz | encode us/7zz | decode us/best-7zz | x us/7zz | x byte-exact |
|---|---:|---:|---:|---:|---|
| silesia/ooffice | 1.000 | 1.243 | 1.48 | 1.489 | ok |
| silesia/reymont | 0.989 | 1.250 | 1.49 | 1.532 | ok |
| silesia/sao | 1.000 | 1.195 | 1.51 | 1.520 | ok |
| silesia/x-ray | 1.001 | 1.181 | 1.60 | 1.601 | ok |
| silesia/xml | 0.937 | 1.867 | 1.45 | 1.527 | ok |
| squishy/armexe.elf | 0.998 | 1.332 | 1.35 | 1.315 | ok |
| squishy/engine.wasm | 1.001 | 1.264 | 1.28 | 1.267 | ok |
| squishy/markup.xml | 0.974 | 1.339 | 1.49 | 1.536 | ok |
| squishy/minjs.min.js | 0.994 | 1.322 | 1.40 | 1.343 | ok |
| squishy/photo.jpg | 1.000 | 1.276 | 1.51 | 1.507 | ok |
| squishy/symbols.dwarf | 0.999 | 1.288 | 1.30 | 1.278 | ok |
| squishy/winexe.exe | 0.999 | 1.404 | 1.44 | 1.498 | ok |

- archive ratio: 0.991
- encode wall (ours/7zz): 1.321
- decode wall (ours/best 7zz): 1.44
- x wall (ours/7zz): 1.45

**chain_bcj** (writer: both)

| member | ratio us/7zz | encode us/7zz | decode us/best-7zz | x us/7zz | x byte-exact |
|---|---:|---:|---:|---:|---|
| silesia/ooffice | 1.000 | 1.281 | 1.49 | 1.453 | ok |
| silesia/reymont | 0.989 | 1.217 | 1.52 | 1.487 | ok |
| silesia/sao | 0.999 | 1.160 | 1.53 | 1.496 | ok |
| silesia/x-ray | 1.002 | 1.221 | 1.61 | 1.577 | ok |
| silesia/xml | 0.937 | 1.901 | 1.51 | 1.459 | ok |
| squishy/armexe.elf | 0.999 | 1.386 | 1.36 | 1.346 | ok |
| squishy/engine.wasm | 1.001 | 1.261 | 1.30 | 1.290 | ok |
| squishy/markup.xml | 0.974 | 1.311 | 1.54 | 1.477 | ok |
| squishy/minjs.min.js | 0.994 | 1.337 | 1.44 | 1.388 | ok |
| squishy/photo.jpg | 1.000 | 1.175 | 1.49 | 1.478 | ok |
| squishy/symbols.dwarf | 0.998 | 1.311 | 1.32 | 1.283 | ok |
| squishy/winexe.exe | 0.999 | 1.366 | 1.51 | 1.406 | ok |

- archive ratio: 0.991
- encode wall (ours/7zz): 1.316
- decode wall (ours/best 7zz): 1.46
- x wall (ours/7zz): 1.43

**chain_delta** (writer: both)

| member | ratio us/7zz | encode us/7zz | decode us/best-7zz | x us/7zz | x byte-exact |
|---|---:|---:|---:|---:|---|
| silesia/ooffice | 0.999 | 1.280 | 1.53 | 1.541 | ok |
| silesia/reymont | 0.998 | 1.262 | 1.56 | 1.576 | ok |
| silesia/sao | 1.000 | 1.214 | 1.53 | 1.535 | ok |
| silesia/x-ray | 1.000 | 1.188 | 1.61 | 1.624 | ok |
| silesia/xml | 0.969 | 2.022 | 1.62 | 1.686 | ok |
| squishy/armexe.elf | 0.999 | 1.243 | 1.41 | 1.368 | ok |
| squishy/engine.wasm | 0.999 | 1.363 | 1.37 | 1.322 | ok |
| squishy/markup.xml | 0.990 | 1.449 | 1.57 | 1.581 | ok |
| squishy/minjs.min.js | 0.997 | 1.319 | 1.50 | 1.429 | ok |
| squishy/photo.jpg | 1.000 | 1.372 | 2.45 | 1.882 | ok |
| squishy/symbols.dwarf | 1.000 | 1.360 | 1.38 | 1.353 | ok |
| squishy/winexe.exe | 0.998 | 1.751 | 1.46 | 0.682 | ok |

- archive ratio: 0.996
- encode wall (ours/7zz): 1.385
- decode wall (ours/best 7zz): 1.56
- x wall (ours/7zz): 1.43


---

_Outlier note (adversarial review F47): chain_delta `photo.jpg` decode
2.45× and x 1.882×, and chain_delta `winexe.exe` x 0.682× (ours *faster*
on x while 1.46× slower on `t`) stand inside the tables and ride the
geomeans unchanged; no sibling cell reproduces either — they are the
receipt's unexplained residual until a rerun turns them into signal or
noise.

_Landed (F53): the run's env.json records commit e0203a9 with
`dirty: 5` — five untracked PR-scratch files (`body.md`, `title.txt`,
`terms_overlap.txt`, `oracle_receipt.log`, `scripts/census/
chain_ab_stdout.txt`), no source drift. The data landed at the branch
heads after the tap-hang fix round (the release binary was rebuilt with
the AES-over-chain decode that fixed winexe.exe's 3 aes_lzma2 rows —
the earlier run's binary had cried "not yet implemented" there; see
STATUS's machinery row). Regenerate this table with
`scripts/census/report.py census-v20-chain-lanes.jsonl --env
env-v20-chain-lanes.json` — labels and numbers reproduce byte-exact.
