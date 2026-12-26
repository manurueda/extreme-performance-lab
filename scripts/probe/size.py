"""How long cc-past takes and how much memory it needs, with 200 MiB in several shapes."""

import json
import os
import pathlib
import resource
import subprocess
import sys
import tempfile
import time

from world import BASE, World, about, at

PROGRAM = sys.argv[-1]
SIZE = 200 << 20
USAGE = '"usage":{"input_tokens":12,"output_tokens":340,"cache_read_input_tokens":18000,"cache_creation_input_tokens":900,"cache_creation":{"ephemeral_5m_input_tokens":400,"ephemeral_1h_input_tokens":500}}'
HEAD = '"sessionId":"big","cwd":"/home/ana/shop","isSidechain":false,"version":"2.1.358","gitBranch":"main"'


def person(ms):
    return f'{{"type":"user","uuid":"p{ms}","timestamp":"{at(ms)}",{HEAD},"promptSource":"typed","message":{{"role":"user","content":"go"}}}}\n'


def pair(n, ms, pad):
    """A use of a tool and its result."""
    return (f'{{"type":"assistant","uuid":"a{n}","timestamp":"{at(ms)}",{HEAD},"effort":"medium","message":{{"id":"msg_{n}","role":"assistant","model":"claude-opus-5-6","content":[{{"type":"tool_use","id":"toolu_{n}","name":"Bash","input":{{"command":"ls"}}}}],"stop_reason":"tool_use",{USAGE}}}}}\n'
            f'{{"type":"user","uuid":"r{n}","timestamp":"{at(ms + 400)}",{HEAD},"message":{{"role":"user","content":[{{"type":"tool_result","tool_use_id":"toolu_{n}","content":"{pad}"}}]}},"toolUseResult":{{"stdout":"{pad}"}}}}\n')


def fill(path, size, pad, first=0, every=1000, start=0, main=True):
    """A file of this size. Gives how many pairs there are."""
    path.parent.mkdir(parents=True, exist_ok=True)
    pad = ("some \\\"words\\\" of a file\\n" * (pad // 24 + 1))[:pad].rstrip("\\")
    n = first
    with path.open("w") as out:
        written = out.write(person(start) if main else person(start).replace('"promptSource":"typed",', ""))
        while written < size:
            if main and (n - first) % 200 == 199:
                written += out.write(person(start + (n - first) * every + 900))
            written += out.write(pair(n, start + (n - first) * every, pad))
            n += 1
    return n - first


def measure(world, *arguments, cold=False):
    if cold:
        subprocess.run("sync; echo 3 | sudo tee /proc/sys/vm/drop_caches > /dev/null", shell=True, check=False)
    env = {"HOME": str(world.root / "home"), "TZ": "UTC", "CC_LAB_HOME": str(world.root / "lab")}
    began = time.perf_counter()
    child = subprocess.Popen([PROGRAM, *map(str, arguments)], env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    out = child.stdout.read()
    _, status, used = os.wait4(child.pid, 0)
    took = time.perf_counter() - began
    child.returncode = os.waitstatus_to_exitcode(status)
    print(f"  {'cold ' if cold else ''}{' '.join(map(str, arguments))[:60]:<62} {took:6.2f} s  {used.ru_maxrss / 1024:7.1f} MiB  {len(out):>9} bytes  code {child.returncode}", flush=True)


def shape(name, make):
    world = World(tempfile.gettempdir() + "/size")
    folder = world.projects / "-home-ana-shop"
    said = make(folder)
    whole = sum(path.stat().st_size for path in folder.rglob("*") if path.is_file())
    print(f"\n{name}: {whole / (1 << 20):.0f} MiB, {said}")
    measure(world, "list", cold=True)
    measure(world, "list")
    measure(world, "show", "big")
    measure(world, "show", "big", "--json")
    measure(world, "cost", "--by", "model")
    measure(world, "page", "big", "--out", world.root / "page.html")
    print(f"  page: {(world.root / 'page.html').stat().st_size / 1024:.0f} KiB")


def one(pad):
    return lambda folder: f"{fill(folder / 'big.jsonl', SIZE, pad)} pairs in one file"


def crew(agents, size, pad):
    def make(folder):
        n = fill(folder / "big.jsonl", 20 << 20, pad)
        for number in range(agents):
            path = folder / "big/subagents" / f"agent-{number:06x}.jsonl"
            n += fill(path, size, pad, first=10_000_000 * (number + 1), start=number * 5000, main=False)
            path.with_suffix(".meta.json").write_text(json.dumps(about("Explore", f"Task {number}", f"t{number}")))
        return f"{n} pairs in {agents} agents and the main one"
    return make


if __name__ == "__main__":
    print(f"{os.cpu_count()} processors")
    shape("One file, lines of 3 KB", one(1500))
    shape("One file, short lines", one(20))
    shape("One file, lines of 5 MB", one(2_500_000))
    shape("150 agents, lines of 3 KB", crew(150, (180 << 20) // 150, 1500))
    shape("40 agents, lines of 5 MB", crew(36, 5 << 20, 2_500_000))
