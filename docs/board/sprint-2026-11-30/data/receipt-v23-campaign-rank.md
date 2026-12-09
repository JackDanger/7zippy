| member | bytes | ratio us/7zz | encode us/7zz | decode us/best-7zz |
|---|---:|---:|---:|---:|
| silesia/ooffice | 5.9 MB | 1.000 | 1.18 | 1.14 |
| silesia/reymont | 6.3 MB | 0.989 | 1.20 | 1.08 |
| silesia/sao | 6.9 MB | 1.000 | 1.15 | 1.15 |
| silesia/x-ray | 8.1 MB | 1.001 | 1.14 | 1.20 |
| silesia/xml | 5.1 MB | 0.937 | 1.83 | 1.00 |
| squishy/armexe.elf | 1.1 MB | 0.998 | 1.28 | 1.05 |
| squishy/engine.wasm | 847.9 kB | 1.001 | 1.21 | 1.02 |
| squishy/markup.xml | 7.6 MB | 0.974 | 1.28 | 1.09 |
| squishy/minjs.min.js | 3.4 MB | 0.994 | 1.29 | 1.08 |
| squishy/photo.jpg | 6.2 MB | 1.000 | 1.12 | 1.14 |
| squishy/symbols.dwarf | 1.0 MB | 0.998 | 1.21 | 1.01 |
| squishy/winexe.exe | 3.9 MB | 1.037 | 1.35 | 1.09 |

**Geomeans over 12 OK cells:**

- archive size (ours/7zz): 0.994
- encode wall (ours/7zz): 1.26
- decode wall (ours/best 7zz): 1.09

**x walls (extract-to-disk, both engines; `t` sits beside them in the main table; ADVERSARIAL_REVIEW F2).** Receipt note: `7zippy x` does not CRC-verify (src/cli.rs::cmd_extract — the only CLI CRC gate is cmd_test), `7zz x` does; `exact` is the untimed diff -r against a truth copy.

| member | x wall us/7zz | us exact / 7zz exact |
|---|---:|---|
| silesia/ooffice | 1.200 | ok / ok |
| silesia/reymont | 1.266 | ok / ok |
| silesia/sao | 1.158 | ok / ok |
| silesia/x-ray | 1.245 | ok / ok |
| silesia/xml | 1.009 | ok / ok |
| squishy/armexe.elf | 1.045 | ok / ok |
| squishy/engine.wasm | 1.006 | ok / ok |
| squishy/markup.xml | 1.124 | ok / ok |
| squishy/minjs.min.js | 1.042 | ok / ok |
| squishy/photo.jpg | 1.164 | ok / ok |
| squishy/symbols.dwarf | 1.012 | ok / ok |
| squishy/winexe.exe | 1.078 | ok / ok |

- x wall geomean (ours/7zz): 1.109

_env: commit 2e2984adc1ba, Neoverse-V1, 4 cores, aarch64, 7zz 7-Zip (z) 25.01 (arm64) : Copyright (c) 1999-2025 Igor Pavlov : 2025-08-03, dict 1m, levels [5], codecs lzma2 lzma ppmd bzip2 deflate deflate64 delta bcj_x86 aes_lzma2 chain_arm chain_bcj chain_delta, repeat 2, max_mb 9, large_mb 0, 2026-12-07T09:02:39+00:00_

**Thread-scaling (multi-file fan-out cell):**

| CPU count | encode 7zz (ms) | encode us (ms) | us/7zz |
|---:|---:|---:|---:|
| 1 | 8,414 | 10,258 | 1.22 |
| 2 | 3,405 | 5,345 | 1.57 |
| 3 | 3,275 | 3,548 | 1.08 |
| 4 | 1,939 | 2,940 | 1.52 |

- decode (max 4 CPUs): 7zz 154 ms vs us 202 ms (1.31x); bundle: 27.5 MB in, 11.9 MB 7zz archive

