#!/usr/bin/env bash
# sonnet_disproof.sh — headless Claude Sonnet break-attempt against a claim
# surfaced by the zippy-family agent wave (the escalation rung after an agent
# plus its multi-agent adversarial review report "cannot find any way the
# implementation could be better").
#
# Usage: sonnet_disproof.sh REPO PROMPT_FILE [OUTFILE] [MAX_TURNS]
#
#   REPO        the checkout to audit (cwd for the claude run)
#   PROMPT_FILE text prompt: the claim to break + the review contract
#   OUTFILE     report target (default study/claude-disproof/<n>-<stamp>.md)
#   MAX_TURNS   claude -p turn bound (default 40)
#
# Read-only by allow-list: Read Grep Glob Bash. Report-only is also demanded
# by the prompt text itself (prior rounds' audits were report-only).
set -euo pipefail

usage() { echo "usage: sonnet_disproof.sh REPO PROMPT_FILE [OUTFILE] [MAX_TURNS]" >&2; exit 2; }
command -v claude >/dev/null 2>&1 || { echo "claude CLI not on PATH" >&2; exit 2; }
[[ $# -ge 2 ]] || usage
REPO=$1; PROMPT=$2; MAXTURNS=${4:-40}
[[ -d $REPO ]] || { echo "no repo dir: $REPO" >&2; exit 2; }
[[ -f $PROMPT ]] || { echo "no prompt file: $PROMPT" >&2; exit 2; }

if [[ $# -ge 3 ]]; then OUT=${3%/}; else
  STAMP=$(date +%Y%m%d-%H%M%S)
  spoof=$(basename "$(dirname "$REPO")")
  OUT="study/claude-disproof/${spoof}-${STAMP}"
  mkdir -p "$(dirname "$OUT")"
fi

echo "repo:   $REPO"
echo "prompt: $PROMPT"
echo "model:  sonnet (headless, allowed: Read Grep Glob Bash)"
set +e
cd "$REPO"
claude -p "$(cat "$PROMPT")" \
  --model sonnet \
  --allowedTools Read Grep Glob Bash \
  --max-turns "$MAXTURNS" \
  > "$OUT" 2> "$OUT.err"
RC=$?
set -e
echo "exit:   $RC -> $OUT"
[[ -s $OUT ]] && { echo "--- first 40 lines ---"; sed -n '1,40p' "$OUT"; }
[[ -s $OUT.err ]] && { echo "--- stderr head ---"; head -n 10 "$OUT.err"; }
exit "$RC"
