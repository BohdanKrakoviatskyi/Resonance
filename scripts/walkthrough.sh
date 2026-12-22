#!/bin/bash
# Clicks through the interface without a window (needs network). Pictures: target/snapshots/walk-*.png
cd "$(dirname "$0")/.."
bin=$(cargo test --no-run 2>&1 | tee target/walk-build.log | sed -n 's/.*Executable.*(\(.*\))/\1/p')
[ -n "$bin" ] || { grep -E '^error' -A8 target/walk-build.log | head -40; exit 1; }
for t in ${@:-walk_search_and_playback walk_pages walk_player walk_library_and_settings}; do
  (RUST_BACKTRACE=1 "$bin" "$t" --ignored --test-threads=1 --nocapture > "target/$t.log" 2>&1
   echo "== $t"; grep -vE '^ +at .*(rustc|\.cargo)|^ +[0-9]+: (core|std|test|gpui)' "target/$t.log" | tail -25) &
done; wait
