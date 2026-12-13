# Round-12 standing: the E-class verifications on this box (195b233 + the E1 fix in flight)

The external round-11 re-break anchored three claims this round measured again locally before landing.
Commands ride inline; both 7zz builds = `/usr/local/bin/7zz` (23.01, their arm64) and the repo's
`~/termag/projects/7zippy/vendor/bin/7zz` (25.x).

## E1 (the eos=on false positives) — closed locally by the eos-tail fix

`decode_lzma1_streaming` now consumes the stream's own end-markplus-flush tail when the packed bytes
outlive the declared output (the `SzDecodeLzma` contract: their loop keeps calling with
`LZMA_FINISH_END` until `inSize == 0`, demands `FINISHED_WITH_MARK`, and refuses any other symbol
past the limit via their `dicPos == limit` `rem == 0` pause → empty-input refusal).

- the banked repros: the round-11 archive set `/tmp/adv/m/eos{q0,3,1}.7z` — ours `t` = rc=0 on all
  three post-fix (pre-fix: the residual refusal rc=1 on all); the controls `off3.7z` = rc=0 unchanged.
- the 130-pristine generator replay (`/tmp/adv/pristine.py` retargeted to this box's binary):
  `python3 /tmp/adv/pristine12.py 130` → **DONE 130 archives; bad rows 0** — every eos=on row now
  unpacks byte-exact and rc-parity with both 7zz builds (`x` + `t` both; the BYTES rows all quiet).
- the eos × size grid (7zz-built, `lzma:eos={on,off}` × {1 B, 5 KB, 70 KB, 300 KB} payloads,
  byte-exact compare): 16 rows, rc-parity, 0 divergences.
- the corrupt tails still refuse: the eos3 tail flip (`eos3bad.7z`, offset len-260 XOR 0x55) and the
  r10_lza tail grid [151,600..151,700) stride-1 XOR=4: 100 flips → 11 delivered-shape rows, **rc-only=0**
  (ours rc=1 vs 7zz rc=2 never flips; no accept-risk opened by the tail walk).

## E1b (the family label)

`XzippyError` gained the LZMA1-family variant and the LZMA1 entry re-labels its backend carry: the
corrupt-eos refusal now prints `LZMA backend error: corrupted LZMA stream: range coder stream-end
state is not zero` (the LZMA2 tag is gone from the LZMA1 rows; 7zz's LZMA1 row prints the data-error
class without the LZMA2 tag).

## E2 (the delivered-shape stop rows) — measured, unfixed in this round's window

The a6 band re-swept stride-1 XOR=85 [646,140..646,400): **25 divergent rows** (the deltas +1..+16,
every row rc-parity, ours strictly longer — e.g. a6 646,150: ours p6 4,949 vs 7zz 4,938); the trace
pins our stop at the tail-zone probe break with `over_read` clear at every traced symbol start — the
same shape the round-9 note recorded. The clean-room read of `LzmaDec_TryDummy`/`SzDecodeLzma`
(all three arms' bit walks run the full symbol, so the parity check cannot cut ours alone) did not
produce the discriminating rule this round; the fix needs a symbol-level 7zz-side trace, deferred as
the round-13 slice opener with this box's measured band as the pinned target (22 → row-zero contract).

## E3 (the round-10 fp_lzma2 tie claim is VOID) — verified and amended

The round-10 receipt claimed `fp_lzma2.7z`'s q5 stops at 1,143,047 with the LZMA2 chunk-end refusal
for both engines. Measured now on this box (file md5 `b4cb2b34afee936ddb1baf206c699aa2`, unchanged
since 02:15):

```
zz23 x fp_lzma2.7z  -> rc=0  in/q3.bin 70000, in/q4.bin 300000, in/q5.bin 1500000
zz25 x fp_lzma2.7z  -> rc=0  in/q5.bin 1500000
ours x fp_lzma2.7z  -> rc=0  in/q3.bin 70000, in/q4.bin 300000, in/q5.bin 1500000
```

the tie does not reproduce: all engines extract all 1,500,000 bytes rc=0; the recorded 1,143,047 stop
state matches no current binary (the round-10-era tree's own churn: the point in the round-11 report's
lines: "the file moved past every recorded state"). This note amends
`round10-rebreak.md`'s F1 fp_lzma2 bullet but does not rewrite it — the amended verdict lives here
and in the round-12 extract-idx receipt row.
