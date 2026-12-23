<!-- Banked verbatim from /tmp/rb54/rb55/r56/r57/round56-rebreak.md (the re-break
     run at cd187ec on merged 56c3736; the sonnet's own probe 9/9 digest
     5d7a63cecd436090; 1050-faces sweep + 6834-face wide diff all explained).
     TWO classes bank for round-57: -->

# Round-56 re-break: BROKEN (R57-B1, R57-B2)

Identity: HEAD cd187ec (study-only on 56c3736). Ours sha256 b3f966b23a62...,
equal to the banked receipt's binary_sha256 b3f966b23a62a14d.
Engines: 7zz 23.01 and 25.01; no -y; stdin EOF; x and e.

Probe: zfleet-DL-cd187ec-1797988220.jsonl, digest 5d7a63cecd436090.
9/9 rows counts=[0]; a4_compound [23,3,3,1760]; binary_sha256 b3f966b23a62a14d.

R57-B1: reparse-typed member (symlink 0xC, junction 0x3, WSL 0x1D) whose
decoded target is EMPTY.
  Both builds: nothing lands (23.01: dangerous-link refusal with an empty
  target, rc 2; 25.01: silent skip, rc 0).
  Ours: "Incorrect reparse stream", the raw buffer lands as a regular file, rc 1.
  Cause: the R55-B2 empty fallback (src/cli.rs:2187) is applied to every
  link type. The R55-B2 fixtures are all unix-typed.
  Fixtures: r57_b1_wsl_empty 85a7eaa6b5db5754, r57_b1_jn_empty_sub
  171a6d746b2223e0, r57_b1_sym_nullead f7e51fbf0df81671, r57_b1_sym_sl1
  c88be556595cebf5, r57_b1_sym_body_empty 22d4806292cb18ab, plus 10 more crafts.

R57-B2: relative symlink flag is Flags==1, not bit 0.
  Flags 3/5/7/0x11/0x101/0x10001/0x80000001: both builds land <OUT>/tgt;
  ours lands relative tgt (src/cli.rs:2026 tests &1). Nested: ours resolves
  to sub/tgt, theirs to OUT/tgt.
  Fixtures: r57_b2_flags3 c4594701dbfd7e77, r57_b2_flags3_nested
  2d5e90cbae47254f, r57_b2_flags80000001 bf2cc131c9e126d0.

Held:
- prior r56 crafts: 108 faces, 0 diff-both.
- r55/r56 fixtures: 80 faces, 0 diff-both.
- r57 sweep: 1050 faces; the only no-seed diff-both faces are B1/B2.
- pad!=0, length fields, offsets, tag collisions, WSL depth, cutoff,
  depth-3 chains, LINK/DLINK/DIR replace matrix: all clean.

Notes (not counted):
- N1: FILE seed + regular landing = standing no-prompt overwrite (pre53 same).
- N2: DIR seed = standing K4 pre-extraction refusal (pre53 same).
- N3: a/../b inside-OUT link: builds split (23.01 lands, 25.01 refuses
  with a 0-byte residue).
- N4: /??/ vs //?/ message wording.

Regression net:
- battery: 410 passed, 0 failed, 2 ignored.
- wide diff HEAD vs eb0bfb0: 6834 faces, 311 movers / 72 archives, all
  R56-B1..B6, 0 unexplained.

Disproof rows (all survived): binary identity; B1/B2 hand-reproduced outside
the runner; R55-B2 fixtures unix-typed; N1/N2 on pre53; counts re-parsed in
python; diff 56c3736..HEAD is study-only.
