#!/bin/sh
set -eu
TC="${TOOLCHAIN:-$HOME/inq_v25}"
RUNS="${RUNS:-5}"
PIN="${PIN:-taskset -c 6,7}"
if ! $PIN true >/dev/null 2>&1; then PIN="taskset -c 0,1"; fi
if ! $PIN true >/dev/null 2>&1; then PIN=""; fi
OUT="${1:-neon-v2.5-results.txt}"
TMP="$(mktemp -d "${HOME}/.neon_v25.XXXXXX")"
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
  rc=0
  i=1
  while [ "$i" -le "$RUNS" ]; do
    r0="$(now_ms)"
    set +e
    $PIN "$TMP/$name.elf"
    rc=$?
    set -e
    r1="$(now_ms)"
    times="${times} $((r1 - r0))"
    i=$((i + 1))
  done
  med="$(printf '%s\n' $times | sort -n | awk 'NR==3{print $1}')"
  if [ -z "$med" ]; then
    med="$(printf '%s\n' $times | sort -n | tail -n 1)"
  fi
  st="rc=$rc(exp=$expect)"
  if [ "$rc" -eq "$expect" ]; then
    st="ok($rc)"
  fi
  printf "%-20s %8d %8d %8d  %s\n" "$name" "$comp_ms" "$med" "$sz" "$st"
}

{
  echo "Phoenix Test Suite Neon v2.5"
  echo "$(date)"
  echo "toolchain: $TC  runs: $RUNS  cores: ${PIN:-auto}"
  echo "grid: 400x300 max_iter=200  mode: register-resident v16..v29"
  echo ""
  printf "%-20s %8s %8s %8s  %s\n" "variant" "comp_ms" "run_ms" "size_B" "verify"
  run_one "mandel_scalar_f64" "./mandel_scalar_f64.inq" 105
  run_one "mandel_scalar_f32" "./mandel_scalar_f32.inq" 129
  run_one "mandel_f64x2_vr" "./mandel_f64x2_vr.inq" 105
  run_one "mandel_f32x4_vr" "./mandel_f32x4_vr.inq" 129
  run_one "mandel_f64x2_2t" "./mandel_f64x2_2t.inq" 105
  run_one "mandel_f32x4_2t" "./mandel_f32x4_2t.inq" 129
} | tee "$OUT"

if [ -d /storage/emulated/0/Download ]; then
  cp "$OUT" /storage/emulated/0/Download/neon-v2.5-results.txt 2>/dev/null || true
fi
