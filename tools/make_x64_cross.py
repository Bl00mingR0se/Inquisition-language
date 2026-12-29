#!/usr/bin/env python3
"""Write and check selfhost/inq_win64_x64.inq and inq_mac_arm64_x64.inq.

The two emitters for Windows and macOS are run on Linux, on either processor.
What they write does not depend on which; only their own system calls do, and
Linux numbers those differently on ARM64 and x86-64. The x86-64 files are the
ARM64 ones with the numbers changed. Nothing else is edited by hand in them.

  make_x64_cross.py          write the files
  make_x64_cross.py --check  fail when a committed file is not up to date
"""
import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SOURCES = ("inq_win64", "inq_mac_arm64")

# ARM64 number: x86-64 number. The arguments are the same for every one of these,
# and so are the flag values the two emitters pass (openat 0 and 577, mmap 34).
NUMBERS = {
    38: 264,   # renameat
    53: 268,   # fchmodat
    56: 257,   # openat
    57: 3,     # close
    63: 0,     # read
    64: 1,     # write
    93: 60,    # exit
    215: 11,   # munmap
    222: 9,    # mmap
    226: 10,   # mprotect
}

# Direct bank of Linux x86-64 syscall numbers for direct x64 emitters.
X64_NUMBERS = {
    0: "read",
    1: "write",
    3: "close",
    9: "mmap",
    10: "mprotect",
    11: "munmap",
    60: "exit",
    257: "openat",
    264: "renameat",
    268: "fchmodat",
}

# --- Half 1: Standard ARM64 source / x64 output block ---
ARM64_SOURCES = ("inq_win64", "inq_mac_arm64")


def convert_arm64_half(name, text):
    def number(match):
        arm = int(match.group(1))
        if arm not in NUMBERS:
            sys.exit(f"{name}: syscall {arm} has no x86-64 number in tools/make_x64_cross.py; add it "
                     "after checking that its arguments and flags are the same there")
        return f"syscall({NUMBERS[arm]}"

    out = [f"# Made from {name}.inq by tools/make_x64_cross.py for an x86-64 Linux host. Do not edit.\n"]
    for line in text.splitlines(keepends=True):
        if not line.lstrip().startswith("#"):
            if re.search(r"syscall\(\s*[^0-9\s]", line):
                sys.exit(f"{name}: a syscall number that is not written as a number: {line.strip()}")
            line = re.sub(r"syscall\(\s*(\d+)", number, line)
        out.append(line)
    return "".join(out)


def run_arm64_half(check, stale):
    for name in ARM64_SOURCES:
        with open(os.path.join(ROOT, "selfhost", name + ".inq"), encoding="utf-8", newline="") as f:
            made = convert_arm64_half(name, f.read())
        path = os.path.join(ROOT, "selfhost", name + "_x64.inq")
        if check:
            old = None
            if os.path.exists(path):
                with open(path, encoding="utf-8", newline="") as f:
                    old = f.read()
            if old != made:
                stale.append(path)
        else:
            with open(path, "w", encoding="utf-8", newline="") as f:
                f.write(made)


# --- Half 2: Direct x64 emitter bank check/emit block ---
X64_EMITTER_SOURCES = ("inq_win64_x64", "inq_mac_arm64_x64")


def emit_x64_direct(name, text):
    def number(match):
        num = int(match.group(1))
        if num not in X64_NUMBERS:
            sys.exit(f"{name}: syscall {num} is not in X64_NUMBERS in tools/make_x64_cross.py; add it "
                     "after checking that its arguments and flags are the same there")
        return f"syscall({num}"

    out = []
    for line in text.splitlines(keepends=True):
        if not line.lstrip().startswith("#"):
            if re.search(r"syscall\(\s*[^0-9\s]", line):
                sys.exit(f"{name}: a syscall number that is not written as a number: {line.strip()}")
            line = re.sub(r"syscall\(\s*(\d+)", number, line)
        out.append(line)
    return "".join(out)


def run_x64_half(check, stale):
    for name in X64_EMITTER_SOURCES:
        path = os.path.join(ROOT, "selfhost", name + ".inq")
        if not os.path.exists(path):
            stale.append(path)
            continue
        with open(path, encoding="utf-8", newline="") as f:
            original = f.read()
        emitted = emit_x64_direct(name, original)
        if check:
            if original != emitted:
                stale.append(path)
        else:
            with open(path, "w", encoding="utf-8", newline="") as f:
                f.write(emitted)


def main():
    check = sys.argv[1:] == ["--check"]
    if sys.argv[1:] and not check:
        sys.exit(__doc__)
    stale = []
    run_arm64_half(check, stale)
    run_x64_half(check, stale)
    if stale:
        sys.exit("out of date, run tools/make_x64_cross.py: " + ", ".join(stale))
    print("x86-64 cross emitters " + ("up to date" if check else "written"))


if __name__ == "__main__":
    main()
