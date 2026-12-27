#!/bin/sh
# The best spots stacked together, timed against the untouched program.
# CPU=n picks the core.
cd "$(dirname "$0")" || exit 1
CPU=${CPU:-$(($(nproc) - 1))}
ROUNDS=${ROUNDS:-15}
taskset -c "$CPU" true || { echo "cannot use cpu$CPU"; exit 1; }
rm -rf v && mkdir v
chmod +x mandel fsum32
: > v/list
for p in fsum32 mandel; do
  for n in base same same2; do cp $p v/$p-$n; echo "$p-$n $p" >> v/list; done
done
while read -r p name changes; do
  cp $p v/$p-$name
  for c in $changes; do
    off=${c%:*}
    if [ "${c#*:}" = drop ]; then bytes='\037\040\003\325'; else bytes='\340\003\037\370'; fi
    printf "$bytes" | dd of=v/$p-$name bs=1 seek=$off conv=notrunc 2>/dev/null
  done
  echo "$p-$name $p" >> v/list
done < combos.txt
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
  while read -r v p; do
    base=$(mid $p-base); t=$(mid $v)
    d=$(( (t - base) * 1000 / base )); s=+
    [ $d -lt 0 ] && { s=-; d=$((-d)); }
    echo "$v $((t / 1000))ms $s$((d / 10)).$((d % 10))%"
  done < v/list
  echo "same, same2 = identical copies (noise)"
  echo "ran on cpu$CPU"
} | tee results.txt
[ $bad = 0 ]
