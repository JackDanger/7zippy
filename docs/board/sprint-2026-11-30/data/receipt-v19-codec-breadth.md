| member | bytes | ratio us/7zz | encode us/7zz | decode us/best-7zz |
|---|---:|---:|---:|---:|
| silesia/ooffice | 5.9 MB | 1.000 | 1.57 | 1.41 |
| silesia/reymont | 6.3 MB | 0.989 | 1.27 | 1.38 |
| silesia/sao | 6.9 MB | 1.000 | 1.27 | 1.47 |
| silesia/x-ray | 8.1 MB | 1.001 | 1.07 | 1.56 |
| silesia/xml | 5.1 MB | 0.937 | 1.88 | 1.27 |
| squishy/armexe.elf | 1.1 MB | 0.998 | 1.35 | 1.29 |
| squishy/engine.wasm | 847.9 kB | 1.001 | 1.28 | 1.26 |
| squishy/markup.xml | 7.6 MB | 0.974 | 1.36 | 1.36 |
| squishy/minjs.min.js | 3.4 MB | 0.994 | 1.30 | 1.35 |
| squishy/photo.jpg | 6.2 MB | 1.000 | 1.28 | 1.45 |
| squishy/symbols.dwarf | 1.0 MB | 0.998 | 1.33 | 1.24 |
| squishy/winexe.exe | 3.9 MB | 1.037 | 1.36 | 1.35 |

**Geomeans over 12 OK cells:**

- archive size (ours/7zz): 0.994
- encode wall (ours/7zz): 1.35
- decode wall (ours/best 7zz): 1.36

**x walls (extract-to-disk, both engines; `t` sits beside them in the main table; ADVERSARIAL_REVIEW F2).** Receipt note: `7zippy x` does not CRC-verify (src/cli.rs::cmd_extract — the only CLI CRC gate is cmd_test), `7zz x` does; `exact` is the untimed diff -r against a truth copy.

| member | x wall us/7zz | us exact / 7zz exact |
|---|---:|---|
| silesia/ooffice | 1.393 | ok / ok |
| silesia/reymont | 1.313 | ok / ok |
| silesia/sao | 1.430 | ok / ok |
| silesia/x-ray | 1.531 | ok / ok |
| silesia/xml | 1.233 | ok / ok |
| squishy/armexe.elf | 1.274 | ok / ok |
| squishy/engine.wasm | 1.210 | ok / ok |
| squishy/markup.xml | 1.328 | ok / ok |
| squishy/minjs.min.js | 1.293 | ok / ok |
| squishy/photo.jpg | 1.432 | ok / ok |
| squishy/symbols.dwarf | 1.217 | ok / ok |
| squishy/winexe.exe | 1.303 | ok / ok |

- x wall geomean (ours/7zz): 1.326

_env: commit 1ea94052629f, Neoverse-V1, 4 cores, aarch64, 7zz 7-Zip (z) 25.01 (arm64) : Copyright (c) 1999-2025 Igor Pavlov : 2025-08-03, dict 1m, levels [5], codecs lzma2 lzma ppmd bzip2 deflate deflate64 delta bcj_x86 aes_lzma2, repeat 2, max_mb 9, large_mb 0, 2026-12-04T09:51:09+00:00_

**Failures (3):**

- squishy/winexe.exe decode_aes_lzma2_us returned status=FAIL
- squishy/winexe.exe x_aes_lzma2_us returned status=FAIL
- squishy/winexe.exe cross-check cross_aes_lzma2_us_reads_7zz FAILED

### Codec lanes (CENSUS_CODECS)

**lzma** (writer: both)

| member | ratio us/7zz | encode us/7zz | decode us/best-7zz | x us/7zz | x byte-exact |
|---|---:|---:|---:|---:|---|
| silesia/ooffice | 1.155 | 1.814 | 1.46 | 1.452 | ok |
| silesia/reymont | 1.297 | 0.523 | 1.54 | 1.493 | ok |
| silesia/sao | 1.091 | 2.360 | 1.47 | 1.455 | ok |
| silesia/x-ray | 1.113 | 2.219 | 1.39 | 1.379 | ok |
| silesia/xml | 1.129 | 0.651 | 1.28 | 1.247 | ok |
| squishy/armexe.elf | 1.152 | 2.135 | 1.33 | 1.318 | ok |
| squishy/engine.wasm | 1.134 | 1.408 | 1.22 | 1.210 | ok |
| squishy/markup.xml | 1.149 | 0.719 | 1.44 | 1.395 | ok |
| squishy/minjs.min.js | 1.186 | 1.069 | 1.40 | 1.344 | ok |
| squishy/photo.jpg | 1.010 | 4.865 | 1.40 | 1.367 | ok |
| squishy/symbols.dwarf | 1.199 | 1.206 | 1.30 | 1.228 | ok |
| squishy/winexe.exe | 1.233 | 1.798 | 1.41 | 1.396 | ok |

- archive ratio: 1.152
- encode wall (ours/7zz): 1.439
- decode wall (ours/best 7zz): 1.38
- x wall (ours/7zz): 1.35

