#!/usr/bin/env python3
"""Round-27 fixture: the empty-member-name data-loss craft.

Committed this round (crafted by 7zz 23.01 on this box; the ingest recipe
below is mtime-free — the member's name is empty and its payload is 2
bytes, so a re-craft is byte-stable):

  r27_empty_member_name.7z
      printf hi | 7zz a -si s.7z
      96 bytes total; one folder, one member whose stored name is empty
      with a 2-byte Copy-packed payload.

The measured row (round-27 B1, both 7zz builds row-for-row): a member
with an empty name extracts to `OUT/s` with rc 0 and the extraction
root's other contents untouched. Ours mapped the empty name onto
`out_dir` itself and `remove_dir_all` deleted the whole extraction
directory (and everything in it) at rc 0, leaving a FILE named OUT
holding the member's bytes; the worse no-`-o` shape deleted the
process cwd instead. The fix: the zero-name members take the `s`
alias at `safe_output_path`, and the per-member pre-write cleanup
(`remove_stale_member_dir`) never removes `out_dir` at any of the four
pre-write sites (the pattern dbaed09 introduced 2026-12-10).

The `e` mode already refuses the empty name pre-fix (its own gate); the
flat route's `rel.file_name()?` refusal covers `x -f`.
"""
import os
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ZZ23 = "/usr/local/bin/7zz"


def craft():
    if os.path.exists("/tmp/r27craft/s.7z"):
        os.remove("/tmp/r27craft/s.7z")
    os.makedirs("/tmp/r27craft", exist_ok=True)
    subprocess.run([ZZ23, "a", "-si", "/tmp/r27craft/s.7z"],
                   input=b"hi", check=True,
                   stdout=subprocess.DEVNULL)
    arc = os.path.join(HERE, "r27_empty_member_name.7z")
    with open("/tmp/r27craft/s.7z", "rb") as fh:
        data = fh.read()
    with open(arc, "wb") as fh:
        fh.write(data)
    return arc


if __name__ == "__main__":
    if "--craft" in sys.argv[1:]:
        craft()
        print("crafted r27_empty_member_name.7z")
    arc = os.path.join(HERE, "r27_empty_member_name.7z")
    data = open(arc, "rb").read()
    assert len(data) == 96, f"fixture geometry moved: {len(data)}"
    print("r27_empty_member_name.7z: 96 B; the member's stored name is '' (the x face = OUT/s)")
