#!/bin/sh
# One mandelbrot idea at a time, current compiler, against the original loop.
cd "$(dirname "$0")" || exit 1
CPU=$(($(nproc) - 1))
ROUNDS=31
chmod +x *.new
cp orig.new copy.new
for p in sqx two neon; do gcc -O2 -ffp-contract=off -o gcc_$p.new $p.c || exit 1; done
list="orig copy sqx all two gcc_sqx gcc_two gcc_neon"
for f in $list; do
  got=0; ./$f.new || got=$?
  [ $got = 105 ] || { echo "WRONG $f: exit $got, expected 105"; exit 1; }
  : > $f.t
done
r=1
while [ $r -le $ROUNDS ]; do
  if [ $((r % 2)) = 1 ]; then order=$list; else order=$(printf '%s\n' $list | sed '1!G;h;$!d'); fi
  for f in $order; do
    a=$(date +%s%N); taskset -c "$CPU" ./$f.new; b=$(date +%s%N)
    echo $(( (b - a) / 1000 )) >> $f.t
  done
  r=$((r + 1))
done
mid() { sort -n $1.t | sed -n "$(((ROUNDS + 1) / 2))p"; }
base=$(mid orig)
for f in $list; do
  case $f in
    orig) what="original";; two) what="two pixels at once";; gcc_sqx) what="C -O2 one pixel";; gcc_two) what="C -O2 two pixels";; gcc_neon) what="C -O2 NEON pair";; copy) what="same file again";; xplusx) what="x+x only";;
    sqonly) what="cached squares only";; sqx) what="squares + x+x";; hoist) what="hoisted ci only";; *) what="all three";;
  esac
  awk -v w="$what" -v t=$(mid $f) -v b=$base 'BEGIN { printf "%-20s %7.1f ms %+6.1f%%\n", w, t / 1000, (t - b) * 100 / b }'
done
