| member | bytes | ratio us/7zz | encode us/7zz | decode us/best-7zz |
|---|---:|---:|---:|---:|

**Geomeans over 0 OK cells:**

- archive size (ours/7zz): nan
- encode wall (ours/7zz): nan
- decode wall (ours/best 7zz): nan

_env: commit 2eeb07f89b80, Neoverse-V1, 4 cores, aarch64, 7zz 7-Zip (z) 25.01 (arm64) : Copyright (c) 1999-2025 Igor Pavlov : 2025-08-03, dict 1m, levels [5], codecs bcj_x86 chain_bcj, repeat 2, max_mb 9, large_mb 0, 2026-12-08T01:12:24+00:00_

### Codec lanes (CENSUS_CODECS)

**bcj_x86** (writer: 7zz_only; decode-side only, ours rides 7zz's archive)

| member | ratio us/7zz | encode us/7zz | decode us/best-7zz | x us/7zz | x byte-exact |
|---|---:|---:|---:|---:|---|
| silesia/ooffice | - | - | 1.10 | 1.180 | ok |
| silesia/reymont | - | - | 1.03 | 1.143 | ok |
| silesia/sao | - | - | 1.12 | 1.151 | ok |
| silesia/x-ray | - | - | 1.15 | 1.207 | ok |
| silesia/xml | - | - | 0.93 | 1.168 | ok |
| squishy/armexe.elf | - | - | 1.03 | 0.974 | ok |
| squishy/engine.wasm | - | - | 0.98 | 0.871 | ok |
| squishy/markup.xml | - | - | 0.99 | 1.140 | ok |
| squishy/minjs.min.js | - | - | 1.02 | 1.074 | ok |
| squishy/photo.jpg | - | - | 1.12 | 1.152 | ok |
| squishy/symbols.dwarf | - | - | 1.00 | 0.993 | ok |
| squishy/winexe.exe | - | - | 1.05 | 0.796 | ok |

- decode wall (ours/best 7zz): 1.04
- x wall (ours/7zz): 1.06

**chain_bcj** (writer: both)

| member | ratio us/7zz | encode us/7zz | decode us/best-7zz | x us/7zz | x byte-exact |
|---|---:|---:|---:|---:|---|
| silesia/ooffice | 1.000 | 1.347 | 1.10 | 1.146 | ok |
| silesia/reymont | 0.989 | 1.213 | 1.04 | 1.192 | ok |
| silesia/sao | 0.999 | 1.162 | 1.15 | 1.183 | ok |
| silesia/x-ray | 1.002 | 1.170 | 1.16 | 1.218 | ok |
| silesia/xml | 0.937 | 1.832 | 0.97 | 1.215 | ok |
| squishy/armexe.elf | 0.999 | 1.267 | 1.01 | 0.915 | ok |
| squishy/engine.wasm | 1.001 | 1.193 | 1.01 | 0.958 | ok |
| squishy/markup.xml | 0.974 | 1.267 | 1.04 | 1.186 | ok |
| squishy/minjs.min.js | 0.994 | 1.299 | 1.05 | 1.114 | ok |
| squishy/photo.jpg | 1.000 | 1.126 | 1.14 | 1.152 | ok |
| squishy/symbols.dwarf | 0.998 | 1.276 | 0.97 | 0.999 | ok |
| squishy/winexe.exe | 0.999 | 1.417 | 1.09 | 1.137 | ok |

- archive ratio: 0.991
- encode wall (ours/7zz): 1.287
- decode wall (ours/best 7zz): 1.06
- x wall (ours/7zz): 1.11