**ppmd** (writer: both)

| member | ratio us/7zz | encode us/7zz | decode us/best-7zz | x us/7zz | x byte-exact |
|---|---:|---:|---:|---:|---|
| silesia/ooffice | 1.000 | 0.947 | 0.94 | 0.944 | ok |
| silesia/reymont | 1.000 | 0.965 | 1.06 | 0.999 | ok |
| silesia/sao | 1.000 | 0.951 | 1.00 | 0.904 | ok |
| silesia/x-ray | 1.000 | 0.938 | 0.97 | 0.987 | ok |
| silesia/xml | 1.000 | 1.084 | 1.01 | 1.030 | ok |
| squishy/armexe.elf | 1.000 | 0.943 | 0.95 | 0.970 | ok |
| squishy/engine.wasm | 1.000 | 0.949 | 0.95 | 0.975 | ok |
| squishy/markup.xml | 1.000 | 1.025 | 0.97 | 0.928 | ok |
| squishy/minjs.min.js | 1.000 | 1.049 | 0.98 | 0.989 | ok |
| squishy/photo.jpg | 1.000 | 0.881 | 0.89 | 0.902 | ok |
| squishy/symbols.dwarf | 1.000 | 0.963 | 0.93 | 0.916 | ok |
| squishy/winexe.exe | 1.037 | 1.035 | 0.98 | 0.991 | ok |

- archive ratio: 1.003
- encode wall (ours/7zz): 0.976
- decode wall (ours/best 7zz): 0.97
- x wall (ours/7zz): 0.96

**bzip2** (writer: both)

| member | ratio us/7zz | encode us/7zz | decode us/best-7zz | x us/7zz | x byte-exact |
|---|---:|---:|---:|---:|---|
| silesia/ooffice | 1.000 | 0.803 | 2.31 | 2.224 | ok |
| silesia/reymont | 1.000 | 0.649 | 1.55 | 1.436 | ok |
| silesia/sao | 1.000 | 1.050 | 2.14 | 2.005 | ok |
| silesia/x-ray | 1.000 | 0.950 | 1.81 | 1.737 | ok |
| silesia/xml | 1.000 | 0.732 | 1.32 | 1.309 | ok |
| squishy/armexe.elf | 1.000 | 0.800 | 1.69 | 1.622 | ok |
| squishy/engine.wasm | 1.000 | 0.803 | 1.46 | 1.375 | ok |
| squishy/markup.xml | 1.000 | 0.726 | 1.50 | 1.540 | ok |
| squishy/minjs.min.js | 0.998 | 0.710 | 1.79 | 1.733 | ok |
| squishy/photo.jpg | 1.000 | 1.191 | 2.29 | 2.267 | ok |
| squishy/symbols.dwarf | 0.998 | 0.679 | 1.60 | 1.515 | ok |
| squishy/winexe.exe | 1.035 | 0.697 | 2.09 | 2.108 | ok |

- archive ratio: 1.003
- encode wall (ours/7zz): 0.802
- decode wall (ours/best 7zz): 1.77
- x wall (ours/7zz): 1.71

**deflate** (writer: both)

| member | ratio us/7zz | encode us/7zz | decode us/best-7zz | x us/7zz | x byte-exact |
|---|---:|---:|---:|---:|---|
| silesia/ooffice | 1.021 | 0.227 | 0.41 | 0.445 | ok |
| silesia/reymont | 1.100 | 0.127 | 0.46 | 0.495 | ok |
| silesia/sao | 1.017 | 0.340 | 0.45 | 0.467 | ok |
| silesia/x-ray | 1.041 | 0.286 | 0.41 | 0.447 | ok |
| silesia/xml | 1.026 | 0.094 | 0.71 | 0.717 | ok |
| squishy/armexe.elf | 1.018 | 0.243 | 0.58 | 0.552 | ok |
| squishy/engine.wasm | 1.028 | 0.234 | 0.57 | 0.586 | ok |
| squishy/markup.xml | 1.026 | 0.119 | 0.44 | 0.494 | ok |
| squishy/minjs.min.js | 1.035 | 0.162 | 0.48 | 0.509 | ok |
| squishy/photo.jpg | 0.998 | 0.546 | 0.60 | 0.629 | ok |
| squishy/symbols.dwarf | 1.024 | 0.175 | 0.63 | 0.616 | ok |
| squishy/winexe.exe | 1.055 | 0.190 | 0.44 | 0.459 | ok |

- archive ratio: 1.032
- encode wall (ours/7zz): 0.204
- decode wall (ours/best 7zz): 0.51
- x wall (ours/7zz): 0.53

**deflate64** (writer: both)

