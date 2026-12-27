#!/bin/sh
# Blank each spare zero write, or put a brief memory write there, one spot at a
# time; time each against the untouched program. CPU=n picks the core.
cd "$(dirname "$0")" || exit 1
CPU=${CPU:-$(($(nproc) - 1))}
ROUNDS=${ROUNDS:-9}
taskset -c "$CPU" true || { echo "cannot use cpu$CPU"; exit 1; }
rm -rf v && mkdir v
chmod +x mandel fsum fsum32
: > v/list
for p in mandel fsum fsum32; do
  cp $p v/$p-base; cp $p v/$p-same
  echo "$p-base $p" >> v/list; echo "$p-same $p" >> v/list
done
while read -r p off; do
  cp $p v/$p-$off-drop
  printf '\037\040\003\325' | dd of=v/$p-$off-drop bs=1 seek=$off conv=notrunc 2>/dev/null
  cp $p v/$p-$off-write
  printf '\340\003\037\370' | dd of=v/$p-$off-write bs=1 seek=$off conv=notrunc 2>/dev/null
  echo "$p-$off-drop $p" >> v/list; echo "$p-$off-write $p" >> v/list
done < spots.txt
# every variant must give the answer of the untouched program
bad=0
while read -r v p; do
  $RUNNER ./v/$p-base < /dev/null; want=$?
  $RUNNER ./v/$v < /dev/null; got=$?
  [ $got = $want ] || { echo "CRASH OR WRONG $v: exit $got, expected $want"; bad=$((bad + 1)); }
done < v/list
echo "$(wc -l < v/list) builds, $bad crashed or wrong"
: > v/times
r=1
while [ $r -le $ROUNDS ]; do
  echo "round $r of $ROUNDS"
  if [ $((r % 2)) = 1 ]; then order=$(cut -d' ' -f1 v/list); else order=$(cut -d' ' -f1 v/list | sed '1!G;h;$!d'); fi
  for v in $order; do
    a=$(date +%s%N)
    for i in 1 2 3; do taskset -c "$CPU" $RUNNER ./v/$v < /dev/null; done
    b=$(date +%s%N)
    echo "$v $(( (b - a) / 3000 ))" >> v/times
  done
  r=$((r + 1))
done
mid() { grep "^$1 " v/times | cut -d' ' -f2 | sort -n | sed -n "$(((ROUNDS + 1) / 2))p"; }
{
  echo "cpu$CPU, $ROUNDS rounds; change in tenths of a percent against the untouched program"
  while read -r v p; do
    base=$(mid $p-base); t=$(mid $v)
    echo "$v $((t / 1000)) ms $(( (t - base) * 1000 / base ))"
  done < v/list
  echo "rows ending -same are identical copies: their change is the noise"
} | tee results.txt
[ $bad = 0 ]
