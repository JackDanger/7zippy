#!/usr/bin/env bash
# tmux-msg.sh — reliable steering messages into tmux-run kimi agent sessions.
#
# Usage: tmux-msg.sh [--no-ctrl-s] SESSION "message text"
#
#   default  — kimi agent panes: C-u (clear residue) -> C-s (immediate-steer
#              trigger) -> literal text -> Enter -> verify
#   --no-ctrl-s — plain-shell panes: readline binds C-s to forward-search, so
#              the steer trigger MUST be skipped; keep C-u + literal + Enter
# Key failure modes this script exists for:
#   - `send-keys -l "text" Enter` types the WORD "Enter" literally — the
#     message sticks in the composer unsubmitted. Enter must go as a KEY NAME
#     in a separate send-keys call.
#   - After submission the message may land in the harness's QUEUED state
#     (shown above the composer; drain point = the next turn boundary unless
#     a second C-s flushes it immediately). Dispatching without the flush can
#     leave the steer unread for whole ambient think-loops.
#   - Consumption is verified by the pane's context% moving (or a Working
#     marker) on kimi panes; on plain panes by the message being IN HISTORY
#     but no longer on the live prompt line (the echo keeps the fingerprint
#     visible forever, so pane-absence is the wrong test there).
set -euo pipefail

usage() { echo "usage: tmux-msg.sh [--no-ctrl-s] SESSION \"message text\"" >&2; exit 2; }
NOCS=0
if [[ "${1:-}" == "--no-ctrl-s" ]]; then NOCS=1; shift; fi
[[ $# -ge 2 ]] || usage
T=$1
shift
MSG="$*"

# Collapse line breaks: every literal newline would be read as Enter.
MSG=${MSG//$'\n'/ }
MSG=${MSG//$'\r'/ }
FP="${MSG:0:31}"            # fingerprint: the message's first 31 chars

gesture() { tmux capture-pane -t "$T" -p 2>&1; }
baseline_ctx() { gesture | grep -oE "context: [0-9]+" | tail -1; }
has_ctx() { gesture | grep -qE "context: [0-9]+%"; }
working() { gesture | grep -qE "Working|working for|thinking for"; }

tmux send-keys -t "$T" C-u
sleep 0.3
[[ $NOCS -eq 1 ]] || { tmux send-keys -t "$T" C-s; sleep 0.4; }
tmux send-keys -t "$T" -l -- "$MSG"
sleep 0.2
tmux send-keys -t "$T" Enter   # KEY NAME — never inside -l
sleep 2

# Flush: on a kimi pane, if the message is visible (typed in the composer or
# queued above it), flush state-dependently — C-s drains a queued steer
# mid-turn; plain Enter submits a draft sitting in an IDLE composer.
if [[ $NOCS -eq 0 ]] && gesture | grep -qF -- "$FP"; then
  if working; then tmux send-keys -t "$T" C-s; else tmux send-keys -t "$T" Enter; fi
  sleep 3
fi

consumed=0
if [[ $NOCS -eq 0 ]]; then CTX0=$(baseline_ctx || true); fi
# Flush rule is state-dependent: C-s drains a queued steer mid-turn;
# plain Enter submits a draft sitting in an IDLE composer (the idle-agent
# case — jz-idx showed C-s flushes are a no-op there).
for _ in 1 2 3 4; do
  if working; then consumed=1; break; fi
  if [[ $NOCS -eq 1 ]]; then
    # plain pane: consumed when the FP is in history but not the live line
    last_line=$(gesture | sed 's/^[[:space:]]*//' | grep -v '^$' | tail -1 || true)
    if gesture | grep -qF -- "$FP"; then
      if ! grep -qF -- "$FP" <<<"$last_line"; then consumed=1; break; fi
    else
      # typing and echo both absent: vanished (e.g. clear) — treat as consumed
      consumed=1; break
    fi
  else
    # kimi pane: context movement is the reliable signal
    CTX=$(baseline_ctx || true)
    if [[ -n "$CTX" && -n "$CTX0" && "$CTX" != "$CTX0" ]]; then consumed=1; break; fi
    if working; then consumed=1; break; fi
    # fingerprint gone entirely (composer + queue cleared) = consumed
    gesture | grep -qF -- "$FP" || { consumed=1; break; }
    if working; then tmux send-keys -t "$T" C-s; else tmux send-keys -t "$T" Enter; fi
  fi
  sleep 2
done

if [[ $consumed -eq 1 ]]; then
  echo "consumed: $T"
  exit 0
fi
echo "UNVERIFIED: $T (fingerprint stuck, no progress signal)" >&2
exit 1
