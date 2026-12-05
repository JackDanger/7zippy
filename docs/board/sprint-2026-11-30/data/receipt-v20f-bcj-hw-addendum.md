| member | bytes | ratio us/7zz | encode us/7zz | decode us/best-7zz |
|---|---:|---:|---:|---:|

**Geomeans over 0 OK cells:**

- archive size (ours/7zz): nan
- encode wall (ours/7zz): nan
- decode wall (ours/best 7zz): nan

_env: commit 2d1a5c6a6d42, Neoverse-V1, 4 cores, aarch64, 7zz 7-Zip (z) 25.01 (arm64) : Copyright (c) 1999-2025 Igor Pavlov : 2025-08-03, dict 1m, levels [5], codecs bcj_x86 chain_bcj, repeat 2, max_mb 9, large_mb 0, 2026-12-05T04:30:40+00:00_

**Chain thread-scaling (`-m0=<filter> -m1=lzma2` two-coder fan-out, CENSUS_CHAIN_MULTI; ours rides #71's fragment queue via XZIPPY_PAR_THREADS, 7zz rides -mmt):**

**chain_arm:**

| CPU count | encode 7zz (ms) | encode us (ms) | us/7zz |
|---:|---:|---:|---:|
| 1 | 8,518 | 10,355 | 1.22 |
| 2 | 3,477 | 5,343 | 1.54 |
| 3 | 3,260 | 3,523 | 1.08 |
| 4 | 1,761 | 2,905 | 1.65 |

- decode (max 4 CPUs): 7zz 125 ms vs us 268 ms (2.14x); bundle: 27.5 MB in, 12.0 MB 7zz archive

**chain_bcj:**

| CPU count | encode 7zz (ms) | encode us (ms) | us/7zz |
|---:|---:|---:|---:|
| 1 | 8,247 | 10,168 | 1.23 |
| 2 | 3,482 | 5,363 | 1.54 |
| 3 | 3,384 | 3,727 | 1.10 |
| 4 | 1,788 | 2,927 | 1.64 |

- decode (max 4 CPUs): 7zz 123 ms vs us 262 ms (2.13x); bundle: 27.5 MB in, 11.6 MB 7zz archive


### Codec lanes (CENSUS_CODECS)

**bcj_x86** (writer: 7zz_only; decode-side only, ours rides 7zz's archive)

| member | ratio us/7zz | encode us/7zz | decode us/best-7zz | x us/7zz | x byte-exact |
|---|---:|---:|---:|---:|---|
| silesia/ooffice | - | - | 1.42 | 1.474 | ok |
| silesia/reymont | - | - | 1.37 | 1.487 | ok |
| silesia/sao | - | - | 1.45 | 1.475 | ok |
| silesia/x-ray | - | - | 1.52 | 1.558 | ok |
| silesia/xml | - | - | 1.31 | 1.277 | ok |
| squishy/armexe.elf | - | - | 1.30 | 1.270 | ok |
| squishy/engine.wasm | - | - | 1.23 | 1.201 | ok |
| squishy/markup.xml | - | - | 1.36 | 1.472 | ok |
| squishy/minjs.min.js | - | - | 1.36 | 1.341 | ok |
| squishy/photo.jpg | - | - | 1.44 | 1.447 | ok |
| squishy/symbols.dwarf | - | - | 1.23 | 1.241 | ok |
| squishy/winexe.exe | - | - | 1.37 | 1.390 | ok |

- decode wall (ours/best 7zz): 1.36
- x wall (ours/7zz): 1.38

**chain_bcj** (writer: both)

| member | ratio us/7zz | encode us/7zz | decode us/best-7zz | x us/7zz | x byte-exact |
|---|---:|---:|---:|---:|---|
| silesia/ooffice | 1.000 | 1.203 | 1.43 | 0.972 | ok |
| silesia/reymont | 0.989 | 1.196 | 1.38 | 1.478 | ok |
| silesia/sao | 0.999 | 1.158 | 1.47 | 1.505 | ok |
| silesia/x-ray | 1.002 | 1.165 | 1.55 | 1.564 | ok |
| silesia/xml | 0.937 | 1.843 | 1.29 | 1.494 | ok |
| squishy/armexe.elf | 0.999 | 1.246 | 1.32 | 1.245 | ok |
| squishy/engine.wasm | 1.001 | 1.191 | 1.26 | 1.201 | ok |
| squishy/markup.xml | 0.974 | 1.302 | 1.38 | 1.423 | ok |
| squishy/minjs.min.js | 0.994 | 1.298 | 1.35 | 1.362 | ok |
| squishy/photo.jpg | 1.000 | 1.145 | 1.46 | 1.455 | ok |
| squishy/symbols.dwarf | 0.998 | 1.279 | 1.25 | 1.193 | ok |
| squishy/winexe.exe | 0.999 | 1.322 | 1.35 | 1.409 | ok |

- archive ratio: 0.991
- encode wall (ours/7zz): 1.269
- decode wall (ours/best 7zz): 1.37
- x wall (ours/7zz): 1.35

