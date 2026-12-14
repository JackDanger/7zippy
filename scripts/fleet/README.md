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

Rows are the standing disproof scripts living in `/tmp` scratch lanes
(`/tmp/r14`, `/tmp/e16`, `/tmp/e17`, `/tmp/e19`); see the `ROWS` block
inside the script for the authoritative inventory. If a `/tmp` row script
goes missing the row reports `MISSING` instead of dying.
