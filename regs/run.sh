#!/bin/sh
# More float registers: current compiler (.cur) against an experimental one (.x),
# and the same question asked of C by taking registers away from it.
cd "$(dirname "$0")" || exit 1
CPU=$(($(nproc) - 1))
ROUNDS=21
list=
for p in one one4 two two4 twosq twosq4; do
  chmod +x $p.cur $p.x; list="$list $p.cur $p.x"
done
fix() { i=$1; while [ $i -le 31 ]; do printf -- '-ffixed-v%d ' $i; i=$((i + 1)); done; }
for p in one two; do
  for n in 32 16 8; do
    gcc -O2 -ffp-contract=off $(fix $n) -o $p.c$n $p.c || exit 1
    list="$list $p.c$n"
  done
done
for f in $list; do
  got=0; ./$f || got=$?
  [ $got = 105 ] || { echo "WRONG $f: exit $got, expected 105"; exit 1; }
  : > $f.t
done
r=1
while [ $r -le $ROUNDS ]; do
  if [ $((r % 2)) = 1 ]; then order=$list; else order=$(printf '%s\n' $list | sed '1!G;h;$!d'); fi
  for f in $order; do
    a=$(date +%s%N); got=0; taskset -c "$CPU" ./$f || got=$?; b=$(date +%s%N)
    echo $(( (b - a) / 1000 )) >> $f.t
  done
  r=$((r + 1))
done
mid() { sort -n $1.t | sed -n "$(((ROUNDS + 1) / 2))p"; }
for f in $list; do awk -v f=$f -v t=$(mid $f) 'BEGIN { printf "%-12s %7.1f ms\n", f, t / 1000 }'; done
