#!/usr/bin/env bash
# What somebody who reviews cc-past tries by hand. It is not a part of the change.
set -uo pipefail
cd "$(dirname "$0")/.."
echo "##### scenes"
python3 scripts/probe/scenes2.py 2>&1
echo
echo "##### the real Claude Code"
cargo --config .github/cargo.toml build -p cc-sim --bins --locked 2>&1 | tail -1
(cd scripts/probe && timeout 200 python3 real.py both full talk resumed) 2>&1
(cd scripts/probe && timeout 260 python3 typed.py) 2>&1
echo
echo "##### by hand"
python3 scripts/probe/mutants.py 90 failed-never whole-is-nothing busy-is-total launch-never-given-up 2>&1
echo
echo "##### cargo-mutants"
tool=cargo-mutants-x86_64-unknown-linux-gnu.tar.gz
mkdir -p /tmp/tool && cd /tmp/tool
curl -sSfLO "https://github.com/sourcefrog/cargo-mutants/releases/download/v27.1.0/$tool"
echo "dfe6dc37d0342c891d2829b5a695aa57c2d0edecef7e7d0399a30cc6e206411e  $tool" | sha256sum -c - || exit 0
tar xzf "$tool"
tool="$(find /tmp/tool -type f -name cargo-mutants | head -1)"
cd - > /dev/null
files=()
for one in line track session folder path detail choose cost summary money names when cli; do
  files+=(--file "crates/cc-past/src/$one.rs")
done
"$tool" mutants --list -p cc-past "${files[@]}" | wc -l
timeout -s INT "${MUTANTS_S:-960}" "$tool" mutants -p cc-past "${files[@]}" -j 4 --test-tool nextest --baseline skip \
  --timeout 60 --shuffle --no-times --colors never -o /tmp/mutants --cargo-arg=--config=.github/cargo.toml --cargo-arg=--locked > /tmp/mutants.txt 2>&1
tail -5 /tmp/mutants.txt
for one in caught missed timeout unviable; do echo "== $one: $(wc -l < /tmp/mutants/mutants.out/$one.txt)"; done
sort /tmp/mutants/mutants.out/missed.txt
echo "== timeout"; cat /tmp/mutants/mutants.out/timeout.txt
