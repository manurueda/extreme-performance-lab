#!/usr/bin/env bash
set -uo pipefail
for it in cases more last four five six; do
  echo "######## $it"
  python3 "scripts/probe_$it.py" 2>&1
done
echo "######## people"
python3 - <<'PY'
import runpy, sys, io, contextlib
sys.argv = ["probe_people.py"]
said = io.StringIO()
with contextlib.redirect_stdout(said):
    runpy.run_path("scripts/probe_people.py")
import base64, gzip, pathlib
for line in said.getvalue().splitlines():
    if line.startswith("PAGE"):
        name, data = line.split(" ", 1)
        pathlib.Path(f"/tmp/{name}.html").write_bytes(gzip.decompress(base64.b64decode(data)))
    else:
        print(line)
PY
echo "######## look"
python3 scripts/probe_look.py twelve /tmp/PAGE12.html 1100
python3 scripts/probe_look.py days /tmp/days.html 1100
echo "######## BIG"
cargo --config .github/cargo.toml build --release -p cc-past --locked 2>&1 | tail -1
python3 scripts/probe_big.py 2>&1
echo "######## THE FIRST FIVE MINUTES"
cargo --config .github/cargo.toml build --workspace --bins --locked 2>&1 | tail -1
PATH="$PWD/target/debug:$PATH" python3 scripts/first_minutes.py > /tmp/minutes.txt 2>&1; echo "first_minutes.py ends with $?"
grep -E '^(\$|--|WRONG|cc-past|[0-9]+ commands)' /tmp/minutes.txt
PATH="$PWD/target/debug:$PATH" python3 scripts/check_commands.py | tail -5
python3 scripts/check_docs.py | tail -3