**Chain thread-scaling (`-m0=<filter> -m1=lzma2` two-coder fan-out, CENSUS_CHAIN_MULTI; ours rides #71's fragment queue via XZIPPY_PAR_THREADS, 7zz rides -mmt):**

**chain_arm:**

| CPU count | encode 7zz (ms) | encode us (ms) | us/7zz |
|---:|---:|---:|---:|
| 1 | 8,484 | 10,331 | 1.22 |
| 2 | 3,489 | 5,382 | 1.54 |
| 3 | 3,379 | 3,589 | 1.06 |
| 4 | 1,730 | 3,033 | 1.75 |

- decode (max 4 CPUs): 7zz 123 ms vs us 216 ms (1.76x); bundle: 27.5 MB in, 12.0 MB 7zz archive

**chain_bcj:**

| CPU count | encode 7zz (ms) | encode us (ms) | us/7zz |
|---:|---:|---:|---:|
| 1 | 8,370 | 10,106 | 1.21 |
| 2 | 3,530 | 5,353 | 1.52 |
| 3 | 3,398 | 3,702 | 1.09 |
| 4 | 1,832 | 2,954 | 1.61 |

- decode (max 4 CPUs): 7zz 123 ms vs us 210 ms (1.71x); bundle: 27.5 MB in, 11.6 MB 7zz archive


### Codec lanes (CENSUS_CODECS)

**lzma** (writer: both)

| member | ratio us/7zz | encode us/7zz | decode us/best-7zz | x us/7zz | x byte-exact |
|---|---:|---:|---:|---:|---|
| silesia/ooffice | 1.063 | 0.666 | 1.24 | 1.267 | ok |
| silesia/reymont | 1.213 | 0.396 | 1.41 | 1.531 | ok |
| silesia/sao | 1.089 | 0.964 | 1.27 | 1.297 | ok |
| silesia/x-ray | 1.087 | 0.887 | 1.16 | 1.187 | ok |
| silesia/xml | 1.058 | 0.318 | 1.15 | 1.263 | ok |
| squishy/armexe.elf | 1.063 | 0.549 | 1.15 | 1.113 | ok |
| squishy/engine.wasm | 1.076 | 0.584 | 1.09 | 1.100 | ok |
| squishy/markup.xml | 1.094 | 0.592 | 1.30 | 1.401 | ok |
| squishy/minjs.min.js | 1.086 | 0.513 | 1.20 | 1.270 | ok |
| squishy/photo.jpg | 1.002 | 1.172 | 1.18 | 1.194 | ok |
| squishy/symbols.dwarf | 1.078 | 0.343 | 1.12 | 1.112 | ok |
| squishy/winexe.exe | 1.109 | 0.563 | 1.19 | 1.268 | ok |

- archive ratio: 1.084
- encode wall (ours/7zz): 0.584
- decode wall (ours/best 7zz): 1.20
- x wall (ours/7zz): 1.24

**ppmd** (writer: both)

| member | ratio us/7zz | encode us/7zz | decode us/best-7zz | x us/7zz | x byte-exact |
|---|---:|---:|---:|---:|---|
| silesia/ooffice | 1.000 | 0.969 | 0.94 | 0.968 | ok |
| silesia/reymont | 1.000 | 1.114 | 1.03 | 0.976 | ok |
| silesia/sao | 1.000 | 0.960 | 0.95 | 0.921 | ok |
| silesia/x-ray | 1.000 | 0.954 | 0.95 | 0.952 | ok |
| silesia/xml | 1.000 | 1.068 | 1.03 | 1.024 | ok |
| squishy/armexe.elf | 1.000 | 0.942 | 0.96 | 0.934 | ok |
| squishy/engine.wasm | 1.000 | 0.991 | 0.98 | 0.929 | ok |
| squishy/markup.xml | 1.000 | 1.017 | 1.06 | 0.998 | ok |
| squishy/minjs.min.js | 1.000 | 1.053 | 1.02 | 0.982 | ok |
| squishy/photo.jpg | 1.000 | 0.972 | 0.92 | 0.903 | ok |
| squishy/symbols.dwarf | 1.000 | 0.957 | 0.94 | 0.926 | ok |
| squishy/winexe.exe | 1.037 | 1.016 | 0.99 | 0.998 | ok |

- archive ratio: 1.003
- encode wall (ours/7zz): 1.000
- decode wall (ours/best 7zz): 0.98
- x wall (ours/7zz): 0.96

**bzip2** (writer: both)

| member | ratio us/7zz | encode us/7zz | decode us/best-7zz | x us/7zz | x byte-exact |
|---|---:|---:|---:|---:|---|
| silesia/ooffice | 1.000 | 0.778 | 1.37 | 1.367 | ok |
| silesia/reymont | 1.000 | 0.653 | 1.11 | 1.191 | ok |
| silesia/sao | 1.000 | 1.008 | 1.53 | 1.413 | ok |
| silesia/x-ray | 1.000 | 0.926 | 1.29 | 1.360 | ok |
| silesia/xml | 1.000 | 0.730 | 1.09 | 1.069 | ok |
| squishy/armexe.elf | 1.000 | 0.785 | 0.96 | 1.013 | ok |
| squishy/engine.wasm | 1.000 | 0.798 | 0.89 | 0.878 | ok |
| squishy/markup.xml | 1.000 | 0.722 | 1.30 | 1.199 | ok |
| squishy/minjs.min.js | 0.998 | 0.704 | 1.17 | 1.189 | ok |
| squishy/photo.jpg | 1.000 | 1.130 | 1.57 | 1.500 | ok |
| squishy/symbols.dwarf | 0.998 | 0.675 | 0.96 | 0.914 | ok |
| squishy/winexe.exe | 1.035 | 0.687 | 1.32 | 1.334 | ok |

- archive ratio: 1.003
- encode wall (ours/7zz): 0.789
- decode wall (ours/best 7zz): 1.20
- x wall (ours/7zz): 1.19

**deflate** (writer: both)

| member | ratio us/7zz | encode us/7zz | decode us/best-7zz | x us/7zz | x byte-exact |
|---|---:|---:|---:|---:|---|
| silesia/ooffice | 1.019 | 0.288 | 0.54 | 0.642 | ok |
| silesia/reymont | 1.072 | 0.210 | 0.54 | 0.703 | ok |
| silesia/sao | 1.015 | 0.417 | 0.52 | 0.670 | ok |
| silesia/x-ray | 1.041 | 0.348 | 0.48 | 0.582 | ok |
| silesia/xml | 1.010 | 0.121 | 0.85 | 1.117 | ok |
| squishy/armexe.elf | 1.017 | 0.298 | 0.74 | 0.715 | ok |
| squishy/engine.wasm | 1.026 | 0.295 | 0.71 | 0.724 | ok |
| squishy/markup.xml | 1.019 | 0.156 | 0.53 | 0.776 | ok |
| squishy/minjs.min.js | 1.030 | 0.204 | 0.64 | 0.823 | ok |
| squishy/photo.jpg | 0.998 | 0.715 | 0.66 | 0.830 | ok |
| squishy/symbols.dwarf | 1.020 | 0.251 | 0.79 | 0.792 | ok |
| squishy/winexe.exe | 1.051 | 0.260 | 0.62 | 0.701 | ok |

- archive ratio: 1.026
- encode wall (ours/7zz): 0.268
- decode wall (ours/best 7zz): 0.62
- x wall (ours/7zz): 0.75

**deflate64** (writer: both)

| member | ratio us/7zz | encode us/7zz | decode us/best-7zz | x us/7zz | x byte-exact |
|---|---:|---:|---:|---:|---|
| silesia/ooffice | 1.054 | 0.332 | 0.68 | 0.815 | ok |
| silesia/reymont | 1.204 | 0.149 | 0.70 | 0.937 | ok |
| silesia/sao | 1.046 | 0.444 | 0.76 | 0.819 | ok |
| silesia/x-ray | 1.039 | 0.612 | 0.65 | 0.791 | ok |
| silesia/xml | 1.122 | 0.125 | 0.82 | 1.086 | ok |
| squishy/armexe.elf | 1.049 | 0.354 | 0.72 | 0.739 | ok |
| squishy/engine.wasm | 1.086 | 0.330 | 0.75 | 0.675 | ok |
| squishy/markup.xml | 1.092 | 0.171 | 0.64 | 0.867 | ok |
| squishy/minjs.min.js | 1.097 | 0.218 | 0.67 | 0.817 | ok |
| squishy/photo.jpg | 0.999 | 0.782 | 0.86 | 0.999 | ok |
| squishy/symbols.dwarf | 1.073 | 0.227 | 0.81 | 0.805 | ok |
| squishy/winexe.exe | 1.105 | 0.266 | 0.72 | 0.696 | ok |

- archive ratio: 1.079
- encode wall (ours/7zz): 0.289
- decode wall (ours/best 7zz): 0.73
- x wall (ours/7zz): 0.83

**delta** (writer: 7zz_only; decode-side only, ours rides 7zz's archive)

| member | ratio us/7zz | encode us/7zz | decode us/best-7zz | x us/7zz | x byte-exact |
|---|---:|---:|---:|---:|---|
| silesia/ooffice | - | - | 1.15 | 1.163 | ok |
| silesia/reymont | - | - | 1.12 | 1.153 | ok |
| silesia/sao | - | - | 1.15 | 1.144 | ok |
| silesia/x-ray | - | - | 1.16 | 1.151 | ok |
| silesia/xml | - | - | 1.12 | 1.130 | ok |
| squishy/armexe.elf | - | - | 1.08 | 1.067 | ok |
| squishy/engine.wasm | - | - | 1.08 | 1.066 | ok |
| squishy/markup.xml | - | - | 1.11 | 1.161 | ok |
| squishy/minjs.min.js | - | - | 1.12 | 1.110 | ok |
| squishy/photo.jpg | - | - | 1.34 | 1.343 | ok |
| squishy/symbols.dwarf | - | - | 1.10 | 1.013 | ok |
| squishy/winexe.exe | - | - | 1.14 | 1.131 | ok |

- decode wall (ours/best 7zz): 1.14
- x wall (ours/7zz): 1.13

**bcj_x86** (writer: 7zz_only; decode-side only, ours rides 7zz's archive)

| member | ratio us/7zz | encode us/7zz | decode us/best-7zz | x us/7zz | x byte-exact |
|---|---:|---:|---:|---:|---|
| silesia/ooffice | - | - | 1.13 | 1.217 | ok |
| silesia/reymont | - | - | 1.06 | 1.254 | ok |
| silesia/sao | - | - | 1.14 | 1.172 | ok |
| silesia/x-ray | - | - | 1.18 | 1.172 | ok |
| silesia/xml | - | - | 1.02 | 1.213 | ok |
| squishy/armexe.elf | - | - | 1.07 | 1.053 | ok |
| squishy/engine.wasm | - | - | 1.02 | 1.030 | ok |
| squishy/markup.xml | - | - | 1.06 | 1.200 | ok |
| squishy/minjs.min.js | - | - | 1.07 | 1.131 | ok |
| squishy/photo.jpg | - | - | 1.14 | 1.168 | ok |
| squishy/symbols.dwarf | - | - | 1.01 | 0.999 | ok |
| squishy/winexe.exe | - | - | 1.12 | 1.095 | ok |

- decode wall (ours/best 7zz): 1.08
- x wall (ours/7zz): 1.14

**aes_lzma2** (writer: both)

| member | ratio us/7zz | encode us/7zz | decode us/best-7zz | x us/7zz | x byte-exact |
|---|---:|---:|---:|---:|---|
| silesia/ooffice | 1.000 | 1.159 | 1.16 | 1.201 | ok |
| silesia/reymont | 0.989 | 1.215 | 1.14 | 1.190 | ok |
| silesia/sao | 1.000 | 1.160 | 1.21 | 1.214 | ok |
| silesia/x-ray | 1.001 | 1.142 | 1.22 | 1.222 | ok |
| silesia/xml | 0.937 | 1.852 | 1.07 | 1.165 | ok |
| squishy/armexe.elf | 0.998 | 1.322 | 1.08 | 1.080 | ok |
| squishy/engine.wasm | 1.001 | 1.259 | 1.07 | 1.074 | ok |
| squishy/markup.xml | 0.974 | 1.289 | 1.13 | 1.202 | ok |
| squishy/minjs.min.js | 0.994 | 1.302 | 1.10 | 1.114 | ok |
| squishy/photo.jpg | 1.000 | 1.151 | 1.18 | 0.998 | ok |
| squishy/symbols.dwarf | 0.998 | 1.318 | 1.09 | 1.057 | ok |
| squishy/winexe.exe | 1.037 | 1.352 | 1.13 | 1.125 | ok |

- archive ratio: 0.994
- encode wall (ours/7zz): 1.282
- decode wall (ours/best 7zz): 1.13
- x wall (ours/7zz): 1.13

**chain_arm** (writer: both)

| member | ratio us/7zz | encode us/7zz | decode us/best-7zz | x us/7zz | x byte-exact |
|---|---:|---:|---:|---:|---|
| silesia/ooffice | 1.000 | 1.196 | 1.17 | 1.279 | ok |
| silesia/reymont | 0.989 | 1.202 | 1.17 | 1.269 | ok |
| silesia/sao | 1.000 | 1.151 | 1.18 | 1.251 | ok |
| silesia/x-ray | 1.001 | 1.160 | 1.23 | 1.291 | ok |
| silesia/xml | 0.937 | 1.827 | 1.11 | 1.276 | ok |
| squishy/armexe.elf | 0.998 | 1.272 | 1.06 | 1.054 | ok |
| squishy/engine.wasm | 1.001 | 1.197 | 1.04 | 1.034 | ok |
| squishy/markup.xml | 0.974 | 1.243 | 1.15 | 1.373 | ok |
| squishy/minjs.min.js | 0.994 | 1.269 | 1.12 | 1.096 | ok |
| squishy/photo.jpg | 1.000 | 1.145 | 1.19 | 1.242 | ok |
| squishy/symbols.dwarf | 0.999 | 1.278 | 1.03 | 1.050 | ok |
| squishy/winexe.exe | 0.999 | 1.318 | 1.16 | 1.189 | ok |

- archive ratio: 0.991
- encode wall (ours/7zz): 1.261
- decode wall (ours/best 7zz): 1.13
- x wall (ours/7zz): 1.20

**chain_bcj** (writer: both)

| member | ratio us/7zz | encode us/7zz | decode us/best-7zz | x us/7zz | x byte-exact |
|---|---:|---:|---:|---:|---|
| silesia/ooffice | 1.000 | 1.223 | 1.13 | 1.233 | ok |
| silesia/reymont | 0.989 | 1.210 | 1.11 | 1.185 | ok |
| silesia/sao | 0.999 | 1.168 | 1.17 | 1.214 | ok |
| silesia/x-ray | 1.002 | 1.128 | 1.20 | 1.024 | ok |
| silesia/xml | 0.937 | 1.844 | 1.06 | 1.240 | ok |
| squishy/armexe.elf | 0.999 | 1.250 | 1.06 | 1.051 | ok |
| squishy/engine.wasm | 1.001 | 1.192 | 1.00 | 1.006 | ok |
| squishy/markup.xml | 0.974 | 1.274 | 1.10 | 1.225 | ok |
| squishy/minjs.min.js | 0.994 | 1.289 | 1.09 | 1.075 | ok |
| squishy/photo.jpg | 1.000 | 1.165 | 1.16 | 1.178 | ok |
| squishy/symbols.dwarf | 0.998 | 1.283 | 1.02 | 1.031 | ok |
| squishy/winexe.exe | 0.999 | 1.306 | 1.12 | 1.161 | ok |

- archive ratio: 0.991
- encode wall (ours/7zz): 1.267
- decode wall (ours/best 7zz): 1.10
- x wall (ours/7zz): 1.13

**chain_delta** (writer: both)

| member | ratio us/7zz | encode us/7zz | decode us/best-7zz | x us/7zz | x byte-exact |
|---|---:|---:|---:|---:|---|
| silesia/ooffice | 0.999 | 1.178 | 1.17 | 1.265 | ok |
| silesia/reymont | 0.998 | 1.196 | 1.16 | 1.225 | ok |
| silesia/sao | 1.000 | 1.160 | 1.17 | 1.220 | ok |
| silesia/x-ray | 1.000 | 1.163 | 1.19 | 1.276 | ok |
| silesia/xml | 0.969 | 1.911 | 1.14 | 1.370 | ok |
| squishy/armexe.elf | 0.999 | 1.268 | 1.09 | 1.065 | ok |
| squishy/engine.wasm | 0.999 | 1.245 | 1.08 | 1.056 | ok |
| squishy/markup.xml | 0.990 | 1.323 | 1.19 | 1.283 | ok |
| squishy/minjs.min.js | 0.997 | 1.280 | 1.16 | 1.140 | ok |
| squishy/photo.jpg | 1.000 | 1.168 | 1.56 | 1.744 | ok |
| squishy/symbols.dwarf | 1.000 | 1.246 | 1.37 | 2.019 | ok |
| squishy/winexe.exe | 0.998 | 1.340 | 1.16 | 1.115 | ok |

- archive ratio: 0.996
- encode wall (ours/7zz): 1.278
- decode wall (ours/best 7zz): 1.20
- x wall (ours/7zz): 1.29


---

## The standing-rule table (the owner's rule: no lane less performant than any other)

Decode geomeans ours/best-7zz (12 members each, median-of-2):

| lane | v21 | v23 | campaign chain (merges) | named next lever(s) |
|---|---:|---:|---|---|
| deflate | 0.632 | 0.625 | — (gzippy 1.0.2 table-driven decode) | — |
| deflate64 | 0.729 | 0.727 | gzippy#490 + 1.0.2 release | — |
| ppmd | 0.979 | 0.979 | wrapper-speed parity | — |
| lzma2 | 1.370 | **1.085** | lazippy#19 walks + xzippy#17 adoption + xzippy#18 output-backed window | output-window in the streamed API; container-chunked bundle decode |
| bcj_x86 | 1.360 | **1.082** | jumpzippy#1 native transform + xzippy#18 windows | the runwide table in 7zz's Bra86 (measured-marginal) |
| aes_lzma2 | 1.338 | 1.129 | aeszippy#3 (hw crypto) + the window adoption | hardware-AES end-to-end (lockzippy stream API) |
| bzip2 | 1.208 | 1.196 | bzippy2#2 native decoder | hugepage walker (the arch's THP setting) |
| chain_bcj | 1.379 | 1.101 | all of the above through the chain path | same as lzma2 |
| chain_arm | 1.399 | 1.132 | same | same |
| delta | 1.411 | 1.138 | deltazippy NEON prefix scan (patches; repo archived) | the same LZMA2 leg as every band row |
| chain_delta | 1.420 | 1.198 | same | same |
| lzma | 1.369 | 1.203 | lazippy#19/#21 walks + direct-output | receipt #10's named redesign after the parser rewrite |
| threadscal decode (bundle, 4 CPU) | 1.64–2.14 | 1.76/1.71 (chains) | folder-parallel batch decode | container-chunked in-folder decode (7zz splits chunk ranges at dict resets) |
| threadscal bundle lzma2 | 1.638 | 1.315 | the walks cascade here | same |

Encode walls ours/7zz (serial single-thread): lzma **0.584** (the greedy lazy + dict-scaled hash, lazippy#20), deflate 0.268, deflate64 0.289, bzip2 0.789. Thread-scaled bundle encode at 4 CPU is 1.06–1.75× of 7zz's thread-MATCHED walls (0.349–0.36 in the earlier draft of this table used 7zz's own 1-CPU wall as the denominator — an error caught by adversarial round 6, F54; the thread-matched tables at the top of this receipt carry the honest comparison). Production wrapper rows still 1.26–1.41× (lzma2 serial 1.27, chains 1.26–1.28, aes 1.28): the both-axes flip is blocked at lzippy's parser (2× C cycles per pricing event — priced sizes 0.983× but 1.45× wall); the parser rewrite is designed in `lazippy study/encode-priced-wall.md` (fused per-position pass, flat length-price tables, adaptive nice) and BT4 tiers are byte-identical (#22). `XZIPPY_ENC_BACKEND` ships the selector, `priced:0` knob form included.
Archive sizes ours/7zz: lzma2 0.994 (F62 erratum 2026-12-09: the merged row printed 0.987; the file's own encode-pair geomean reads 0.9941), chains 0.991–0.996, aes 0.994, bzip2 1.003, ppmd 1.003, lzma 1.084 (the lazy-greedy production route; the priced route's 0.983 exists behind the `priced:0` knob for the size row), deflate 1.026, deflate64 1.079 (the gzippy family lines, recorded).
