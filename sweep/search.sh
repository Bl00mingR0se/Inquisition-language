#!/bin/sh
cd "$(dirname "$0")" || exit 1
gcc -O2 -Wall -o s.search search.c || exit 1
A="636 640 760 764 812 816 864 868 956"
fail=0
./s.search valid mandel 908 912 || fail=1
./s.search valid fsum32 $A || fail=1
sudo ./s.search time mandel 4 908 912 || fail=1
sudo ./s.search time fsum32 10 760 764 812 816 864 868 || fail=1
exit $fail
