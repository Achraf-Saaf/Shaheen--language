#!/usr/bin/env bash
# #119 — Gate NLL/borrow coverage over the G2 corpus (146 programs).
#
# For every corpus program this runs the real compiler with
# `--force --dump-gate-report` (so the terminal gate actually runs even when the
# legacy front end already refused) and records its verdict plus every coverage
# counter. The lowering-side ownership diagnostics visible in the same run are
# counted separately: they are the coverage the lowering currently provides and
# the gate must eventually match.
#
# Why `--force`: several corpus programs are refused before the ownership stage
# (legacy semantic errors, syntax gate). Without it the gate never runs and the
# row would say nothing about coverage. `--force` keeps the gate report and
# disables backend generation; the verdict is still the gate's own.
#
# Outputs (under OUT, default .temp/uni_parity/gate_cov/):
#   coverage.tsv     one row per program
#   raw/<name>.log   full compiler output
#
# Usage: bash docs/compiler/phase4-baseline/gate_coverage.sh [outdir]
#
# Baseline: docs/compiler/phase4-baseline/gate-coverage.tsv
# Analysis: docs/compiler/SH-UNIFICATION-01-PHASE4-GATE-CORPUS-COVERAGE.md
#
# Environment: run from a Git-bash shell WITHOUT setup_env.sh sourced (the
# w64devkit PATH breaks `find` mount paths; see remeasure.sh for the same trap).
set -u
ROOT=$(cd "$(dirname "$0")/../../.." && pwd) || exit 1
cd "$ROOT" || exit 1
export PATH=/usr/bin:/bin:/c/Windows/System32
export TEMP="${TEMP:-A:\\wtd\\test-tmp}"
export TMP="${TMP:-A:\\wtd\\test-tmp}"

OUT=${1:-$ROOT/.temp/uni_parity/gate_cov}
EXE=$ROOT/target/debug/shahin.exe
[ -x "$EXE" ] || { echo "missing $EXE (build first)" >&2; exit 1; }
# The corpus is the G2 set: every program under compiler/, src/stdlib/ and
# tests/ast_100/ (146 files). Derived here so the script needs no temp list.
NAMES=$(mktemp) || exit 1
trap 'rm -f "$NAMES"' EXIT
{ ls "$ROOT"/compiler/*.sha 2>/dev/null | xargs -n1 basename
  ls "$ROOT"/src/stdlib/*.sha 2>/dev/null | xargs -n1 basename
  ls "$ROOT"/tests/ast_100/*.sha 2>/dev/null | xargs -n1 basename
} | LC_ALL=C sort > "$NAMES"
[ -s "$NAMES" ] || { echo "corpus list is empty" >&2; exit 1; }
mkdir -p "$OUT/raw" || exit 1
TSV="$OUT/coverage.tsv"
printf 'name\treadable\tverdict\tnll_checked\tnll_uncovered\tnll_violation\tborrows_checked\tborrows_classified\tborrow_unresolved\tborrow_false_record\tborrow_false_promise\tuam_checked\tmoves_classified\tfalse_move\tfalse_copy\tlower_uam\tlower_borrow\texit\n' > "$TSV"

while IFS= read -r name; do
  f=$(find "$ROOT/compiler" "$ROOT/src/stdlib" "$ROOT/tests/ast_100" -name "$name" 2>/dev/null | head -1)
  if [ -z "$f" ]; then
    printf '%s\tMISSING\tMISSING\t0\t0\t0\t0\t0\t0\t0\t0\t0\t0\t0\t0\t0\t0\t-\n' "$name" >> "$TSV"
    continue
  fi
  log="$OUT/raw/${name%.sha}.log"
  timeout 180 "$EXE" --force --dump-gate-report "$f" > "$log" 2>&1
  code=$?
  verdict=$(grep -o 'GATE-REPORT\] verdict=[A-Za-z]*' "$log" | head -1 | cut -d= -f2)
  [ -n "$verdict" ] || verdict="NO-GATE"
  num() { grep -o "GATE-STATS\].*" "$log" | head -1 | tr ' ' '\n' | grep "^$1=" | head -1 | cut -d= -f2; }
  nll_checked=$(num nll_checked); nll_unc=$(num nll_uncovered); nll_vio=$(num nll_violation)
  bor_chk=$(num borrows_checked); bor_cls=$(num borrows_classified); bor_unr=$(num borrow_unresolved)
  bor_fr=$(num borrow_false_record); bor_fp=$(num borrow_false_promise)
  uam=$(num uam_checked); mov=$(num moves_classified); fm=$(num false_move); fc=$(num false_copy)
  for v in nll_checked nll_unc nll_vio bor_chk bor_cls bor_unr bor_fr bor_fp uam mov fm fc; do
    eval "[ -n \"\$$v\" ] || $v=0"
  done
  lower_uam=$(grep -c 'E30003' "$log")
  lower_borrow=$(grep -cE 'اقتراض|استعارة' "$log")
  printf '%s\tok\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' \
    "$name" "$verdict" "$nll_checked" "$nll_unc" "$nll_vio" "$bor_chk" "$bor_cls" \
    "$bor_unr" "$bor_fr" "$bor_fp" "$uam" "$mov" "$fm" "$fc" "$lower_uam" "$lower_borrow" "$code" >> "$TSV"
done < "$NAMES"

echo "rows=$(($(wc -l < "$TSV") - 1))"
cut -f3 "$TSV" | tail -n +2 | sort | uniq -c
