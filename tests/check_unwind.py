#!/usr/bin/env python3
"""Check the crash backtrace tables of a Linux program built from a tests/test_item9_crash*.inq file.

usage: check_unwind.py crash.elf crash_no_unwind.elf [--thread] [--gdb gdb]

--thread is for the program built from test_item9_crash_thread.inq.

crash.elf must have .eh_frame and .eh_frame_hdr (one entry per code region, sorted, no gaps),
and gdb must walk from the crash back to the outermost code: leaf, mid, top and the top level,
or for --thread: leaf, mid, worker and the helper that started the thread.
crash_no_unwind.elf (built with --no-unwind) must have no tables."""
import struct
import subprocess
import sys


def segments(data):
    phoff, = struct.unpack_from("<Q", data, 32)
    count, = struct.unpack_from("<H", data, 56)
    out = []
    for i in range(count):
        kind, flags, off, vaddr, _, filesz, _, _ = struct.unpack_from("<IIQQQQQQ", data, phoff + i * 56)
        out.append((kind, flags, off, vaddr, filesz))
    return out


def fail(msg):
    print("UNWIND_FAIL " + msg)
    sys.exit(1)


def regions(data):
    """code regions from .eh_frame_hdr; checks the header and every entry"""
    hdr = [s for s in segments(data) if s[0] == 0x6474E550]
    if not hdr:
        fail("no PT_GNU_EH_FRAME in the program")
    off = hdr[0][2]
    if tuple(data[off:off + 4]) != (1, 0x1B, 0x03, 0x3B):
        fail(".eh_frame_hdr encoding")
    count, = struct.unpack_from("<I", data, off + 8)
    frame, = struct.unpack_from("<i", data, off + 4)
    frame += off + 4
    out = []
    for i in range(count):
        start, fde = struct.unpack_from("<ii", data, off + 12 + i * 8)
        start += off
        fde += off
        length, cie_back = struct.unpack_from("<II", data, fde)
        begin, size = struct.unpack_from("<iI", data, fde + 8)
        begin += fde + 8
        if begin != start or fde + 4 - cie_back != frame or (length + 4) % 8 or size == 0:
            fail("table entry %d does not match its FDE" % i)
        out.append((start, start + size))
    for (_, end), (start, _) in zip(out, out[1:]):
        if start != end:
            fail("gap or overlap at %#x" % end)
    entry, = struct.unpack_from("<Q", data, 24)
    if not out or out[0][0] != entry:
        fail("the first region is not the entry code")
    return out


def backtrace(path, gdb):
    cmd = [gdb, "-batch", "-nx", "-ex", "set confirm off", "-ex", "run", "-ex", "bt",
           "-ex", "info files", path]
    r = subprocess.run(cmd, capture_output=True, text=True, timeout=120)
    frames, entry = [], None
    for line in r.stdout.splitlines():
        if line.startswith("#"):
            word = line.split()[1]
            frames.append(int(word, 16) if word.startswith("0x") else None)
        if "Entry point:" in line:
            entry = int(line.split()[-1], 16)
    if "SIGSEGV" not in r.stdout or entry is None:
        fail("the program did not stop on a fault:\n" + r.stdout[-2000:] + r.stderr[-2000:])
    return frames, entry, r.stdout


def main():
    args = sys.argv[1:]
    gdb = "gdb"
    thread = "--thread" in args
    if thread:
        args.remove("--thread")
    if "--gdb" in args:
        i = args.index("--gdb")
        gdb = args[i + 1]
        del args[i:i + 2]
    path, bare = args
    data = open(path, "rb").read()
    if any(s[0] == 0x6474E550 for s in segments(open(bare, "rb").read())):
        fail("--no-unwind left the tables in")
    table = regions(data)
    frames, entry, text = backtrace(path, gdb)
    # regions follow the source: entry jump, leaf, mid, top or worker, top level, then helpers
    elf_entry = struct.unpack_from("<Q", data, 24)[0]
    seen = []
    for k, pc in enumerate(frames):
        if pc is None:
            fail("frame %d has no address:\n%s" % (k, text[-2000:]))
        at = pc - (entry - elf_entry) - (1 if k else 0)
        hit = [i for i, (a, b) in enumerate(table) if a <= at < b]
        seen.append(hit[0] if hit else None)
    if thread:
        ok = len(seen) == 4 and seen[:3] == [1, 2, 3] and seen[3] is not None and seen[3] > 4
    else:
        ok = seen == [1, 2, 3, 4]
    if not ok or "Backtrace stopped" in text:
        fail("backtrace went through regions %s:\n%s" % (seen, text[-2000:]))
    print("UNWIND_OK %d regions, %d frames" % (len(table), len(frames)))


if __name__ == "__main__":
    main()
