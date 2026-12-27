#!/bin/sh
cd "$(dirname "$0")" || exit 1
python3 -I make.py || exit 1
gcc -O2 -Wall -o mid mid.c || exit 1
C=$(($(nproc) - 1)); echo "pinned to cpu$C"
sudo taskset -c $C ./mid 41 > cycles.txt || exit 1
python3 -I report.py cycles.txt
