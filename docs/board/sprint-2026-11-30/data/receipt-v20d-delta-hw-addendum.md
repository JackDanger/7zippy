| member | bytes | ratio us/7zz | encode us/7zz | decode us/best-7zz |
|---|---:|---:|---:|---:|

**Geomeans over 0 OK cells:**

- archive size (ours/7zz): nan
- encode wall (ours/7zz): nan
- decode wall (ours/best 7zz): nan

_env: commit 2d1a5c6a6d42, Neoverse-V1, 4 cores, aarch64, 7zz 7-Zip (z) 25.01 (arm64) : Copyright (c) 1999-2025 Igor Pavlov : 2025-08-03, dict 1m, levels [5], codecs delta, repeat 2, max_mb 9, large_mb 0, 2026-12-05T04:13:29+00:00_

### Codec lanes (CENSUS_CODECS)

**delta** (writer: 7zz_only; decode-side only, ours rides 7zz's archive)

| member | ratio us/7zz | encode us/7zz | decode us/best-7zz | x us/7zz | x byte-exact |
|---|---:|---:|---:|---:|---|
| silesia/ooffice | - | - | 1.46 | 1.458 | ok |
| silesia/reymont | - | - | 1.45 | 1.423 | ok |
| silesia/sao | - | - | 1.48 | 1.473 | ok |
| silesia/x-ray | - | - | 1.48 | 1.496 | ok |
| silesia/xml | - | - | 1.45 | 1.452 | ok |
| squishy/armexe.elf | - | - | 1.34 | 1.285 | ok |
| squishy/engine.wasm | - | - | 1.31 | 1.289 | ok |
| squishy/markup.xml | - | - | 1.44 | 1.458 | ok |
| squishy/minjs.min.js | - | - | 1.43 | 1.425 | ok |
| squishy/photo.jpg | - | - | 1.80 | 1.642 | ok |
| squishy/symbols.dwarf | - | - | 1.33 | 1.311 | ok |
| squishy/winexe.exe | - | - | 1.45 | 1.435 | ok |

- decode wall (ours/best 7zz): 1.45
- x wall (ours/7zz): 1.43

