#!/usr/bin/env bash
set -uo pipefail
python3 scripts/probe_last.py 2>&1

echo
echo "#### WHAT THE TESTS DO NOT NOTICE"
tools="${RUNNER_TEMP:?}/mutants"
mkdir -p "$tools"
curl -sSfL -o "$tools/tool.tar.gz" https://github.com/sourcefrog/cargo-mutants/releases/download/v27.1.0/cargo-mutants-x86_64-unknown-linux-gnu.tar.gz
echo "dfe6dc37d0342c891d2829b5a695aa57c2d0edecef7e7d0399a30cc6e206411e  $tools/tool.tar.gz" | sha256sum -c || exit 0
tar xzf "$tools/tool.tar.gz" -C "$tools"
bin="$(dirname "$(find "$tools" -type f -name cargo-mutants | head -1)")"
export PATH="$bin:$PATH" CARGO_INCREMENTAL=1 CARGO_PROFILE_DEV_DEBUG=0 CARGO_TERM_COLOR=never
cargo mutants --version
for it in path detail cost choose session track line folder money names when summary page tell cli; do
  echo "$it $(cargo mutants -p cc-past --list -f "crates/cc-past/src/$it.rs" | wc -l)"
done
end=$((SECONDS + 1300))
try() {
  local out="$tools/$1"; shift
  local left=$((end - SECONDS))
  [ "$left" -gt 60 ] || { echo "no time left for: $*"; return; }
  local files=(); for it in "$@"; do files+=(-f "crates/cc-past/src/$it.rs"); done
  mkdir -p "$out"
  timeout "$left" cargo mutants -p cc-past --test-tool nextest --baseline skip --timeout 40 -j 2 --no-shuffle --colors never -o "$out" "${files[@]}" > "$out/said.txt" 2>&1
  echo "== $*: $(tail -1 "$out/said.txt" | cut -c1-300)"
  for kind in caught missed timeout unviable; do echo "$kind $(wc -l < "$out/mutants.out/$kind.txt")"; done
  sed 's/^/MISSED /' "$out/mutants.out/missed.txt"
  sed 's/^/TIMEOUT /' "$out/mutants.out/timeout.txt"
}
try one path detail cost choose
try two session track folder
try three line money names when summary
try four page tell cli
