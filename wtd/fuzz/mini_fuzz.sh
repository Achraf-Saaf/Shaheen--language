#!/usr/bin/env bash
set -e

BIN="${SHAHIN_CMD:-./target/release/shahin}"
INPUTS_DIR="fuzz/inputs"
mkdir -p "$INPUTS_DIR"

for i in 1 2 3 4 5; do
  INPUT_FILE="$INPUTS_DIR/input${i}.shahin"
  if [ ! -f "$INPUT_FILE" ]; then
    case "$i" in
      1) echo 'متغير س = 1' > "$INPUT_FILE" ;;
      2) echo 'function f() { return 0 }' > "$INPUT_FILE" ;;
      3) echo '!!!' > "$INPUT_FILE" ;;
      4) echo 'دالة مُختبر' > "$INPUT_FILE" ;;
      5) echo '({ invalid syntax' > "$INPUT_FILE" ;;
    esac
  fi
  # Run and ignore failures to avoid failing CI on fuzzing, but capture logs
  "$BIN" "$INPUT_FILE" >"/tmp/fuzz_${i}.log" 2>"/tmp/fuzz_${i}.err" || true
done
exit 0
