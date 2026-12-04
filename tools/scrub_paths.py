#!/usr/bin/env python3
"""Remove local user folder paths that Publisher stores inside the project-made .pub samples.

When Publisher saves a file it keeps the path it was saved to, for example
C:\\Users\\<name>\\workspace\\...\\tb-margins-all.pub, which shows the Windows user name and the
folder layout. Every such path under a user folder (any drive, "\\Users\\<name>\\...") is
overwritten in place with C:\\sample\\ padded with underscores, keeping the file name:
C:\\sample\\________________________tb-margins-all.pub. The length stays the same, so the file
size and every offset in the file are unchanged. Paths are found as UTF-16LE and as ASCII.
Running it again finds nothing and changes nothing.

Usage: python tools/scrub_paths.py [file.pub ...]
With no files it scrubs every .pub under samples/. The third-party samples (tika-testPUBLISHER.pub,
lo-fdo59355-1.pub) are never touched, even when named on the command line.
"""
import glob
import os
import re
import sys

SKIP = {"tika-testpublisher.pub", "lo-fdo59355-1.pub"}
NEUTRAL_DIR = "C:\\sample\\"
# A drive, "\Users\", then path characters up to the end of the string. The last part after a
# backslash is the file name, kept as it is.
PATH = r"[A-Za-z]:\\Users\\[^\\\x00-\x1f<>:\"|?*]+(?:\\[^\\\x00-\x1f<>:\"|?*]+)+"


def neutral(path):
    """The replacement for path: same length, the folders turned into C:\\sample\\___."""
    name = path.rsplit("\\", 1)[1]
    pad = len(path) - len(NEUTRAL_DIR) - len(name)
    if pad < 0:  # a very short path: underscores only after the drive and folder
        return (NEUTRAL_DIR + "_" * len(path))[: len(path)]
    return NEUTRAL_DIR + "_" * pad + name


def scrub(path):
    """Return the number of paths replaced in path."""
    with open(path, "rb") as f:
        data = f.read()
    original_len = len(data)
    count = 0
    # UTF-16LE: decode at both byte alignments so a string at an odd offset is found too.
    for start in (0, 1):
        text = data[start:].decode("utf-16-le", errors="replace") if (len(data) - start) % 2 == 0 \
            else data[start:-1].decode("utf-16-le", errors="replace")
        for m in re.finditer(PATH, text):
            old = m.group(0).encode("utf-16-le")
            new = neutral(m.group(0)).encode("utf-16-le")
            at = start + 2 * m.start()
            if data[at:at + len(old)] == old:
                data = data[:at] + new + data[at + len(old):]
                count += 1
    for m in re.finditer(PATH.encode("ascii"), data):
        old = m.group(0)
        new = neutral(old.decode("ascii")).encode("ascii")
        data = data[:m.start()] + new + data[m.end():]
        count += 1
    assert len(data) == original_len
    if count:
        with open(path, "wb") as f:
            f.write(data)
    return count


def main(argv):
    root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    files = argv or sorted(glob.glob(os.path.join(root, "samples", "**", "*.pub"), recursive=True))
    total = 0
    for path in files:
        if os.path.basename(path).lower() in SKIP:
            continue
        n = scrub(path)
        if n:
            total += n
            print(f"{os.path.relpath(path, root)}: {n} path(s) replaced")
    print(f"{total} path(s) replaced in {len(files)} file(s)")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
