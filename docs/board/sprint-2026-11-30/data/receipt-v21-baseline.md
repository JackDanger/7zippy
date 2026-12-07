| member | bytes | ratio us/7zz | encode us/7zz | decode us/best-7zz |
|---|---:|---:|---:|---:|
| silesia/ooffice | 5.9 MB | 1.000 | 1.18 | 1.43 |
| silesia/reymont | 6.3 MB | 0.989 | 1.17 | 1.40 |
| silesia/sao | 6.9 MB | 1.000 | 1.12 | 1.46 |
| silesia/x-ray | 8.1 MB | 1.001 | 1.14 | 1.58 |
| silesia/xml | 5.1 MB | 0.937 | 1.81 | 1.26 |
| squishy/armexe.elf | 1.1 MB | 0.998 | 1.26 | 1.27 |
| squishy/engine.wasm | 847.9 kB | 1.001 | 1.20 | 1.25 |
| squishy/markup.xml | 7.6 MB | 0.974 | 1.26 | 1.39 |
| squishy/minjs.min.js | 3.4 MB | 0.994 | 1.27 | 1.35 |
| squishy/photo.jpg | 6.2 MB | 1.000 | 1.13 | 1.45 |
| squishy/symbols.dwarf | 1.0 MB | 0.998 | 1.28 | 1.29 |
| squishy/winexe.exe | 3.9 MB | 1.037 | 1.34 | 1.35 |

**Geomeans over 12 OK cells:**

- archive size (ours/7zz): 0.994
- encode wall (ours/7zz): 1.25
- decode wall (ours/best 7zz): 1.37

**x walls (extract-to-disk, both engines; `t` sits beside them in the main table; ADVERSARIAL_REVIEW F2).** Receipt note: `7zippy x` does not CRC-verify (src/cli.rs::cmd_extract — the only CLI CRC gate is cmd_test), `7zz x` does; `exact` is the untimed diff -r against a truth copy.

| member | x wall us/7zz | us exact / 7zz exact |
|---|---:|---|
| silesia/ooffice | 1.437 | ok / ok |
| silesia/reymont | 1.385 | ok / ok |
| silesia/sao | 1.481 | ok / ok |
| silesia/x-ray | 1.594 | ok / ok |
| silesia/xml | 1.197 | ok / ok |
| squishy/armexe.elf | 1.278 | ok / ok |
| squishy/engine.wasm | 1.224 | ok / ok |
| squishy/markup.xml | 1.473 | ok / ok |
| squishy/minjs.min.js | 1.359 | ok / ok |
| squishy/photo.jpg | 1.455 | ok / ok |
| squishy/symbols.dwarf | 1.203 | ok / ok |
| squishy/winexe.exe | 1.413 | ok / ok |

- x wall geomean (ours/7zz): 1.370

_env: commit fbfedd45e004, Neoverse-V1, 4 cores, aarch64, 7zz 7-Zip (z) 25.01 (arm64) : Copyright (c) 1999-2025 Igor Pavlov : 2025-08-03, dict 1m, levels [5], codecs lzma2 lzma ppmd bzip2 deflate deflate64 delta bcj_x86 aes_lzma2 chain_arm chain_bcj chain_delta, repeat 2, max_mb 9, large_mb 0, 2026-12-06T07:27:28+00:00_

**Thread-scaling (multi-file fan-out cell):**

| CPU count | encode 7zz (ms) | encode us (ms) | us/7zz |
|---:|---:|---:|---:|
| 1 | 8,790 | 10,428 | 1.19 |
| 2 | 3,480 | 5,340 | 1.53 |
| 3 | 3,329 | 3,571 | 1.07 |
| 4 | 1,926 | 2,805 | 1.46 |

- decode (max 4 CPUs): 7zz 154 ms vs us 252 ms (1.64x); bundle: 27.5 MB in, 11.9 MB 7zz archive

