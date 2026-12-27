#!/bin/sh
# One mandelbrot idea at a time, current compiler, against the original loop.
cd "$(dirname "$0")" || exit 1
CPU=$(($(nproc) - 1))
ROUNDS=31
chmod +x *.new
cp orig.new copy.new
list="orig copy xplusx sqonly sqx hoist all"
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
    orig) what="original";; copy) what="same file again";; xplusx) what="x+x only";;
    sqonly) what="cached squares only";; sqx) what="squares + x+x";; hoist) what="hoisted ci only";; *) what="all three";;
  esac
  awk -v w="$what" -v t=$(mid $f) -v b=$base 'BEGIN { printf "%-20s %7.1f ms %+6.1f%%\n", w, t / 1000, (t - b) * 100 / b }'
done
