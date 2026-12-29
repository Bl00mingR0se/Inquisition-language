#!/bin/sh
set -eu
TC="${TOOLCHAIN:-$HOME/inq_v25}"
RUNS="${RUNS:-5}"
PIN="${PIN:-taskset -c 6,7}"
if ! $PIN true >/dev/null 2>&1; then PIN="taskset -c 0,1"; fi
if ! $PIN true >/dev/null 2>&1; then PIN=""; fi
OUT="${1:-dense-v1-results.txt}"
TMP="$(mktemp -d "${HOME}/.dense_v1.XXXXXX")"
trap 'rm -rf "$TMP"' EXIT

now_ms() {
  date +%s%3N
}

run_one() {
  name="$1"
  src="$2"
  expect="$3"
  cp "$src" "$TC/in.inq"
  t0="$(now_ms)"
  (cd "$TC" && ./inq-arm64-checker >/dev/null && ./inq-arm64-lex >/dev/null && ./inq-arm64-parse >/dev/null && ./inq-arm64-emit >/dev/null)
  t1="$(now_ms)"
  comp_ms=$((t1 - t0))
  cp "$TC/out.elf" "$TMP/$name.elf"
  chmod +x "$TMP/$name.elf"
  sz="$(wc -c < "$TMP/$name.elf")"
  times=""
  max_kb=0
  rc=0
  i=1
  while [ "$i" -le "$RUNS" ]; do
    r0="$(now_ms)"
    kb=0
    if command -v python3 >/dev/null 2>&1; then
      out_line="$(python3 -c 'import subprocess, resource, time, sys
t0 = time.perf_counter()
p = subprocess.run((sys.argv[2].split() + [sys.argv[1]]) if sys.argv[2] else [sys.argv[1]])
t1 = time.perf_counter()
ru = resource.getrusage(resource.RUSAGE_CHILDREN)
print(f"{p.returncode} {int((t1-t0)*1000)} {ru.ru_maxrss}")' "$TMP/$name.elf" "$PIN")"
      rc="$(printf '%s' "$out_line" | awk '{print $1}')"
      dt="$(printf '%s' "$out_line" | awk '{print $2}')"
      kb="$(printf '%s' "$out_line" | awk '{print $3}')"
    else
      set +e
      $PIN "$TMP/$name.elf"
      rc=$?
      set -e
      r1="$(now_ms)"
      dt=$((r1 - r0))
    fi
    times="${times} ${dt}"
    if [ "$kb" -gt "$max_kb" ]; then
      max_kb="$kb"
    fi
    i=$((i + 1))
  done
  med="$(printf '%s
' $times | sort -n | awk 'NR==3{print $1}')"
  if [ -z "$med" ]; then
    med="$(printf '%s
' $times | sort -n | tail -n 1)"
  fi
  st="rc=$rc(exp=$expect)"
  if [ "$rc" -eq "$expect" ]; then
    st="ok($rc)"
  fi
  printf "%-18s %7d %7d %9d %7d  %s
" "$name" "$comp_ms" "$med" "$max_kb" "$sz" "$st"
}

{
  echo "Phoenix Dense Bench v1 (less RAM, more CPU)"
  echo "$(date)"
  echo "toolchain: $TC  runs: $RUNS  cores: ${PIN:-auto}"
  echo "Note: max_kb via python3 resource.getrusage(RUSAGE_CHILDREN) includes child peak RSS."
  echo ""
  printf "%-18s %7s %7s %9s %7s  %s
" "variant" "comp_ms" "run_ms" "run_KB" "size_B" "verify"
  run_one "sieve_flat" "./sieve_flat.inq" 79
  run_one "sieve_bit_seg" "./sieve_bit_seg.inq" 79
  echo ""
  run_one "mem_flat" "./mem_flat.inq" 219
  run_one "mem_l1_tile" "./mem_l1_tile.inq" 219
  run_one "mem_remat" "./mem_remat.inq" 219
} | tee "$OUT"

if [ -d /storage/emulated/0/Download ]; then
  cp "$OUT" /storage/emulated/0/Download/dense-v1-results.txt 2>/dev/null || true
fi
