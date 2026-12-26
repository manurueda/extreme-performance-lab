#!/usr/bin/env bash
# Not for the repository.
set -euo pipefail
RUSTDOCFLAGS="-D warnings -A rustdoc::private-intra-doc-links" \
  cargo doc -p cc-past --no-deps --document-private-items --locked 2>&1 | tail -n 5
mkdir -p crates/cc-past/examples
cat > crates/cc-past/examples/probe.rs <<'RS'
//! Reads.
fn main() {
    let from = std::env::args_os().nth(1).unwrap();
    let all = cc_past::read::Conversations::open(std::path::Path::new(&from)).unwrap();
    let (places, _) = all.places();
    for place in &places {
        let (session, problems) = all.read(place).unwrap();
        let sum = |of: fn(&cc_past::facts::Agent) -> usize| session.agents.iter().map(of).sum::<usize>();
        println!("agents {} marks {} requests {} calls {} broken {} problems {}", session.agents.len(),
            sum(|a| a.marks.len()), sum(|a| a.requests.len()), sum(|a| a.calls.len()), session.broken_lines, problems.len());
    }
}
RS
cargo build --release --locked -p cc-past --example probe 2>&1 | tail -n 1
python3 - <<'PY'
import json, os, time
CHUNK = 'xyzzy-said "é"\n'
WIDTH = len(json.dumps(CHUNK, ensure_ascii=False).encode()) - 2
def when(ms): return time.strftime("%Y-%m-%dT%H:%M:%S", time.gmtime(1796119200 + ms // 1000)) + ".%03dZ" % (ms % 1000)
def line(kind, ms, message, **more):
    common = {"type": kind, "uuid": f"u-{ms}", "timestamp": when(ms), "sessionId": "s", "cwd": "/home/ana/shop"}
    return json.dumps(common | {"message": message} | more, ensure_ascii=False, separators=(",", ":")) + "\n"
def write(path, turns, size, who="main"):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    usage = {"input_tokens": 10, "output_tokens": 200, "cache_read_input_tokens": 20000}
    ms = 0
    with open(path, "w") as out:
        out.write(line("user", 0, {"role": "user", "content": CHUNK}, promptSource="typed"))
        for turn in range(turns):
            call = f"toolu_{who}_{turn}"
            use = {"type": "tool_use", "id": call, "name": "Bash", "input": {"command": "x"}}
            out.write(line("assistant", ms + 700, {"id": f"msg_{who}_{turn}", "model": "claude-opus-5-6", "content": [use], "usage": usage}))
            out.write(line("user", ms + 1000, {"role": "user", "content": [{"type": "tool_result", "tool_use_id": call, "content": CHUNK * (size // WIDTH)}]}))
            ms += 1000
    if "agent-" not in path: print(path, os.path.getsize(path) // 10**6, "MB", turns * 2 + 1, "lines")
def shape(name): return f"target/probe/{name}/p/{name}.jsonl"
write(shape("some_kb"), 23_500, 8_000)
write(shape("small"), 290_000, 130)
write(shape("five_mb"), 40, 5_000_000)
write(shape("spread"), 10, 100)
for n in range(150): write(f"target/probe/spread/p/spread/subagents/agent-a{n}.jsonl", 1_933, 130, f"a{n}") if n else None
PY
python3 - <<'PY'
import os, time
P = "target/release/examples/probe"
for shape in ("some_kb", "small", "five_mb", "spread"):
    for _ in range(3):
        started = time.monotonic()
        child = os.posix_spawn(P, [P, f"target/probe/{shape}"], os.environ)
        _, status, used = os.wait4(child, 0)
        print(f"{shape:8} {time.monotonic() - started:5.2f} s {used.ru_maxrss * 1024 / 1e6:5.0f} MB code {os.waitstatus_to_exitcode(status)}", flush=True)
PY
