#!/usr/bin/env bash
# sonnet_disproof.sh — the headless sonnet re-break runner.
# Usage: sonnet_disproof.sh <lane-repo> <prompt-file> <out-file> <minutes>
# Runs claude headless with the prompt as the report-only break of a round's
# claims. Output = the markdown report (or the runtime's own error text).
set -uo pipefail
REPO="$1"; PROMPT="$2"; OUT="$3"; MINS="${4:-120}"
cd "$REPO" || exit 2
timeout "${MINS}"m claude -p "$(cat "$PROMPT")" --allowedTools "Read,Bash,Glob,Grep" > "$OUT" 2>"$OUT.err"
rc=$?
if [ $rc -ne 0 ]; then echo "exit: $rc (stderr at $OUT.err)" >&2; fi
echo "exit: $rc -> $OUT"
exit $rc