| member | ratio us/7zz | encode us/7zz | decode us/best-7zz | x us/7zz | x byte-exact |
|---|---:|---:|---:|---:|---|
| silesia/ooffice | 1.054 | 0.633 | 1.61 | 1.569 | ok |
| silesia/reymont | 1.204 | 0.271 | 1.78 | 1.672 | ok |
| silesia/sao | 1.046 | 0.941 | 1.92 | 1.883 | ok |
| silesia/x-ray | 1.039 | 1.018 | 1.45 | 1.421 | ok |
| silesia/xml | 1.122 | 0.215 | 2.03 | 1.818 | ok |
| squishy/armexe.elf | 1.049 | 0.664 | 1.40 | 1.383 | ok |
| squishy/engine.wasm | 1.086 | 0.555 | 1.31 | 1.226 | ok |
| squishy/markup.xml | 1.092 | 0.300 | 1.70 | 1.623 | ok |
| squishy/minjs.min.js | 1.097 | 0.371 | 1.52 | 1.488 | ok |
| squishy/photo.jpg | 0.999 | 2.011 | 1.97 | 1.906 | ok |
| squishy/symbols.dwarf | 1.073 | 0.412 | 1.37 | 1.285 | ok |
| squishy/winexe.exe | 1.105 | 0.521 | 1.55 | 1.486 | ok |

- archive ratio: 1.079
- encode wall (ours/7zz): 0.541
- decode wall (ours/best 7zz): 1.62
- x wall (ours/7zz): 1.55

**delta** (writer: 7zz_only; decode-side only, ours rides 7zz's archive)

| member | ratio us/7zz | encode us/7zz | decode us/best-7zz | x us/7zz | x byte-exact |
|---|---:|---:|---:|---:|---|
| silesia/ooffice | - | - | 1.53 | 1.453 | ok |
| silesia/reymont | - | - | 1.58 | 1.481 | ok |
| silesia/sao | - | - | 1.52 | 1.464 | ok |
| silesia/x-ray | - | - | 1.54 | 1.540 | ok |
| silesia/xml | - | - | 1.62 | 1.457 | ok |
| squishy/armexe.elf | - | - | 1.38 | 1.348 | ok |
| squishy/engine.wasm | - | - | 1.35 | 1.322 | ok |
| squishy/markup.xml | - | - | 1.51 | 1.467 | ok |
| squishy/minjs.min.js | - | - | 1.52 | 1.443 | ok |
| squishy/photo.jpg | - | - | 2.52 | 1.568 | ok |
| squishy/symbols.dwarf | - | - | 1.37 | 1.330 | ok |
| squishy/winexe.exe | - | - | 1.52 | 1.454 | ok |

- decode wall (ours/best 7zz): 1.56
- x wall (ours/7zz): 1.44

**bcj_x86** (writer: 7zz_only; decode-side only, ours rides 7zz's archive)

| member | ratio us/7zz | encode us/7zz | decode us/best-7zz | x us/7zz | x byte-exact |
|---|---:|---:|---:|---:|---|
| silesia/ooffice | - | - | 1.48 | 1.452 | ok |
| silesia/reymont | - | - | 1.53 | 1.483 | ok |
| silesia/sao | - | - | 1.49 | 1.474 | ok |
| silesia/x-ray | - | - | 1.60 | 1.561 | ok |
| silesia/xml | - | - | 1.50 | 1.454 | ok |
| squishy/armexe.elf | - | - | 1.34 | 1.327 | ok |
| squishy/engine.wasm | - | - | 1.30 | 1.267 | ok |
| squishy/markup.xml | - | - | 1.53 | 1.401 | ok |
| squishy/minjs.min.js | - | - | 1.44 | 1.415 | ok |
| squishy/photo.jpg | - | - | 1.49 | 1.449 | ok |
| squishy/symbols.dwarf | - | - | 1.32 | 1.265 | ok |
| squishy/winexe.exe | - | - | 1.46 | 1.434 | ok |

- decode wall (ours/best 7zz): 1.45
- x wall (ours/7zz): 1.41

**aes_lzma2** (writer: 7zz_only; decode-side only, ours rides 7zz's archive)

| member | ratio us/7zz | encode us/7zz | decode us/best-7zz | x us/7zz | x byte-exact |
|---|---:|---:|---:|---:|---|
| silesia/ooffice | - | - | 1.91 | 1.852 | ok |
| silesia/reymont | - | - | 2.09 | 2.010 | ok |
| silesia/sao | - | - | 1.89 | 1.834 | ok |
| silesia/x-ray | - | - | 1.89 | 1.857 | ok |
| silesia/xml | - | - | 2.34 | 2.215 | ok |
| squishy/armexe.elf | - | - | 2.39 | 2.324 | ok |
| squishy/engine.wasm | - | - | 2.49 | 2.463 | ok |
| squishy/markup.xml | - | - | 2.05 | 1.962 | ok |
| squishy/minjs.min.js | - | - | 2.17 | 2.059 | ok |
| squishy/photo.jpg | - | - | 1.88 | 1.830 | ok |
| squishy/symbols.dwarf | - | - | 2.52 | 2.449 | ok |
| squishy/winexe.exe | - | - | 0.07 | nan | FAIL |

- decode wall (ours/best 7zz): 1.61
- x wall (ours/7zz): 2.06

