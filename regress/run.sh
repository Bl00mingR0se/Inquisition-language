#!/bin/sh
# Regression check across compiler versions. New build against 2.0.0-preview:
# within 0.2% noise; 3% slower or more: look closer; 5% or more: investigate.
cd "$(dirname "$0")" || exit 1
CPU=${CPU:-$(($(nproc) - 1))}
ROUNDS=${ROUNDS:-21}
taskset -c "$CPU" true || { echo "cannot use cpu$CPU"; exit 1; }
rm -rf v && mkdir v
progs="col fib fsum fsum32 lcg mandel mandel2 noflag squares mem qs sieve"
: > v/list
bad=0
for p in $progs; do
  for o in O0 O2; do gcc -$o -ffp-contract=off -o v/$p.gcc$o $p.c || exit 1; done
  v/$p.gccO2 < /dev/null; echo $? > v/$p.want
  chmod +x $p.*
  cp $p.v200 v/$p.copy; cp $p.v200 $p.new v/
  for f in $p.v137 $p.v200nop; do [ -f $f ] && cp $f v/; done
  for f in v/$p.*; do
    case $f in *.want) continue;; esac
    $RUNNER ./$f < /dev/null; got=$?
    [ $got = $(cat v/$p.want) ] || { echo "WRONG ${f#v/}: exit $got, C says $(cat v/$p.want)"; bad=1; }
    echo ${f#v/} >> v/list
  done
done
: > v/times
r=1
while [ $r -le $ROUNDS ]; do
  if [ $((r % 2)) = 1 ]; then order=$(cat v/list); else order=$(sed '1!G;h;$!d' v/list); fi
  for f in $order; do
    a=$(date +%s%N); taskset -c "$CPU" $RUNNER ./v/$f < /dev/null; b=$(date +%s%N)
    echo "$f $(( (b - a) / 1000 ))" >> v/times
  done
  r=$((r + 1))
done
mid() { grep "^$1 " v/times | cut -d' ' -f2 | sort -n | sed -n "$(((ROUNDS + 1) / 2))p"; }
for p in $progs; do
  base=$(mid $p.v200)
  for f in $(grep "^$p\." v/list); do
    t=$(mid $f)
    awk -v f=$f -v t=$t -v b=$base 'BEGIN { d = (t - b) * 100 / b
      s = d > -0.25 && d < 0.25 ? "noise" : d >= 5 ? "INVESTIGATE" : d >= 3 ? "look closer" : d > 0 ? "slightly slower" : "faster"
      if (f ~ /gcc/) s = "(C reference)"
      printf "%-14s %8.1f ms %+7.1f%%  %s\n", f, t / 1000, d, f ~ /v200$/ ? "(baseline)" : s }'
  done
done
for v in v200 new gccO0 gccO2; do
  for q in noflag squares mandel2; do
    case $q in noflag) what="flag removed only";; squares) what="cached squares only";; *) what="both";; esac
    awk -v v=$v -v what="$what" -v a=$(mid mandel.$v) -v b=$(mid $q.$v) 'BEGIN {
      printf "%-20s %-6s %7.1f -> %7.1f ms  %+.1f%%\n", what, v, a / 1000, b / 1000, (b - a) * 100 / a }'
  done
done
echo "ran on cpu$CPU"
exit $bad
