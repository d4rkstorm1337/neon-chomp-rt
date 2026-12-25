#!/usr/bin/env bash
# Benchmark hors écran reproductible de NEON CHOMP RT.
# Usage : scripts/benchmark.sh [chemin/vers/binaire]
# Produit docs/benchmarks/resultats.tsv + un journal par cas.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
BIN="${1:-${BIN:-$ROOT/target/release/neon-chomp-rt}}"
OUT="$ROOT/docs/benchmarks"
mkdir -p "$OUT/logs"
export MANGOHUD=0
TSV="$OUT/resultats.tsv"
printf "cas\tlargeur\theuteur\tqualite\techelle_pct\trendu_w\trendu_h\tframes\tcpu_fps\tcpu_ms\tgpu_ms\tgpu_fps\tsortie_gpu_w\tsortie_gpu_h\tsortie_gpu_hz\tgpu\n" > "$TSV"

run_case() {
  local name="$1" w="$2" h="$3" q="$4" frames="$5" warmup="$6"; shift 6
  local log="$OUT/logs/$name.log"
  "$BIN" --headless --start --autoplay --width "$w" --height "$h" --quality "$q" \
    --warmup "$warmup" --frames "$frames" "$@" > "$log" 2>&1
  local qline cpu_line gpu_line ratio_line
  qline=$(grep '^Qualité' "$log" | head -1)
  local scale render
  scale=$(echo "$qline" | sed -n 's/.*échelle \([0-9]*\) % · \([0-9]*\)x\([0-9]*\) interne.*/\1/p')
  render_w=$(echo "$qline" | sed -n 's/.*échelle [0-9]* % · \([0-9]*\)x\([0-9]*\) interne.*/\1/p')
  render_h=$(echo "$qline" | sed -n 's/.*échelle [0-9]* % · \([0-9]*\)x\([0-9]*\) interne.*/\2/p')
  cpu_fps=$(grep 'Débit CPU' "$log" | sed -n 's/.*: \([0-9.]*\) images\/s.*/\1/p')
  cpu_ms=$(grep 'Débit CPU' "$log" | sed -n 's/.*(\([0-9.]*\) ms\/frame).*/\1/p')
  gpu_ms=$(grep 'Temps GPU' "$log" | sed -n 's/.*: \([0-9.]*\) ms en moyenne.*/\1/p')
  gpu_fps=$(grep 'Temps GPU' "$log" | sed -n 's/.*→ \([0-9.]*\) images\/s.*/\1/p')
  local gpu_name
  gpu_name=$(grep '^GPU' "$log" | sed -n 's/^GPU *: //p')
  # Résolution de sortie d'après la ligne Qualité (après la flèche).
  local ow oh
  ow=$(echo "$qline" | sed -n 's/.*→ \([0-9]*\)x\([0-9]*\)).*/\1/p')
  oh=$(echo "$qline" | sed -n 's/.*→ \([0-9]*\)x\([0-9]*\)).*/\2/p')
  printf "%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n" \
    "$name" "$w" "$h" "$q" "$scale" "$render_w" "$render_h" "$frames" "$cpu_fps" "$cpu_ms" "$gpu_ms" "$gpu_fps" "$ow" "$oh" "$h" "$gpu_name" >> "$TSV"
  printf "%-30s %-28s %6s fps CPU  %7s ms GPU  %6s fps GPU\n" "$name" "$qline" "$cpu_fps" "$gpu_ms" "$gpu_fps"
}

run_case "1080p_performance" 1920 1080 performance 360 150
run_case "1080p_equilibre"   1920 1080 equilibre   300 150
run_case "1080p_ultra_ssaa"  1920 1080 ultra       240 150
run_case "1440p_equilibre"   2560 1440 equilibre   240 150
run_case "1440p_ultra_ssaa"  2560 1440 ultra       180 150
run_case "4k_equilibre"      3840 2160 equilibre   180 150
run_case "4k_ultra"          3840 2160 ultra       150 150
run_case "8k_performance"    7680 2160 performance 150 150
run_case "8k_equilibre"      7680 2160 equilibre   150 150
run_case "8k_ultra"          7680 2160 ultra       120 150
run_case "8k_ultra_natif"    7680 2160 ultra        80 150 --scale 1.0
run_case "8k_ultra_natif_poursuite" 7680 2160 ultra 80 150 --scale 1.0 --cam poursuite