**Chain thread-scaling (`-m0=<filter> -m1=lzma2` two-coder fan-out, CENSUS_CHAIN_MULTI; ours rides #71's fragment queue via XZIPPY_PAR_THREADS, 7zz rides -mmt):**

**chain_arm:**

| CPU count | encode 7zz (ms) | encode us (ms) | us/7zz |
|---:|---:|---:|---:|
| 1 | 8,488 | 10,491 | 1.24 |
| 2 | 3,562 | 5,427 | 1.52 |
| 3 | 3,399 | 3,601 | 1.06 |
| 4 | 1,800 | 2,831 | 1.57 |

- decode (max 4 CPUs): 7zz 121 ms vs us 258 ms (2.14x); bundle: 27.5 MB in, 12.0 MB 7zz archive

**chain_bcj:**

| CPU count | encode 7zz (ms) | encode us (ms) | us/7zz |
|---:|---:|---:|---:|
| 1 | 8,435 | 10,398 | 1.23 |
| 2 | 3,626 | 5,368 | 1.48 |
| 3 | 3,379 | 3,629 | 1.07 |
| 4 | 1,758 | 2,891 | 1.64 |

- decode (max 4 CPUs): 7zz 125 ms vs us 258 ms (2.07x); bundle: 27.5 MB in, 11.6 MB 7zz archive


### Codec lanes (CENSUS_CODECS)

**lzma** (writer: both)

| member | ratio us/7zz | encode us/7zz | decode us/best-7zz | x us/7zz | x byte-exact |
|---|---:|---:|---:|---:|---|
| silesia/ooffice | 1.155 | 1.466 | 1.45 | 1.475 | ok |
| silesia/reymont | 1.297 | 0.542 | 1.52 | 1.607 | ok |
| silesia/sao | 1.091 | 2.253 | 1.45 | 1.477 | ok |
| silesia/x-ray | 1.113 | 1.823 | 1.38 | 1.428 | ok |
| silesia/xml | 1.129 | 0.680 | 1.25 | 1.399 | ok |
| squishy/armexe.elf | 1.152 | 1.718 | 1.32 | 1.311 | ok |
| squishy/engine.wasm | 1.134 | 1.182 | 1.22 | 1.193 | ok |
| squishy/markup.xml | 1.149 | 0.672 | 1.41 | 1.559 | ok |
| squishy/minjs.min.js | 1.186 | 0.911 | 1.37 | 1.393 | ok |
| squishy/photo.jpg | 1.010 | 3.732 | 1.38 | 1.418 | ok |
| squishy/symbols.dwarf | 1.199 | 1.115 | 1.32 | 1.223 | ok |
| squishy/winexe.exe | 1.233 | 1.539 | 1.38 | 1.500 | ok |

- archive ratio: 1.152
- encode wall (ours/7zz): 1.270
- decode wall (ours/best 7zz): 1.37
- x wall (ours/7zz): 1.41

**ppmd** (writer: both)

| member | ratio us/7zz | encode us/7zz | decode us/best-7zz | x us/7zz | x byte-exact |
|---|---:|---:|---:|---:|---|
| silesia/ooffice | 1.000 | 0.950 | 0.94 | 0.972 | ok |
| silesia/reymont | 1.000 | 1.056 | 1.04 | 0.983 | ok |
| silesia/sao | 1.000 | 0.939 | 0.91 | 0.920 | ok |
| silesia/x-ray | 1.000 | 0.931 | 0.98 | 0.938 | ok |
| silesia/xml | 1.000 | 1.067 | 1.01 | 1.033 | ok |
| squishy/armexe.elf | 1.000 | 0.959 | 0.95 | 0.925 | ok |
| squishy/engine.wasm | 1.000 | 0.979 | 1.00 | 0.962 | ok |
| squishy/markup.xml | 1.000 | 1.006 | 1.02 | 1.013 | ok |
| squishy/minjs.min.js | 1.000 | 1.019 | 1.00 | 1.011 | ok |
| squishy/photo.jpg | 1.000 | 0.938 | 0.94 | 0.915 | ok |
| squishy/symbols.dwarf | 1.000 | 0.954 | 0.94 | 0.927 | ok |
| squishy/winexe.exe | 1.037 | 1.034 | 1.01 | 0.991 | ok |

- archive ratio: 1.003
- encode wall (ours/7zz): 0.985
- decode wall (ours/best 7zz): 0.98
- x wall (ours/7zz): 0.97

**bzip2** (writer: both)

| member | ratio us/7zz | encode us/7zz | decode us/best-7zz | x us/7zz | x byte-exact |
|---|---:|---:|---:|---:|---|
| silesia/ooffice | 1.000 | 0.775 | 1.47 | 1.389 | ok |
| silesia/reymont | 1.000 | 0.649 | 1.23 | 1.223 | ok |
| silesia/sao | 1.000 | 1.005 | 1.41 | 1.444 | ok |
| silesia/x-ray | 1.000 | 0.917 | 1.33 | 1.247 | ok |
| silesia/xml | 1.000 | 0.735 | 1.09 | 1.022 | ok |
| squishy/armexe.elf | 1.000 | 0.783 | 0.97 | 0.936 | ok |
| squishy/engine.wasm | 1.000 | 0.797 | 0.90 | 0.851 | ok |
| squishy/markup.xml | 1.000 | 0.704 | 1.20 | 1.131 | ok |
| squishy/minjs.min.js | 0.998 | 0.699 | 1.25 | 1.242 | ok |
| squishy/photo.jpg | 1.000 | 1.135 | 1.65 | 1.518 | ok |
| squishy/symbols.dwarf | 0.998 | 0.665 | 0.95 | 0.943 | ok |
| squishy/winexe.exe | 1.035 | 0.689 | 1.28 | 1.427 | ok |

- archive ratio: 1.003
- encode wall (ours/7zz): 0.785
- decode wall (ours/best 7zz): 1.21
- x wall (ours/7zz): 1.18

**deflate** (writer: both)

| member | ratio us/7zz | encode us/7zz | decode us/best-7zz | x us/7zz | x byte-exact |
|---|---:|---:|---:|---:|---|
| silesia/ooffice | 1.019 | 0.285 | 0.55 | 0.720 | ok |
| silesia/reymont | 1.072 | 0.209 | 0.53 | 0.830 | ok |
| silesia/sao | 1.015 | 0.423 | 0.52 | 0.688 | ok |
| silesia/x-ray | 1.041 | 0.352 | 0.49 | 0.584 | ok |
| silesia/xml | 1.010 | 0.120 | 0.83 | 1.140 | ok |
| squishy/armexe.elf | 1.017 | 0.300 | 0.83 | 0.753 | ok |
| squishy/engine.wasm | 1.026 | 0.293 | 0.71 | 0.711 | ok |
| squishy/markup.xml | 1.019 | 0.155 | 0.53 | 0.780 | ok |
| squishy/minjs.min.js | 1.030 | 0.204 | 0.63 | 0.813 | ok |
| squishy/photo.jpg | 0.998 | 0.733 | 0.66 | 0.774 | ok |
| squishy/symbols.dwarf | 1.020 | 0.246 | 0.86 | 0.813 | ok |
| squishy/winexe.exe | 1.051 | 0.259 | 0.59 | 0.799 | ok |

- archive ratio: 1.026
- encode wall (ours/7zz): 0.268
- decode wall (ours/best 7zz): 0.63
- x wall (ours/7zz): 0.77

**deflate64** (writer: both)

| member | ratio us/7zz | encode us/7zz | decode us/best-7zz | x us/7zz | x byte-exact |
|---|---:|---:|---:|---:|---|
| silesia/ooffice | 1.054 | 0.329 | 0.68 | 0.869 | ok |
| silesia/reymont | 1.204 | 0.145 | 0.68 | 0.830 | ok |
| silesia/sao | 1.046 | 0.435 | 0.76 | 0.926 | ok |
| silesia/x-ray | 1.039 | 0.612 | 0.66 | 0.795 | ok |
| silesia/xml | 1.122 | 0.125 | 0.83 | 1.102 | ok |
| squishy/armexe.elf | 1.049 | 0.359 | 0.75 | 0.762 | ok |
| squishy/engine.wasm | 1.086 | 0.311 | 0.72 | 0.755 | ok |
| squishy/markup.xml | 1.092 | 0.167 | 0.65 | 0.879 | ok |
| squishy/minjs.min.js | 1.097 | 0.217 | 0.69 | 0.841 | ok |
| squishy/photo.jpg | 0.999 | 0.795 | 0.87 | 0.953 | ok |
| squishy/symbols.dwarf | 1.073 | 0.228 | 0.82 | 0.789 | ok |
| squishy/winexe.exe | 1.105 | 0.268 | 0.67 | 0.844 | ok |

- archive ratio: 1.079
- encode wall (ours/7zz): 0.287
- decode wall (ours/best 7zz): 0.73
- x wall (ours/7zz): 0.86

**delta** (writer: 7zz_only; decode-side only, ours rides 7zz's archive)

| member | ratio us/7zz | encode us/7zz | decode us/best-7zz | x us/7zz | x byte-exact |
|---|---:|---:|---:|---:|---|
| silesia/ooffice | - | - | 1.46 | 1.451 | ok |
| silesia/reymont | - | - | 1.38 | 1.408 | ok |
| silesia/sao | - | - | 1.46 | 1.455 | ok |
| silesia/x-ray | - | - | 1.45 | 1.465 | ok |
| silesia/xml | - | - | 1.39 | 1.415 | ok |
| squishy/armexe.elf | - | - | 1.32 | 1.280 | ok |
| squishy/engine.wasm | - | - | 1.32 | 1.285 | ok |
| squishy/markup.xml | - | - | 1.41 | 1.355 | ok |
| squishy/minjs.min.js | - | - | 1.40 | 1.403 | ok |
| squishy/photo.jpg | - | - | 1.68 | 1.428 | ok |
| squishy/symbols.dwarf | - | - | 1.26 | 1.225 | ok |
| squishy/winexe.exe | - | - | 1.43 | 1.395 | ok |

- decode wall (ours/best 7zz): 1.41
- x wall (ours/7zz): 1.38

**bcj_x86** (writer: 7zz_only; decode-side only, ours rides 7zz's archive)

| member | ratio us/7zz | encode us/7zz | decode us/best-7zz | x us/7zz | x byte-exact |
|---|---:|---:|---:|---:|---|
| silesia/ooffice | - | - | 1.41 | 1.486 | ok |
| silesia/reymont | - | - | 1.37 | 1.475 | ok |
| silesia/sao | - | - | 1.45 | 1.475 | ok |
| silesia/x-ray | - | - | 1.53 | 1.529 | ok |
| silesia/xml | - | - | 1.30 | 1.450 | ok |
| squishy/armexe.elf | - | - | 1.29 | 1.258 | ok |
| squishy/engine.wasm | - | - | 1.22 | 1.181 | ok |
| squishy/markup.xml | - | - | 1.37 | 1.450 | ok |
| squishy/minjs.min.js | - | - | 1.36 | 1.378 | ok |
| squishy/photo.jpg | - | - | 1.44 | 1.446 | ok |
| squishy/symbols.dwarf | - | - | 1.25 | 1.248 | ok |
| squishy/winexe.exe | - | - | 1.38 | 1.403 | ok |

- decode wall (ours/best 7zz): 1.36
- x wall (ours/7zz): 1.39

**aes_lzma2** (writer: both)

| member | ratio us/7zz | encode us/7zz | decode us/best-7zz | x us/7zz | x byte-exact |
|---|---:|---:|---:|---:|---|
| silesia/ooffice | 1.000 | 1.195 | 1.40 | 1.431 | ok |
| silesia/reymont | 0.989 | 1.214 | 1.36 | 1.438 | ok |
| silesia/sao | 1.000 | 1.169 | 1.46 | 1.454 | ok |
| silesia/x-ray | 1.001 | 1.179 | 1.56 | 1.566 | ok |
| silesia/xml | 0.937 | 1.813 | 1.21 | 1.355 | ok |
| squishy/armexe.elf | 0.998 | 1.322 | 1.25 | 1.226 | ok |
| squishy/engine.wasm | 1.001 | 1.263 | 1.21 | 1.209 | ok |
| squishy/markup.xml | 0.974 | 1.250 | 1.36 | 1.468 | ok |
| squishy/minjs.min.js | 0.994 | 1.289 | 1.31 | 1.261 | ok |
| squishy/photo.jpg | 1.000 | 1.149 | 1.47 | 1.467 | ok |
| squishy/symbols.dwarf | 0.998 | 1.319 | 1.20 | 1.170 | ok |
| squishy/winexe.exe | 1.037 | 1.349 | 1.33 | 1.347 | ok |

- archive ratio: 0.994
- encode wall (ours/7zz): 1.283
- decode wall (ours/best 7zz): 1.34
- x wall (ours/7zz): 1.36

**chain_arm** (writer: both)

| member | ratio us/7zz | encode us/7zz | decode us/best-7zz | x us/7zz | x byte-exact |
|---|---:|---:|---:|---:|---|
| silesia/ooffice | 1.000 | 1.178 | 1.43 | 1.547 | ok |
| silesia/reymont | 0.989 | 1.195 | 1.41 | 1.635 | ok |
| silesia/sao | 1.000 | 1.142 | 1.46 | 1.558 | ok |
| silesia/x-ray | 1.001 | 1.122 | 1.58 | 1.648 | ok |
| silesia/xml | 0.937 | 1.819 | 1.35 | 1.718 | ok |
| squishy/armexe.elf | 0.998 | 1.298 | 1.31 | 1.288 | ok |
| squishy/engine.wasm | 1.001 | 1.167 | 1.27 | 1.254 | ok |
| squishy/markup.xml | 0.974 | 1.270 | 1.44 | 1.649 | ok |
| squishy/minjs.min.js | 0.994 | 1.241 | 1.40 | 1.400 | ok |
| squishy/photo.jpg | 1.000 | 1.164 | 1.50 | 1.543 | ok |
| squishy/symbols.dwarf | 0.999 | 1.281 | 1.25 | 1.238 | ok |
| squishy/winexe.exe | 0.999 | 1.325 | 1.42 | 1.383 | ok |

- archive ratio: 0.991
- encode wall (ours/7zz): 1.256
- decode wall (ours/best 7zz): 1.40
- x wall (ours/7zz): 1.48

**chain_bcj** (writer: both)

| member | ratio us/7zz | encode us/7zz | decode us/best-7zz | x us/7zz | x byte-exact |
|---|---:|---:|---:|---:|---|
| silesia/ooffice | 1.000 | 1.217 | 1.42 | 1.462 | ok |
| silesia/reymont | 0.989 | 1.216 | 1.43 | 1.504 | ok |
| silesia/sao | 0.999 | 1.142 | 1.47 | 1.500 | ok |
| silesia/x-ray | 1.002 | 1.117 | 1.55 | 1.596 | ok |
| silesia/xml | 0.937 | 1.787 | 1.28 | 1.471 | ok |
| squishy/armexe.elf | 0.999 | 1.256 | 1.30 | 1.296 | ok |
| squishy/engine.wasm | 1.001 | 1.183 | 1.27 | 1.243 | ok |
| squishy/markup.xml | 0.974 | 1.262 | 1.37 | 1.462 | ok |
| squishy/minjs.min.js | 0.994 | 1.287 | 1.39 | 1.369 | ok |
| squishy/photo.jpg | 1.000 | 1.161 | 1.45 | 1.476 | ok |
| squishy/symbols.dwarf | 0.998 | 1.283 | 1.26 | 1.250 | ok |
| squishy/winexe.exe | 0.999 | 1.288 | 1.39 | 1.350 | ok |

- archive ratio: 0.991
- encode wall (ours/7zz): 1.258
- decode wall (ours/best 7zz): 1.38
- x wall (ours/7zz): 1.41

**chain_delta** (writer: both)

| member | ratio us/7zz | encode us/7zz | decode us/best-7zz | x us/7zz | x byte-exact |
|---|---:|---:|---:|---:|---|
| silesia/ooffice | 0.999 | 1.193 | 1.46 | 1.512 | ok |
| silesia/reymont | 0.998 | 1.190 | 1.42 | 1.496 | ok |
| silesia/sao | 1.000 | 1.147 | 1.47 | 1.522 | ok |
| silesia/x-ray | 1.000 | 1.125 | 1.53 | 1.614 | ok |
| silesia/xml | 0.969 | 1.909 | 1.39 | 1.606 | ok |
| squishy/armexe.elf | 0.999 | 1.273 | 1.31 | 1.315 | ok |
| squishy/engine.wasm | 0.999 | 1.223 | 1.29 | 1.278 | ok |
| squishy/markup.xml | 0.990 | 1.325 | 1.43 | 1.577 | ok |
| squishy/minjs.min.js | 0.997 | 1.291 | 1.42 | 1.304 | ok |
| squishy/photo.jpg | 1.000 | 1.148 | 1.58 | 1.704 | ok |
| squishy/symbols.dwarf | 1.000 | 1.258 | 1.32 | 1.259 | ok |
| squishy/winexe.exe | 0.998 | 1.341 | 1.43 | 1.392 | ok |

- archive ratio: 0.996
- encode wall (ours/7zz): 1.273
- decode wall (ours/best 7zz): 1.42
- x wall (ours/7zz): 1.46

