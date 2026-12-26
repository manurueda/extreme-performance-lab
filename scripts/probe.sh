#!/usr/bin/env bash
# Not for the repository: what a reviewer asks.
set -uo pipefail
export CARGO_TERM_COLOR=never CARGO_INCREMENTAL=1 CARGO_PROFILE_DEV_DEBUG=false
began=$SECONDS
PYTHONPATH=scripts python3 scripts/ask2.py
echo; echo "#### the page, next to one that is drawn apart"
python3 scripts/pages.py 126
echo "after $((SECONDS - began)) s"

echo; echo "#### small changes that a tool thinks of"
mkdir -p target/tools
curl -sSfL https://github.com/sourcefrog/cargo-mutants/releases/download/v27.1.0/cargo-mutants-x86_64-unknown-linux-gnu.tar.gz | tar -xz -C target/tools
PATH="$(dirname "$(find "$PWD/target/tools" -name cargo-mutants -type f | head -n 1)"):$PATH"
export PATH
files=()
for one in count.rs 'count/*.rs' read.rs 'read/*.rs' cli.rs 'cli/*.rs' tell.rs facts.rs; do files+=(--file "crates/cc-past/src/$one"); done
cargo mutants --version
cargo mutants --list -p cc-past "${files[@]}" > target/list.txt 2> target/list.err || tail -n 5 target/list.err
all="$(wc -l < target/list.txt)"
cut -d: -f1 target/list.txt | sort | uniq -c
shards=$(( (all + 99) / 100 ))
echo "$all changes, one of each $shards"
timeout --signal=INT 1080 cargo mutants --in-place -p cc-past "${files[@]}" --shard "0/$shards" --sharding round-robin --test-tool nextest \
  --baseline skip --timeout 60 --build-timeout 150 --colors never --no-times -o target/found \
  -- --locked -E 'package(cc-past) and not test(it_can_be_read_on_a_telephone) and not binary(large)' > target/mutants.txt 2>&1
echo "after $((SECONDS - began)) s"
tail -n 5 target/mutants.txt
cd target/found/mutants.out && wc -l caught.txt missed.txt timeout.txt unviable.txt && cat missed.txt timeout.txt
