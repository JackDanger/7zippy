| member | bytes | ratio us/7zz | encode us/7zz | decode us/best-7zz |
|---|---:|---:|---:|---:|
| silesia/ooffice | 5.9 MB | 1.000 | 1.20 | 1.13 |
| silesia/reymont | 6.3 MB | 0.989 | 1.24 | 1.09 |
| silesia/sao | 6.9 MB | 1.000 | 1.16 | 1.14 |
| silesia/x-ray | 8.1 MB | 1.001 | 1.14 | 1.19 |
| silesia/xml | 5.1 MB | 0.937 | 1.83 | 1.00 |
| squishy/armexe.elf | 1.1 MB | 0.998 | 1.27 | 1.10 |
| squishy/engine.wasm | 847.9 kB | 1.001 | 1.22 | 1.00 |
| squishy/markup.xml | 7.6 MB | 0.974 | 1.26 | 1.08 |
| squishy/minjs.min.js | 3.4 MB | 0.994 | 1.29 | 1.06 |
| squishy/photo.jpg | 6.2 MB | 1.000 | 1.17 | 1.14 |
| squishy/symbols.dwarf | 1.0 MB | 0.998 | 1.27 | 1.01 |
| squishy/winexe.exe | 3.9 MB | 1.037 | 1.32 | 1.09 |

**Geomeans over 12 OK cells:**

- archive size (ours/7zz): 0.994
- encode wall (ours/7zz): 1.27
- decode wall (ours/best 7zz): 1.09

**x walls (extract-to-disk, both engines; `t` sits beside them in the main table; ADVERSARIAL_REVIEW F2).** Receipt note: `7zippy x` does not CRC-verify (src/cli.rs::cmd_extract — the only CLI CRC gate is cmd_test), `7zz x` does; `exact` is the untimed diff -r against a truth copy.

| member | x wall us/7zz | us exact / 7zz exact |
|---|---:|---|
| silesia/ooffice | 1.189 | ok / ok |
| silesia/reymont | 1.205 | ok / ok |
| silesia/sao | 1.149 | ok / ok |
| silesia/x-ray | 1.242 | ok / ok |
| silesia/xml | 1.079 | ok / ok |
| squishy/armexe.elf | 1.038 | ok / ok |
| squishy/engine.wasm | 0.997 | ok / ok |
| squishy/markup.xml | 1.128 | ok / ok |
| squishy/minjs.min.js | 1.085 | ok / ok |
| squishy/photo.jpg | 1.154 | ok / ok |
| squishy/symbols.dwarf | 1.022 | ok / ok |
| squishy/winexe.exe | 1.134 | ok / ok |

- x wall geomean (ours/7zz): 1.116

_env: commit fad532b7c5df, Neoverse-V1, 4 cores, aarch64, 7zz 7-Zip (z) 25.01 (arm64) : Copyright (c) 1999-2025 Igor Pavlov : 2025-08-03, dict 1m, levels [5], codecs lzma2 chain_arm, repeat 2, max_mb 9, large_mb 0, 2026-12-07T08:48:21+00:00_

### Codec lanes (CENSUS_CODECS)

**chain_arm** (writer: both)

| member | ratio us/7zz | encode us/7zz | decode us/best-7zz | x us/7zz | x byte-exact |
|---|---:|---:|---:|---:|---|
| silesia/ooffice | 1.000 | 1.216 | 1.16 | 1.248 | ok |
| silesia/reymont | 0.989 | 1.199 | 1.16 | 1.392 | ok |
| silesia/sao | 1.000 | 1.148 | 1.17 | 1.247 | ok |
| silesia/x-ray | 1.001 | 1.152 | 1.22 | 1.259 | ok |
| silesia/xml | 0.937 | 1.859 | 1.11 | 1.394 | ok |
| squishy/armexe.elf | 0.998 | 1.259 | 1.07 | 1.050 | ok |
| squishy/engine.wasm | 1.001 | 1.196 | 1.08 | 1.026 | ok |
| squishy/markup.xml | 0.974 | 1.304 | 1.15 | 1.268 | ok |
| squishy/minjs.min.js | 0.994 | 1.316 | 1.11 | 1.140 | ok |
| squishy/photo.jpg | 1.000 | 1.149 | 1.19 | 1.232 | ok |
| squishy/symbols.dwarf | 0.999 | 1.283 | 1.03 | 1.064 | ok |
| squishy/winexe.exe | 0.999 | 1.344 | 1.12 | 1.190 | ok |

- archive ratio: 0.991
- encode wall (ours/7zz): 1.274
- decode wall (ours/best 7zz): 1.13
- x wall (ours/7zz): 1.20

