#!/usr/bin/env bash
# Phase-4 baseline re-measurement (M0).
#
# Rebuilds the 33 CLI runs (default / --arena / --compare x 11 fixtures), the
# external library/LSP probe records, and regenerates d-verdict.tsv / d-diag.tsv.
#
# Usage (from the repo root, after `cargo build --bin shahin`):
#   bash docs/compiler/phase4-baseline/remeasure.sh
#
# Environment: the compiler must already be built (`cargo build --bin shahin`
# with setup_env.sh sourced in that build shell). TEMP/TMP must point at a
# writable directory or the compiler aborts with:
#   Cannot create temporary file in A:\Temp\: Permission denied
# NOTE: do *not* source setup_env.sh here. It prepends the w64devkit/MSVC bins
# to PATH and the w64devkit `bash` cannot run this script's array syntax.
set -eu
ROOT=/a/wtd/wtd
cd "$ROOT"
export TEMP='A:\wtd\test-tmp' TMP='A:\wtd\test-tmp'

bash .temp/phase4/run_cli.sh
bash .temp/phase4/run_probe.sh "$ROOT"
python docs/compiler/phase4-baseline/generate_baseline.py "$ROOT"

cd "$ROOT/docs/compiler/phase4-baseline"
sha256sum d-verdict.tsv d-diag.tsv >SHA256SUMS
cat SHA256SUMS
