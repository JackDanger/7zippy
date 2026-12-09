#!/usr/bin/env bash
# Collect adversarial-ledger battery: report.py renders + strict-t1 recomputes
# for every committed census file, saved under /tmp/adv-ledger/.
set -u
REPO=$(git rev-parse --show-toplevel)
OUT=/tmp/adv-ledger
mkdir -p "$OUT"
cd "$REPO/docs/board/sprint-2026-11-30/data"
for f in census-v*.jsonl; do
  stem="${f#.jsonl}"
  env="env-${stem#census-}.json"
  python3 "$REPO/scripts/census/report.py" "$f" --env "$env" > "$OUT/report-$(basename "$f" .jsonl).md" 2>"$OUT/report-$(basename "$f" .jsonl).err" || echo "REPORT FAILED: $f"
  python3 "$REPO/study/recompute.py" "$f" > "$OUT/recompute-$(basename "$f" .jsonl).txt" 2>&1 || echo "RECOMPUTE FAILED: $f"
done
echo "== renders =="
grep -H "decode wall (ours/best 7zz)" $OUT/report-*.md | head -60
echo "== recompute (A lanes per file) =="
grep -H "geo=" $OUT/recompute-*.txt | grep -E "decode |decode_lzma|decode_ppmd|decode_aes|decode_chain|decode_bcj|decode_bzip2|decode_deflate|decode_delta" | head 2>/dev/null || true
