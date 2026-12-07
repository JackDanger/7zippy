| member | bytes | ratio us/7zz | encode us/7zz | decode us/best-7zz |
|---|---:|---:|---:|---:|
| silesia/ooffice | 5.9 MB | 1.000 | 1.13 | 1.32 |
| silesia/reymont | 6.3 MB | 0.989 | 1.03 | 1.37 |
| silesia/sao | 6.9 MB | 1.000 | 1.02 | 1.28 |
| silesia/x-ray | 8.1 MB | 1.001 | 1.13 | 1.40 |
| silesia/xml | 5.1 MB | 0.937 | 1.83 | 1.31 |
| squishy/armexe.elf | 1.1 MB | 0.998 | 1.31 | 1.17 |
| squishy/engine.wasm | 847.9 kB | 1.001 | 1.03 | 1.56 |
| squishy/markup.xml | 7.6 MB | 0.974 | 1.09 | 1.21 |
| squishy/minjs.min.js | 3.4 MB | 0.994 | 1.22 | 1.19 |
| squishy/photo.jpg | 6.2 MB | 1.000 | 1.17 | 1.22 |
| squishy/symbols.dwarf | 1.0 MB | 0.998 | 1.27 | 1.11 |
| squishy/winexe.exe | 3.9 MB | 1.037 | 1.33 | 1.23 |

**Geomeans over 12 OK cells:**

- archive size (ours/7zz): 0.994
- encode wall (ours/7zz): 1.20
- decode wall (ours/best 7zz): 1.27

**x walls (extract-to-disk, both engines; `t` sits beside them in the main table; ADVERSARIAL_REVIEW F2).** Receipt note: `7zippy x` does not CRC-verify (src/cli.rs::cmd_extract — the only CLI CRC gate is cmd_test), `7zz x` does; `exact` is the untimed diff -r against a truth copy.

| member | x wall us/7zz | us exact / 7zz exact |
|---|---:|---|
| silesia/ooffice | 1.183 | ok / ok |
| silesia/reymont | 1.290 | ok / ok |
| silesia/sao | 1.480 | ok / ok |
| silesia/x-ray | 1.419 | ok / ok |
| silesia/xml | 1.237 | ok / ok |
| squishy/armexe.elf | 1.165 | ok / ok |
| squishy/engine.wasm | 1.005 | ok / ok |
| squishy/markup.xml | 1.252 | ok / ok |
| squishy/minjs.min.js | 1.193 | ok / ok |
| squishy/photo.jpg | 1.215 | ok / ok |
| squishy/symbols.dwarf | 1.036 | ok / ok |
| squishy/winexe.exe | 1.231 | ok / ok |

- x wall geomean (ours/7zz): 1.219

_env: commit 530ef071fb8c, Neoverse-V1, 4 cores, aarch64, 7zz 7-Zip (z) 25.01 (arm64) : Copyright (c) 1999-2025 Igor Pavlov : 2025-08-03, dict 1m, levels [5], codecs lzma2 chain_arm, repeat 2, max_mb 9, large_mb 0, 2026-12-07T08:03:13+00:00_

### Codec lanes (CENSUS_CODECS)

**chain_arm** (writer: both)

| member | ratio us/7zz | encode us/7zz | decode us/best-7zz | x us/7zz | x byte-exact |
|---|---:|---:|---:|---:|---|
| silesia/ooffice | 1.000 | 0.952 | 2.14 | 1.819 | ok |
| silesia/reymont | 0.989 | 1.079 | 1.76 | 0.621 | ok |
| silesia/sao | 1.000 | 1.267 | 1.11 | 1.427 | ok |
| silesia/x-ray | 1.001 | 1.115 | 1.39 | 1.504 | ok |
| silesia/xml | 0.937 | 1.841 | 1.17 | 1.397 | ok |
| squishy/armexe.elf | 0.998 | 0.996 | 1.17 | 1.164 | ok |
| squishy/engine.wasm | 1.001 | 1.406 | 1.81 | 1.383 | ok |
| squishy/markup.xml | 0.974 | 1.182 | 1.25 | 1.533 | ok |
| squishy/minjs.min.js | 0.994 | 1.297 | 1.24 | 1.280 | ok |
| squishy/photo.jpg | 1.000 | 1.134 | 1.27 | 1.291 | ok |
| squishy/symbols.dwarf | 0.999 | 1.276 | 1.16 | 1.137 | ok |
| squishy/winexe.exe | 0.999 | 1.312 | 1.20 | 1.223 | ok |

- archive ratio: 0.991
- encode wall (ours/7zz): 1.220
- decode wall (ours/best 7zz): 1.36
- x wall (ours/7zz): 1.28

