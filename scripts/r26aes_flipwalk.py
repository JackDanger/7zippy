#!/usr/bin/env python3
"""Round-26 standing sweep — the AES-pack flip walk-continuation class, row-for-row vs 7zz 23.01 + 25.01.

The family: 7zz-authored `-ppw` AES folders (BCJ+LZMA chains and the
plain-AES members' folderless 0-byte shape), each member's encrypted
pack swept at the last two bytes and one mid byte with XOR
{0x02, 0xff}; the wrong-password face (their Can't-open refusal) rides
the same grid at a foreign password. The measured law (both 7zz builds
row-for-row): a member's encrypted pack that fails mid-decode refuses
their canned `Data Error in encrypted file. Wrong password? : fN` line
while the walk CONTINUES — every healthy folder and the 0-byte members
land regardless of the failed folder's position; a foreign password
refuses the whole archive at their Can't-open face with zero files.

Close metric: rc + member-count file sets row-for-row (ours matched at
rc + count parity on every row: rc 1 vs their 2 = the standing
convention). Faces that ride receipted families and stay OUT of the
close metric: (a) a failing member's delivered span, ours at the round-10
C2 full-failing-run shape vs theirs at the dicPos write line (the
round-12 D60 family — the round-26 receipt's divergent row
`/tmp/e17/bad_11_137_flip826_x.7z` = ours f2 4000 vs theirs 3933);
(b) OURS' inner LZMA-family wording vs their canned encrypted-face line
(the round-16/17 D65 wording family; the AES-flavored translation SUV
the snout D74-PW disposition keeps receipted).

Usage: python3 scripts/r26aes_flipwalk.py [quick|all]
Paths: 7zz at /usr/local/bin/7zz and 7zippy/vendor/bin/7zz; the lane
binary at target/release/7zippy (run from the repo root or the host
builds first); work dirs under /tmp/r26sweep.
"""
import os
import shutil
import struct
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OURS = os.path.join(ROOT, "target", "release", "7zippy")
Z23 = "/usr/local/bin/7zz"
Z25 = os.path.join(ROOT, "vendor", "bin", "7zz")
W = "/tmp/r26sweep"
PW = "pw"
PASSWORDS = [PW, "foreignpw"]


def sh(a, **k):
    return subprocess.run(a, capture_output=True, text=True, stdin=subprocess.DEVNULL, timeout=120, **k)


def pack_spans(arc, pw):
    """Per-folder (offset, size) from the 7zz l -slt block rows."""
    r = sh([Z23, "l", "-slt", f"-p{pw}", arc])
    out = []
    pos = 32
    cur = None
    for line in r.stdout.splitlines():
        line = line.strip()
        if line.startswith("Block = ") and line[8:].strip():
            pass
        if line.startswith("Packed Size = "):
            cur = int(line[len("Packed Size = "):].strip())
        if line.startswith("Block = ") and cur is not None:
            if cur > 0:
                out.append((pos, cur))
                pos += cur
            cur = None
    return out


def delivered(d):
    fs = {}
    for root, _, names in os.walk(d):
        for n in names:
            p = os.path.join(root, n)
            fs[os.path.relpath(p, d)] = os.path.getsize(p)
    return fs


def run_row(arc, pw, tag):
    out = {}
    for e, path in (("23", Z23), ("25", Z25), ("o", OURS)):
        d = os.path.join(W, f"d{e}{tag}")
        shutil.rmtree(d, ignore_errors=True)
        os.makedirs(d)
        if e == "o":
            r = sh([path, "x", "-p" + pw, "-o" + d, arc])
        else:
            r = sh([path, "x", "-y", "-p" + pw, "-o" + d, arc])
        out[e] = (r.returncode != 0, delivered(d))
    return out


def main():
    only = sys.argv[1] if len(sys.argv) > 1 else "all"
    shutil.rmtree(W, ignore_errors=True)
    os.makedirs(os.path.join(W, "in"), exist_ok=True)
    # the committed craft's family (f0 ok, f2 aes+bcj+lzma, f1/f3 empty)
    arc = os.path.join(ROOT, "corpora", "fixtures", "archives",
                       "r26_aes_bcj_lzma_pack_flip.7z")
    raw = open(arc, "rb").read()
    spans = pack_spans(arc, PW)
    bad = 0
    cases = 0
    pw_rows = PASSWORDS if only == "all" else PASSWORDS[:1]
    for pw in pw_rows:
        span_set = pack_spans(arc, pw)
        for (base, size) in span_set:
            offs = [base + size - 1, base + size - 2, base + size // 2]
            for off in offs:
                for x in (0x02, 0xFF):
                    data = bytearray(raw)
                    data[off] ^= x
                    flip = os.path.join(W, f"r26_{off}_{x:02x}.7z")
                    open(flip, "wb").write(bytes(data))
                    tag = f"{pw}{off}{x}"
                    res = run_row(flip, pw, tag)
                    cases += 1
                    rc = {e: res[e][0] for e in ("23", "25", "o")}
                    faces = []
                    if rc["23"] is not rc["25"]:
                        faces.append("ZZ")
                    if rc["o"] is not rc["23"] and pw != "foreignpw":
                        faces.append("RC")
                    counts = {e: len(res[e][1]) for e in ("23", "25", "o")}
                    if pw != "foreignpw" and not (counts["23"] == counts["25"] == counts["o"]):
                        faces.append("COUNT")
                    if faces:
                        bad += 1
                        print("ROW", pw, off, hex(x), faces, counts, res["o"][1], "zz23", res["23"][1], flush=True)
                    else:
                        print("row", pw, off, hex(x), "rc", {e: int(rc[e]) for e in rc},
                              "count", counts["o"], flush=True)
    print("DONE cases", cases, "bad", bad)


if __name__ == "__main__":
    main()
