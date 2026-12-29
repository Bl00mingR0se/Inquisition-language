#!/usr/bin/env python3
"""Write selfhost/inq_win64_x64.inq and inq_mac_arm64_x64.inq.

The two emitters for Windows and macOS are run on Linux, on either processor.
What they write does not depend on which; only their own system calls do, and
Linux numbers those differently on ARM64 and x86-64. The x86-64 files are the
ARM64 ones with the numbers changed. Nothing else is edited by hand in them.

  make_x64_cross.py [options]
    --check                 fail when a committed file is not up to date
    --target <name>         limit to inq_win64 or inq_mac_arm64 (default: both)
    --allow-x64-input       permit already-mapped x86-64 syscall numbers
"""
import argparse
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
X64_NUMBERS = set(NUMBERS.values())
X64_TO_ARM64 = {v: k for k, v in NUMBERS.items()}
X64_TO_X64 = {v: v for v in X64_NUMBERS}


def convert(name, text, allow_x64_input=False):
    def number(match):
        num = int(match.group(2))
        if num in NUMBERS:
            return str(NUMBERS[num])
        if allow_x64_input and num in X64_NUMBERS:
            return str(num)
        sys.exit(
            f"{name}: syscall {num} has no x86-64 number in tools/make_x64_cross.py; add it "
            "after checking that its arguments and flags are the same there"
        )

    out = [f"# Made from {name}.inq by tools/make_x64_cross.py for an x86-64 Linux host. Do not edit.\n"]
    for line in text.splitlines(keepends=True):
        if not line.lstrip().startswith("#"):
            if re.search(r"syscall\(\s*[^0-9\s]", line):
                sys.exit(f"{name}: a syscall number that is not written as a number: {line.strip()}")
            line = re.sub(r"(syscall\(\s*)(\d+)", lambda m: m.group(1) + number(m), line)
        out.append(line)
    return "".join(out)


def parse_args(argv):
    parser = argparse.ArgumentParser(add_help=False)
    parser.add_argument("--check", action="store_true")
    parser.add_argument("--target", choices=SOURCES)
    parser.add_argument("--allow-x64-input", action="store_true")
    parser.add_argument("-h", "--help", action="store_true")
    args, unknown = parser.parse_known_args(argv)
    if args.help or unknown:
        sys.exit(__doc__)
    return args


def main():
    args = parse_args(sys.argv[1:])
    targets = (args.target,) if args.target else SOURCES
    stale = []
    for name in targets:
        with open(os.path.join(ROOT, "selfhost", name + ".inq"), encoding="utf-8", newline="") as f:
            made = convert(name, f.read(), allow_x64_input=args.allow_x64_input)
        path = os.path.join(ROOT, "selfhost", name + "_x64.inq")
        if args.check:
            old = None
            if os.path.exists(path):
                with open(path, encoding="utf-8", newline="") as f:
                    old = f.read()
            if old != made:
                stale.append(path)
        else:
            with open(path, "w", encoding="utf-8", newline="") as f:
                f.write(made)
    if stale:
        sys.exit("out of date, run tools/make_x64_cross.py: " + ", ".join(stale))
    print("x86-64 cross emitters " + ("up to date" if args.check else "written"))


if __name__ == "__main__":
    main()
