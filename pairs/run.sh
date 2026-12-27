#!/bin/sh
# Does pairing help loops other than mandel? Each paired loop against its original.
cd "$(dirname "$0")" || exit 1
CPU=$(($(nproc) - 1))
ROUNDS=21
chmod +x *.new
one() { a=$(date +%s%N); got=0; taskset -c "$CPU" ./$1 || got=$?; b=$(date +%s%N); }
mid() { sort -n $1.t | sed -n "$(((ROUNDS + 1) / 2))p"; }
# compare BASE OTHER... : every build must exit like BASE
compare() {
  one $1; want=$got
  for f in "$@"; do one $f; [ $got = $want ] || { echo "WRONG $f: exit $got, expected $want"; exit 1; }; : > $f.t; done
  r=1
  while [ $r -le $ROUNDS ]; do
    if [ $((r % 2)) = 1 ]; then order="$*"; else order=$(printf '%s\n' "$@" | sed '1!G;h;$!d'); fi
    for f in $order; do one $f; [ $got = $want ] || { echo "WRONG $f"; exit 1; }; echo $(( (b - a) / 1000 )) >> $f.t; done
    r=$((r + 1))
  done
  base=$(mid $1)
  for f in "$@"; do
    awk -v f=$f -v t=$(mid $f) -v b=$base 'BEGIN { printf "%-18s %7.1f ms %+6.1f%%\n", f, t / 1000, (t - b) * 100 / b }'
  done
}
for p in col mem sieve; do cp $p.new $p.copy.new; compare $p.new $p.copy.new ${p}2.new; done
echo "--- does C pair mandel by itself?"
list=
for cc in gcc clang; do
  command -v $cc >/dev/null || { echo "no $cc here"; continue; }
  for o in O2 O3; do $cc -$o -ffp-contract=off -o c.$cc$o mandel.c || exit 1; list="$list c.$cc$o"; done
  $cc -O2 -ffp-contract=off -o c.$cc-handpaired mandeltwo.c || exit 1; list="$list c.$cc-handpaired"
done
compare $list
