#!/bin/bash
# Every test: the plain ones, then the network and picture ones in four parallel parts.
cd "$(dirname "$0")/.."
bin=$(cargo test --no-run 2>&1 | tee target/test-build.log | sed -n 's/.*Executable.*(\(.*\))/\1/p')
[ -n "$bin" ] || { grep -E '^error' -A8 target/test-build.log | head -60; exit 1; }
"$bin" 2>&1 | grep -E "panicked|FAILED|^test result"
"$bin" --ignored --list 2>/dev/null | sed -n 's/: test$//p' > target/ignored.txt
part() { # each test in its own process: the headless app wants a fresh one
  awk -v n="$1" 'NR%4==n' target/ignored.txt | while read -r t; do
    s=$SECONDS
    if "$bin" --exact "$t" --ignored --test-threads=1 > "target/part$1.log" 2>&1
    then echo "ok   $((SECONDS-s))s $t"
    else echo "FAIL $((SECONDS-s))s $t"; grep -A3 panicked "target/part$1.log" | head -6; fi
  done
}
for n in 0 1 2 3; do part $n & done; wait
