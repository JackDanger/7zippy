# fleet — deterministic fleet truth

No lane claims a row it did not run. The CLI measures; agents cite receipts.

    scripts/fleet/zfleet survey                 # merged-main SHA, open PRs+CI, lane ctx/state, last DL receipt
    scripts/fleet/zfleet probe [--rows a,b]     # run the standing DL battery at the disproof lane's HEAD
                                                # (builds release there, then one row per script)
    scripts/fleet/zfleet db                     # print the latest receipt

A probe writes one JSONL receipt to `/tmp/fleet-tools/DL/` (header line with
format/build/rows, then one JSON line per run: rc, ms, stdout_tail, parsed
"bad/diverging/flagged" counts) plus a `.sha` digest and a human `.md`.
Every "zero-diverging" claim must carry a receipt path + digest — prose does
not bank.

Receipt notes (pass-23): the `.md` companion lists the rows that RAN (the
`--rows` filter honors its list, not the full `ROWS` inventory); the
`counts` extractor anchors the digit to the `bad/flagged/diverging` token's
separator run, so row-id strings like `bad_11_13_flip190_x.7z` no longer
bank their own digits as counts; and the receipt's `siblings` field pins
every path-dep checkout's rev (or the content fingerprint for the 4
unversioned sibling trees) beside the binary hash.

Rows are the standing disproof scripts living durably in
`/home/termag/termag/projects/7zippy-tmp-rows/{r14,e16,e17,e19}` (round-25,
after the second /tmp wipe); the `/tmp/{r14,e16,e17,e19}` names the probe's
cwd uses are symlinks to those durable dirs — re-link them if `/tmp` is
wiped again (`ln -sfn ~/.…/7zippy-tmp-rows/r14 /tmp/r14`, one per family).
See the `ROWS` block inside the script for the authoritative inventory. If
a row script goes missing from both places the row reports `MISSING`
instead of dying.
cargo: tool26-fleet-fixes CI retrigger (the force-path probe).
