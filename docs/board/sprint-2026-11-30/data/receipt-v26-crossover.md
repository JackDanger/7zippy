| member | bytes | ratio us/7zz | encode us/7zz | decode us/best-7zz |
|---|---:|---:|---:|---:|
| silesia/ooffice | 5.9 MB | 1.000 | 1.18 | 1.04 |
| silesia/reymont | 6.3 MB | 0.989 | 1.19 | 1.03 |
| silesia/sao | 6.9 MB | 1.000 | 1.15 | 1.08 |
| silesia/x-ray | 8.1 MB | 1.001 | 1.13 | 1.07 |
| silesia/xml | 5.1 MB | 0.937 | 1.84 | 0.94 |
| squishy/armexe.elf | 1.1 MB | 0.998 | 1.27 | 0.97 |
| squishy/engine.wasm | 847.9 kB | 1.001 | 1.19 | 0.96 |
| squishy/markup.xml | 7.6 MB | 0.974 | 1.32 | 1.00 |
| squishy/minjs.min.js | 3.4 MB | 0.994 | 1.28 | 1.01 |
| squishy/photo.jpg | 6.2 MB | 1.000 | 1.14 | 1.05 |
| squishy/symbols.dwarf | 1.0 MB | 0.998 | 1.28 | 0.95 |
| squishy/winexe.exe | 3.9 MB | 1.037 | 1.34 | 1.00 |

**Geomeans over 12 OK cells:**

- archive size (ours/7zz): 0.994
- encode wall (ours/7zz): 1.26
- decode wall (ours/best 7zz): 1.01

**x walls (extract-to-disk, both engines; `t` sits beside them in the main table; ADVERSARIAL_REVIEW F2).** Receipt note: `7zippy x` does not CRC-verify (src/cli.rs::cmd_extract — the only CLI CRC gate is cmd_test), `7zz x` does; `exact` is the untimed diff -r against a truth copy.

| member | x wall us/7zz | us exact / 7zz exact |
|---|---:|---|
| silesia/ooffice | 1.108 | ok / ok |
| silesia/reymont | 1.081 | ok / ok |
| silesia/sao | 1.100 | ok / ok |
| silesia/x-ray | 1.126 | ok / ok |
| silesia/xml | 1.027 | ok / ok |
| squishy/armexe.elf | 0.960 | ok / ok |
| squishy/engine.wasm | 0.930 | ok / ok |
| squishy/markup.xml | 1.055 | ok / ok |
| squishy/minjs.min.js | 1.050 | ok / ok |
| squishy/photo.jpg | 1.071 | ok / ok |
| squishy/symbols.dwarf | 1.027 | ok / ok |
| squishy/winexe.exe | 1.053 | ok / ok |

- x wall geomean (ours/7zz): 1.047

_env: commit 048b34fbf4da, Neoverse-V1, 4 cores, aarch64, 7zz 7-Zip (z) 25.01 (arm64) : Copyright (c) 1999-2025 Igor Pavlov : 2025-08-03, dict 1m, levels [5], codecs lzma2 chain_arm chain_bcj, repeat 2, max_mb 9, large_mb 0, 2026-12-08T08:49:40+00:00_

### Codec lanes (CENSUS_CODECS)

**chain_arm** (writer: both)

| member | ratio us/7zz | encode us/7zz | decode us/best-7zz | x us/7zz | x byte-exact |
|---|---:|---:|---:|---:|---|
| silesia/ooffice | 1.000 | 1.197 | 1.04 | 1.072 | ok |
| silesia/reymont | 0.989 | 1.235 | 1.01 | 1.355 | ok |
| silesia/sao | 1.000 | 1.141 | 1.05 | 1.128 | ok |
| silesia/x-ray | 1.001 | 1.145 | 1.06 | 1.154 | ok |
| silesia/xml | 0.937 | 1.834 | 0.95 | 1.291 | ok |
| squishy/armexe.elf | 0.998 | 1.273 | 0.99 | 0.971 | ok |
| squishy/engine.wasm | 1.001 | 1.224 | 0.95 | 0.902 | ok |
| squishy/markup.xml | 0.974 | 1.273 | 1.01 | 1.038 | ok |
| squishy/minjs.min.js | 0.994 | 1.290 | 1.01 | 1.058 | ok |
| squishy/photo.jpg | 1.000 | 1.175 | 1.07 | 1.132 | ok |
| squishy/symbols.dwarf | 0.999 | 1.281 | 0.94 | 0.931 | ok |
| squishy/winexe.exe | 0.999 | 1.321 | 1.02 | 1.105 | ok |

- archive ratio: 0.991
- encode wall (ours/7zz): 1.272
- decode wall (ours/best 7zz): 1.01
- x wall (ours/7zz): 1.09

**chain_bcj** (writer: both)

| member | ratio us/7zz | encode us/7zz | decode us/best-7zz | x us/7zz | x byte-exact |
|---|---:|---:|---:|---:|---|
| silesia/ooffice | 1.000 | 1.220 | 1.01 | 1.071 | ok |
| silesia/reymont | 0.989 | 1.226 | 0.97 | 1.056 | ok |
| silesia/sao | 0.999 | 1.131 | 1.04 | 1.090 | ok |
| silesia/x-ray | 1.002 | 1.175 | 1.05 | 1.098 | ok |
| silesia/xml | 0.937 | 1.833 | 0.91 | 1.135 | ok |
| squishy/armexe.elf | 0.999 | 1.287 | 0.97 | 0.936 | ok |
| squishy/engine.wasm | 1.001 | 1.208 | 0.94 | 0.894 | ok |
| squishy/markup.xml | 0.974 | 1.251 | 0.98 | 1.079 | ok |
| squishy/minjs.min.js | 0.994 | 1.296 | 0.98 | 1.027 | ok |
| squishy/photo.jpg | 1.000 | 1.135 | 1.05 | 1.077 | ok |
| squishy/symbols.dwarf | 0.998 | 1.282 | 0.91 | 0.941 | ok |
| squishy/winexe.exe | 0.999 | 1.355 | 1.01 | 0.971 | ok |

- archive ratio: 0.991
- encode wall (ours/7zz): 1.273
- decode wall (ours/best 7zz): 0.99
- x wall (ours/7zz): 1.03

