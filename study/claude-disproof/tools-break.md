Try to BREAK the rounds 25-26 close claims (post-tools_state). You are the external adversarial reviewer; report-only.

CONTEXT: main is at 48dbd39 (r26 landed, the fleet-tools landed). The standing receipts: /tmp/fleet-tools/DL/zfleet-DL-48dbd39-1797738328.jsonl digest c2ac81d208a06eed (all standing rows 0, comp16 bad 1 as the receipted face, a4 1760 the D65 standing). Rows now live durably in /home/termag/termag/projects/7zippy-tmp-rows (r14/e16/e17/e19). The bins expected: binary_sha256 71150c71a18c2353 at 7zippy-p19.

CLAIMS UNDER TEST:
- The N1 bare -p fix (7zippy#198): reproduce 7zz's semantics. A bare '-p' now means the EMPTY password — `7zippy x -p -oDIR arc` must not swallow '-oDIR': 0 files in the cwd, all delivered into DIR; both 7zz builds unquiet. On a password-protected archive, -p with the true password still decrypts.
- comp16's row identity under the deterministic mtime-pinned rows: run comp16 twice back-to-back from the durable rows; both runs must produce THE SAME row string (row id + flip position + byte) — if they diverge, the determinism claim is BROKEN.
- zfleet's receipt binary state: run 'zfleet probe' from the in-tree copy with ZFLEET_LANE=/home/termag/termag/projects/7zippy-p19 and diff the binary_sha256 + row_bins printed in the receipt header vs the SHA of the p19 binary on disk: they must match bit-for-bit.
- The standing rows stay green from your own receipt: pristine130/exh/asserts as before, a4 1760 standing, comp16 bad 1 = the receipted face.
- Boundary hunt: the receipt sibling-state field across two different sibling checkouts, and the steady-state receipt differentials after a fresh cargo clean in the p19 lane.
- Cite command + measured output for every claim; serious hunt or plain admission. Verdict: BROKEN (classes) or SURVIVED.
