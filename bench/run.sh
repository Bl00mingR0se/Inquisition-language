#!/bin/sh
# usage: sh run.sh [RUNS]     (default 7)
# CPU=6 sh run.sh             pin to another core (default: the last of the fastest)
cd "$(dirname "$0")" || exit 1
command -v clang >/dev/null || { echo "install clang first: pkg install clang"; exit 1; }
sha256sum -c --quiet SHA256SUMS || { echo "files do not match SHA256SUMS; unzip again"; exit 1; }
chmod +x toolchain/*
clang -O2 -o bench bench.c || exit 1
command -v termux-wake-lock >/dev/null && termux-wake-lock
{
  date
  command -v getprop >/dev/null && echo "device $(getprop ro.product.model), Android $(getprop ro.build.version.release)"
  clang --version | head -1
  ./bench "$PWD" "${1:-7}"
} 2>&1 | tee results.txt
command -v termux-wake-unlock >/dev/null && termux-wake-unlock
grep -q "^BENCH OK" results.txt
