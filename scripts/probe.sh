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
some() {
  local name="$1" least="$2" files=() one; shift 2
  for one in "$@"; do files+=(--file "crates/cc-past/src/$one"); done
  local all shards
  all="$(cargo mutants --list -p cc-past "${files[@]}" | wc -l)"
  shards=$(( (all + least - 1) / least ))
  echo "$name: $all changes, one of each $shards"
  timeout --signal=INT 720 cargo mutants --in-place -p cc-past "${files[@]}" --shard "0/$shards" --sharding round-robin --test-tool nextest \
    --baseline skip --timeout 60 --build-timeout 150 --colors never --no-times -o "target/found-$name" \
    -- --locked -E 'package(cc-past) and not test(it_can_be_read_on_a_telephone) and not binary(large)' > "target/mutants-$name.txt" 2>&1
  tail -n 1 "target/mutants-$name.txt"
  cat "target/found-$name/mutants.out/missed.txt"
  echo "after $((SECONDS - began)) s"
}
some page 75 page.rs 'page/*.rs'
some screens 45 'cli/screen.rs' 'cli/screen/*.rs' cli.rs cli/past.rs

echo; echo "#### centuries, as it is delivered"
git checkout --quiet crates
unset CARGO_PROFILE_DEV_DEBUG CARGO_INCREMENTAL
timeout 420 cargo --config .github/cargo.toml build --release --locked -p cc-past 2>&1 | tail -n 1
PATH="$PWD/target/release:$PATH" PYTHONPATH=scripts python3 -c 'import runpy, sys; sys.argv = ["ask2.py", "centuries"]; runpy.run_path("scripts/ask2.py", run_name="__main__")'
echo "after $((SECONDS - began)) s"
