#!/usr/bin/env bash
# tmux-msg.sh — reliable steering messages into tmux-run kimi agent sessions.
#
# Usage: tmux-msg.sh [--no-ctrl-s] SESSION "message text"
#
#   default  — kimi agent panes: C-u (clear residue) -> C-s (immediate-steer
#              trigger; also consumes on idle panes) -> literal text -> Enter
#   --no-ctrl-s — plain-shell panes: readline binds C-s to forward-search, so
#              the steer trigger MUST be skipped; keep C-u + literal + Enter
# Why: `tmux send-keys -t S -l "text" Enter` types the WORD "Enter" literally
# (inside -l everything is literal), which leaves the message sitting in the
# composer unsubmitted. This script does the sequence correctly every time
# and verifies consumption:
#   4. verify — the composer tail must no longer contain the message tail;
#               retry C-s / Enter alternately until consumed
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
# Composer-tail fingerprint: last 51 chars of the message.
TAIL="${MSG: -51}"

peek() { tmux capture-pane -t "$T" -p 2>&1 | sed 's/^[[:space:]]*//' | grep -v '^$' | tail -3; }
composer_has() { peek | grep -qF -- "$1"; }

tmux send-keys -t "$T" C-u
sleep 0.3
[[ $NOCS -eq 1 ]] || { tmux send-keys -t "$T" C-s; sleep 0.4; }
tmux send-keys -t "$T" -l -- "$MSG"
sleep 0.2
tmux send-keys -t "$T" Enter   # KEY NAME — never inside -l

for i in 1 2 3 4 5 6; do
  sleep 2
  if ! composer_has "$TAIL"; then
    echo "consumed: $T"
    exit 0
  fi
  # Still sitting in the composer: alternate C-s and Enter.
  if [[ $((i % 2)) == 1 ]]; then tmux send-keys -t "$T" C-s; else tmux send-keys -t "$T" Enter; fi
  sleep 1
done
echo "UNVERIFIED: could not confirm consumption in $T" >&2
exit 1
