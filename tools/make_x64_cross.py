#!/usr/bin/env python3
"""Generate 4 properly named cross-emitter .inq files from 2 ARM64 and 2 x86-64 inputs.

Accepts .inq, .txt, and double-extension .inq.txt input files.
Each input is verified to use only numeric syscall(...) calls from the shared
11-syscall Linux table (identical arguments and flags on ARM64 and x86-64):
  - The 2 ARM64 inputs produce x86-64 host emitters (ARM64 -> x86-64 numbers).
  - The 2 x86-64 inputs produce ARM64 host emitters (x86-64 -> ARM64 numbers).

By default outputs are written to <dir>/emitters so input files are never overwritten.

Usage:
  make_cross_emitters.py --arm64 A1.inq A2.inq --x64 X1.inq.txt X2.inq.txt [--out-dir DIR] [--check]
  make_cross_emitters.py [--dir DIR] [--out-dir DIR] [--check]
"""
import argparse
import os
import re
import sys
from pathlib import Path

DEFAULT_ROOT = Path(__file__).resolve().parent.parent / "selfhost"
DEFAULT_ARM64_STEMS = ("inq_win64", "inq_mac_arm64")
DEFAULT_X64_STEMS = ("inq_win64_x64", "inq_mac_arm64_x64")
ALLOWED_SUFFIXES = (".inq", ".txt")

# ARM64 syscall number -> x86-64 syscall number.
# Arguments and flag values (openat 0/577, mmap 34, sysinfo struct*) match on both architectures.
ARM64_TO_X64 = {
    38: 264,   # renameat
    53: 268,   # fchmodat
    56: 257,   # openat
    57: 3,     # close
    63: 0,     # read
    64: 1,     # write
    93: 60,    # exit
    179: 99,   # sysinfo
    215: 11,   # munmap
    222: 9,    # mmap
    226: 10,   # mprotect
}

# Exact inverse: x86-64 syscall number -> ARM64 syscall number.
X64_TO_ARM64 = {x64: arm64 for arm64, x64 in ARM64_TO_X64.items()}

SYSCALL_NUM_RE = re.compile(r"syscall\(\s*(\d+)")
SYSCALL_NON_NUM_RE = re.compile(r"syscall\(\s*[^0-9\s]")


def read_utf8(path: Path) -> str:
    with open(path, encoding="utf-8", newline="") as f:
        return f.read()


def write_utf8(path: Path, content: str) -> None:
    with open(path, "w", encoding="utf-8", newline="") as f:
        f.write(content)


def logical_stem(path: Path) -> str:
    """Strip .txt, .inq, or double-extension .inq.txt to get the bare emitter stem."""
    name = path.name
    lower = name.lower()
    if lower.endswith(".inq.txt"):
        return name[:-len(".inq.txt")]
    if lower.endswith(".inq") or lower.endswith(".txt"):
        return name[:-4]
    return path.stem


def resolve_default_input(base_dir: Path, stem: str) -> Path:
    """Find <stem>.inq first, falling back to <stem>.inq.txt then <stem>.txt."""
    for ext in (".inq", ".inq.txt", ".txt"):
        candidate = base_dir / f"{stem}{ext}"
        if candidate.is_file():
            return candidate
    return base_dir / f"{stem}.inq"


def validate_input_suffix(path: Path) -> None:
    if path.suffix.lower() not in ALLOWED_SUFFIXES:
        sys.exit(
            f"unsupported input extension for {path}: expected "
            f"{' or '.join(ALLOWED_SUFFIXES)}"
        )


def derive_output_name(src_path: Path, target_arch: str) -> str:
    """Return a clean .inq emitter filename for the target host architecture."""
    stem = logical_stem(src_path)
    if target_arch == "x64":
        if stem.endswith("_x64"):
            return f"{stem}.inq"
        if stem.endswith("_arm64"):
            base = stem[:-len("_arm64")]
            return f"{base}_arm64_x64.inq"
        return f"{stem}_x64.inq"
    if target_arch == "arm64":
        if stem.endswith("_x64"):
            base = stem[:-len("_x64")]
            if base.endswith("_arm64"):
                return f"{base}.inq"
            return f"{base}.inq"
        if stem.endswith("_arm64"):
            return f"{stem}.inq"
        return f"{stem}_arm64.inq"
    raise ValueError(f"unsupported target arch: {target_arch}")


