#!/usr/bin/env bash
# Not for the repository: what somebody tries by hand who did not write the program.
set -uo pipefail
here="$PWD/scripts/tester"
out="$PWD/target/tester"
fast="$PWD/target/release/cc-past"
mkdir -p "$out"
export PYTHONDONTWRITEBYTECODE=1
part() { printf '\n\n======== %s\n' "$*"; }

part "the program that people would use"
nproc; free -m | sed -n 2p
start=$SECONDS
cargo build --release --locked -q -p cc-past
echo "built in $((SECONDS - start)) s"; ls -l "$fast"

part "daily"
(cd "$here" && python3 t_daily.py 2>&1)

part "screens"
(cd "$here" && ZQ_BASE=1793340000000 ZQ_TZ=America/New_York python3 t_screens.py 7000..7012 --odd 2>&1) &
(cd "$here" && ZQ_AGENTS=120 ZQ_ROUNDS=45 ZQ_TOOLS=40 ZQ_TZ=Asia/Kathmandu python3 t_screens.py 8000..8003 2>&1) &
wait

part "the clock of the computer, without TZ"
python3 - <<'PY'
import sys
sys.path.insert(0, "scripts/tester")
from kit import *
world = World()
world.session("aaaa1111-0000-4000-8000-000000000001", File(moment("2026-12-01T20:00:00Z")).person(0).wrote(60, "m1", tokens=(1, 1, 1, 1, 1)))
link = os.readlink("/etc/localtime")
for zone in ("Asia/Tokyo", "America/New_York"):
    subprocess.run(["sudo", "ln", "-sf", f"/usr/share/zoneinfo/{zone}", "/etc/localtime"])
    code, out, err = world.ask("cost", TZ=None)
    print(" ", zone, [line for line in out.splitlines() if line.startswith("2026") or line.startswith("The day")])
subprocess.run(["sudo", "ln", "-sf", link, "/etc/localtime"])
for zone in ("Europe/Madird", "", "EST5EDT", "UTC+3", "<+0330>-3:30", ":Asia/Tokyo"):
    code, out, err = world.ask("cost", TZ=zone)
    print(f"  TZ={zone!r}", [line for line in out.splitlines() if line.startswith("2026") or line.startswith("The day")], err.strip()[:100])
PY

part "the table of prices of the README"
python3 - <<'PY'
import re, sys
sys.path.insert(0, "scripts/tester")
from kit import *
table = re.search(r"```toml\n(.*?)```", open("crates/cc-past/README.md").read(), re.S)[1]
world = World(table)
world.session("aaaa1111-0000-4000-8000-000000000001", File().person(0).wrote(1, "m1", tokens=(10**6,) * 5).wrote(2, "m2", HAIKU, (10**6,) * 5).wrote(3, "m3", "claude-fable-5-2", (10**6,) * 5).wrote(4, "m4", "claude-sonnet-5-6", (10**6,) * 5))
print([(g["key"], g["cost_usd"]) for g in world.json("cost", "--by", "model")])
PY

part "a session that goes on"
(cd "$here" && python3 t_live.py "$fast" 2>&1)

part "speed"
(cd "$here" && python3 t_speed.py "$fast" "$out/speed" 2>&1)

part "the shape that they measured"
mkdir -p "$out/big"
python3 "$here/oracle/big.py" "$out/big/projects" 200
du -sm "$out/big"
timed() { /usr/bin/time -f "%e s %M KB code %x" "$fast" "$@" --from "$out/big" --prices "$here/oracle/prices.toml" > "$out/o" 2> "$out/t"; echo "$*: $(tail -n 1 "$out/t")" | sed "s#$out#…#"; }
for turn in 1 2 3; do timed list; timed show 5f3c; timed cost --by agent; timed page 5f3c --out "$out/p.html"; timed compare 5f3c 5f3c; done

part "Ctrl-C"
"$fast" list --from "$out/big" > "$out/o" 2> "$out/t" & child=$!
sleep 0.1; kill -INT $child; wait $child; echo "a shell says $?, stdout has $(wc -c < "$out/o") bytes, stderr $(wc -c < "$out/t")"
"$fast" page 5f3c --from "$out/big" --out "$out/half.html" 2> "$out/t" & child=$!
sleep 0.1; kill -INT $child; wait $child; echo "page: a shell says $?, left behind: $(ls -A "$out" | grep -c half)"
python3 - "$fast" "$out/big" <<'PY'
import signal, subprocess, sys, time
child = subprocess.Popen([sys.argv[1], "list", "--from", sys.argv[2]], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
time.sleep(0.1)
child.send_signal(signal.SIGINT)
print("  whoever started it sees", child.wait())
PY

part "ten of them: 2 GB"
for n in 1 2 3 4 5 6 7 8 9; do cp -r "$out/big/projects/-home-ana-shop" "$out/big/projects/-home-ana-shop-$n"; done
du -sm "$out/big"
timed list; head -n 5 "$out/o"; timed cost --by agent; cat "$out/o"
