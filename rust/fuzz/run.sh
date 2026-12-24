#!/bin/sh
# Run every fuzz target for SECONDS each (default 60), or only those named:
#   sh rust/fuzz/run.sh 300 markdown packs
# New inputs go to corpus/<target>, beside the seeds kept in seeds/<target>;
# a crash is written to artifacts/<target> and stops the script (#38).
# Needs a nightly toolchain and cargo-fuzz; TOOLCHAIN picks another nightly.
set -eu
cd "$(dirname "$0")"
seconds=${1:-60}
[ $# -gt 0 ] && shift
targets=${*:-markdown stylesheets config baseline sarif waivers packs manifests}
for t in $targets; do
  mkdir -p "corpus/$t"
  echo "== $t, ${seconds}s"
  cargo "+${TOOLCHAIN:-nightly}" fuzz run "$t" "corpus/$t" "seeds/$t" -- \
    -max_total_time="$seconds" -timeout=20 -rss_limit_mb=4096 -max_len=8192 -print_final_stats=1
done
