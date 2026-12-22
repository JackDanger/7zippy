<!-- Banked verbatim from /tmp/rb51/round50-rebreak.md (the re-break run at
     31447d6 on merged 98a7d16; the sonnet's own probe 9/9 digest
     1d01f50a4d12eb17). The round-50 astral law holds across 14 crafts and
     roads 1-6; its R51-B1 = the r48 attrs law's zero-permission-bits face
     (the normal x/e path treats a stored mode 0 as absence and creates
     0666&~umask where 7zz lands 000 at umask 002/022/077; our own -f path
     applies it correctly — the two ours routes disagree) — round-51's
     round; craft=/tmp/rb51/s/r51b1.sh, fixture sha
     b5ce25851c1e5a7812cfb0d96b2305053437663999553e86f39760804af9c646. -->
# Round-50 re-break: BROKEN (R51-B1 stored-mode-zero); the R50-B1 astral claim SURVIVES
HEAD 31447d6 (= 98a7d16 + docs/study only). ours binary_sha256 dee7657d8d10bfc6 (= banked receipt binary).
Oracles: 7zz 23.01 /usr/local/bin/7zz; 7zz 25.01 copied to /tmp/rb51/bin/v7zz.
Probe: 9/9 counts=[0], a4 [23,3,3,1760], receipt /tmp/fleet-tools/DL/zfleet-DL-31447d6-1797945452.jsonl digest 1d01f50a4d12eb17.
Quads r50_decode r49_name r47_name r48_file: 1/0/0 each.
Survived: g1.py a-face+x-matrix (14 crafts, /tmp/rb51/w), long-name boundary (/tmp/rb51/long),
ov.py on 6 pinned r50 fixtures + attr crafts + all craft archives (t/l rc, fresh, live replace, lookalike, -f).
R51-B1: /tmp/rb51/s/r51b1.sh; fixture /tmp/rb51/r51b1_si.7z sha256 b5ce25851c1e5a7812cfb0d96b2305053437663999553e86f39760804af9c646
  attr 0x80008021 (st_mode 0o100000, perm 0) from `7zz a -si`; 7zz23/25 x,e -> 000 (umask 022/002/077);
  ours x,e -> 0666&~umask; ours -f -> 000. Cause: cli.rs:3033-3045 mode==0 sentinel.
Notes: N1 a-side member order (argv vs 7zz sort, general); N2 clear-path replace rc 0 is by design (no -y in ours);
  N3 pair-vs-EF-band alias needs hand-built header (open).
