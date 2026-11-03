#!/bin/bash
cd /a/wtd/wtd || exit 1
source ./setup_env.sh >/dev/null 2>&1
OUT=/a/wtd/.shahin_tmp/suite2
names=$(cargo metadata --format-version 1 --no-deps 2>/dev/null | python -c "
import json,sys
m=json.load(sys.stdin)
for t in m['packages'][0]['targets']:
    if 'test' in t['kind']:
        print(t['name'])
" | sort)
echo "$names" | wc -l > $OUT/count.txt
for n in $names; do
  if [ "$n" = "quality_million_fuzz" ]; then echo "SKIPPED (long fuzz target)" > $OUT/$n.log; continue; fi
  cargo test --no-fail-fast --test "$n" > $OUT/$n.log 2>&1
  r=$(grep -a "^test result" $OUT/$n.log | head -1)
  echo "$n :: ${r:-NO-RESULT}" >> $OUT/summary.txt
done
echo DONE >> $OUT/summary.txt
