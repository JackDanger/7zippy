#!/usr/bin/env python3
"""Round-31 M1-P fixtures: the parent-symlink write-through craft.

Committed this round (crafted by 7zz 25.01 on this box; the fonly recipe
is mtime-free via -si, the solid recipe ingests two files whose member
geometry is pinned by size):

  r31_m1p_fonly.7z
      printf inner | 7zz a fonly.7z -sid/f
      124 bytes total; one member stored as `d/f` (6-byte payload).
  r31_m1p_solid.7z
      head -c 27019 /dev/urandom > in/a; head -c 27019 /dev/urandom > in/d/v
      (cd in && 7zz a ../solid.7z a d/v)
      54202 bytes total; ONE solid folder carrying members `a` and `d/v`
      (both 27019 bytes) — this is the streamed-route trigger face.

The measured round-31 M1-P faces (both 7zz builds row-for-row): with
`OUT/d -> <outside dir>` holding `v=VICTIM`, the member `d/x` writes
THROUGH the parent link to the outside file at rc 0 without `-y` (the
pre-#212 law only checked the FINAL path component). 7zz's no-`-y` face
= rc 255 at the replace prompt with the victim byte-exact; their `-y`
face writes through to the member bytes. The measured inside-pointing
face (`OUT/d -> sub`) keeps rc 0 landing inside out_dir in all three
binaries — the guard must not touch it.
"""
import os
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ZZ25 = os.path.join(HERE, "..", "..", "..", "vendor", "bin", "7zz")


def craft() -> None:
    root = "/tmp/r31m1p"
    subprocess.run(["rm", "-rf", root], check=True)
    os.makedirs(f"{root}/in/d", exist_ok=True)
    with open(f"{root}/in/d/f", "wb") as fh:
        fh.write(b"inner\n")
    with open(f"{root}/a", "wb") as fh:
        fh.write(os.urandom(27019))
    with open(f"{root}/d_v", "wb") as fh:
        fh.write(os.urandom(27019))
    # fonly: one member `d/f`, stdin ingest (mtime-free)
    with open("/dev/null", "r+b") as devnull:
        subprocess.run(
            [ZZ25, "a", f"{root}/fonly.7z", "-sid/f"],
            stdin=open(f"{root}/in/d/f", "rb"),
            check=True,
            stdout=devnull,
        )
    # solid: two members in one solid folder (the streamed trigger)
    subprocess.run(
        [ZZ25, "a", f"{root}/solid.7z", "a", "d/v"],
        cwd=f"{root}/in",
        check=True,
        stdout=devnull,
    )
    for name, size in (("fonly.7z", None), ("solid.7z", None)):
        src = f"{root}/{name}"
        data = open(src, "rb").read()
        with open(os.path.join(HERE, f"r31_m1p_{name}"), "wb") as fh:
            fh.write(data)
        print(f"r31_m1p_{name}: {len(data)} B")


if __name__ == "__main__":
    if "--craft" in sys.argv[1:]:
        craft()
    for name in ("fonly", "solid"):
        arc = os.path.join(HERE, f"r31_m1p_{name}.7z")
        data = open(arc, "rb").read()
        if name == "fonly":
            assert len(data) == 124, f"fixture geometry moved: {len(data)}"
            print("r31_m1p_fonly.7z: 124 B; member `d/f` = 6 bytes (b'inner\\n')")
        else:
            assert len(data) == 54202, f"fixture geometry moved: {len(data)}"
            print(
                "r31_m1p_solid.7z: 54202 B; one solid folder, members `a`/"
                "`d/v` = 27019 bytes each (the streamed parent-write face)"
            )