def convert_syscalls(src_path: Path, text: str, table: dict[int, int], src_arch: str, dst_arch: str) -> str:
    """Rewrite numeric syscall(...) calls using table; abort on unknown or dynamic calls."""
    label = f"{src_arch}->{dst_arch}"
    src_label = f"{logical_stem(src_path)}.inq"

    def replace_num(match: re.Match) -> str:
        num = int(match.group(1))
        if num not in table:
            sys.exit(
                f"{src_path.name}: syscall {num} has no {label} mapping; "
                "add it only after verifying identical arguments and flags"
            )
        return f"syscall({table[num]}"

    dst_desc = "an x86-64 Linux host" if dst_arch == "x64" else "an ARM64 Linux host"
    out = [f"# Made from {src_label} by make_cross_emitters.py for {dst_desc}. Do not edit.\n"]

    for line in text.splitlines(keepends=True):
        if line.startswith("# Made from "):
            continue
        if not line.lstrip().startswith("#"):
            if SYSCALL_NON_NUM_RE.search(line):
                sys.exit(f"{src_path.name}: non-numeric syscall number: {line.strip()}")
            line = SYSCALL_NUM_RE.sub(replace_num, line)
        out.append(line)

    return "".join(out)


def process_pair(
    inputs: list[Path],
    out_dir: Path,
    table: dict[int, int],
    src_arch: str,
    dst_arch: str,
    check: bool,
    stale: list[str],
    written: list[Path],
) -> None:
    for src_path in inputs:
        validate_input_suffix(src_path)
        if not src_path.is_file():
            sys.exit(f"missing input file: {src_path}")

        dst_name = derive_output_name(src_path, dst_arch)
        dst_path = out_dir / dst_name

        if dst_path.resolve() == src_path.resolve():
            sys.exit(
                f"refusing to overwrite input file {src_path}; "
                "pass a different --out-dir"
            )

        content = read_utf8(src_path)
        made = convert_syscalls(src_path, content, table, src_arch, dst_arch)

        if check:
            old = read_utf8(dst_path) if dst_path.is_file() else None
            if old != made:
                stale.append(str(dst_path))
        else:
            out_dir.mkdir(parents=True, exist_ok=True)
            write_utf8(dst_path, made)
            written.append(dst_path)


def parse_args(argv: list[str]) -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description="Convert 2 ARM64 and 2 x86-64 (.inq, .txt, or .inq.txt) files into 4 cross-emitter .inq files."
    )
    parser.add_argument(
        "--dir",
        type=Path,
        default=None,
        help=f"Directory containing default inputs (env INQ_DIR, default: {DEFAULT_ROOT})",
    )
    parser.add_argument(
        "--out-dir",
        type=Path,
        default=None,
        help="Output directory for the 4 generated emitter files (default: <dir>/emitters)",
    )
    parser.add_argument(
        "--arm64",
        nargs=2,
        metavar=("ARM64_1", "ARM64_2"),
        type=Path,
        default=None,
        help="Exactly 2 ARM64 input files (.inq, .txt, or .inq.txt)",
    )
    parser.add_argument(
        "--x64",
        nargs=2,
        metavar=("X64_1", "X64_2"),
        type=Path,
        default=None,
        help="Exactly 2 x86-64 input files (.inq, .txt, or .inq.txt)",
    )
    parser.add_argument(
        "--check",
        action="store_true",
        help="Fail with a non-zero exit status if any output file is missing or out of date",
    )
    return parser.parse_args(argv)


def main(argv: list[str] | None = None) -> None:
    args = parse_args(sys.argv[1:] if argv is None else argv)

    out_dir = args.out_dir or base_dir
    base_dir = args.dir or (Path(env_dir) if env_dir else DEFAULT_ROOT)
    out_dir = args.out_dir or (base_dir / "emitters")

    arm64_inputs = (
        args.arm64
        if args.arm64 is not None
        else [resolve_default_input(base_dir, s) for s in DEFAULT_ARM64_STEMS]
    )
    x64_inputs = (
        args.x64
        if args.x64 is not None
        else [resolve_default_input(base_dir, s) for s in DEFAULT_X64_STEMS]
    )

    # Guard against colliding output filenames across the 4 emitters.
    planned_names = (
        [derive_output_name(p, "x64") for p in arm64_inputs]
        + [derive_output_name(p, "arm64") for p in x64_inputs]
    )
    if len(set(planned_names)) != 4:
        sys.exit(f"output filename collision detected: {planned_names}")

    stale: list[str] = []
    written: list[Path] = []

    process_pair(arm64_inputs, out_dir, ARM64_TO_X64, "arm64", "x64", args.check, stale, written)
    process_pair(x64_inputs, out_dir, X64_TO_ARM64, "x64", "arm64", args.check, stale, written)

    if args.check:
        if stale:
            sys.exit("out of date, run make_cross_emitters.py: " + ", ".join(stale))
        print("All 4 emitter files are up to date.")
    else:
        print("Wrote 4 emitter files:")
        for path in written:
            print(f"  {path}")


if __name__ == "__main__":
    main()
