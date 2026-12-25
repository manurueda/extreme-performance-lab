#!/usr/bin/env python3
"""Tells the stack how this machine and this lab are: it asks our programs, and sends numbers and nothing else.

    python3 deploy/feed.py --lab .                until Ctrl-C
    python3 deploy/feed.py --lab . --run last     the trace of a run that has ended, once

Claude Code sends its own telemetry. This adds what it does not know: processors, memory, builds, agents that are alive
and tasks that were accepted. What cannot be asked is not sent, so its panel says nothing and not zero.

- The machine: `cc-host watch`.
- Builds: `cc-resources status --json`.
- Agents: the events of the runs that are going on, in `data/runs/` of the lab.
- Tasks: the `run.json` that appear there after this begins, only those with the real provider.
- The trace of a run: `cc-report run --json`. It is only sent if somebody asks, because reading a run takes this computer
  from whatever is being measured. Sending it twice does not make two.

It needs nothing but Python, and only talks to this computer unless you say another address.
"""

import argparse
import datetime
import hashlib
import json
import os
import pathlib
import shutil
import subprocess
import sys
import threading
import time
import urllib.error
import urllib.request

# A run that says nothing for this long is not going on, whatever it said last.
QUIET_S = 900
# The most that is read of one file each time.
AT_ONCE = 16 << 20
GAUGES = {
    "cpu": ("cc_lab.host.cpu_ratio", ""),
    "gpu": ("cc_lab.host.gpu_ratio", ""),
    "memory_used_bytes": ("cc_lab.host.memory_used", "By"),
    "swap_used_bytes": ("cc_lab.host.swap_used", "By"),
}


class Machine:
    """The last thing that `cc-host watch` said."""

    def __init__(self, program, home, every):
        self.sample, self.when = {}, 0.0
        command = [program, "--lab", str(home), "watch", "--every-ms", str(int(every * 1000))]
        self.child = subprocess.Popen(command, stdout=subprocess.PIPE, stdin=subprocess.DEVNULL)
        threading.Thread(target=self.listen, daemon=True).start()

    def listen(self):
        for line in self.child.stdout:
            try:
                event = json.loads(line)
            except ValueError:
                continue
            if event.get("kind") == "host_sample":
                self.sample, self.when = event, time.monotonic()

    def metrics(self, every):
        # What is old says nothing about now.
        if time.monotonic() - self.when > 5 * every:
            return []
        known = [(name, unit, self.sample.get(field)) for field, (name, unit) in GAUGES.items()]
        return [gauge(name, unit, value) for name, unit, value in known if value is not None]

    def stop(self):
        self.child.terminate()
        self.child.wait()


class Runs:
    """What the folder with the runs says: who is alive now, and what has ended since we began."""

    def __init__(self, folder):
        self.folder, self.since = folder, time.time()
        self.going, self.seen, self.tasks, self.cost = {}, set(), {}, 0.0

    def look(self):
        try:
            folders = [one for one in os.scandir(self.folder) if one.is_dir()]
        except FileNotFoundError:
            return
        for folder in folders:
            record = pathlib.Path(folder.path, "run.json")
            if folder.name in self.seen:
                continue
            try:
                ended = record.stat().st_mtime
            except FileNotFoundError:
                self.follow(pathlib.Path(folder.path, "events.jsonl"))
                continue
            self.going.pop(folder.name, None)
            if ended >= self.since and not self.count(record):
                continue
            self.seen.add(folder.name)

    def count(self, record):
        try:
            run = json.loads(record.read_text(encoding="utf-8"))
            outcome = run["outcome"]["is"]
        except (OSError, ValueError, KeyError, TypeError):
            return False
        if run.get("dataset") == "real" and run.get("task"):
            self.tasks[outcome] = self.tasks.get(outcome, 0) + 1
            cost = run.get("cost_usd") or {}
            self.cost += cost.get("known") or (cost.get("estimated") or {}).get("value") or 0.0
        return True

    def follow(self, path):
        """Reads what is new in the events of a run that has not ended."""
        try:
            if time.time() - path.stat().st_mtime > QUIET_S:
                self.going.pop(path.parent.name, None)
                return
            run = self.going.setdefault(path.parent.name, {"at": 0, "agents": {}})
            with path.open("rb") as file:
                file.seek(run["at"])
                new = file.read(AT_ONCE)
        except FileNotFoundError:
            return
        whole = new.rfind(b"\n") + 1
        if not whole and len(new) == AT_ONCE:
            whole = len(new)
        run["at"] += whole
        for line in new[:whole].splitlines():
            try:
                event = json.loads(line)
                kind = event["kind"]
            except (ValueError, KeyError, TypeError):
                continue
            # Several sources say the same. Whoever has ended does not begin again because the slowest one says so.
            if kind == "agent_started" and event.get("agent_id"):
                run["agents"].setdefault(event["agent_id"], True)
            elif kind == "agent_finished" and event.get("agent_id"):
                run["agents"][event["agent_id"]] = False
            elif kind == "prompt_sent":
                run["agents"]["main"] = True
            elif kind in ("first_delivery", "run_finished"):
                run["agents"]["main"] = False

    def metrics(self, began):
        alive = sum(sum(run["agents"].values()) for run in self.going.values())
        out = [gauge("cc_lab.agents.active", "", alive)]
        if self.tasks:
            ended = [({"outcome": outcome}, count) for outcome, count in sorted(self.tasks.items())]
            out += [total("cc_lab.tasks", "", ended, began), total("cc_lab.tasks.cost_usd", "", [({}, self.cost)], began)]
        return out


def builds(program, home):
    """What the `cc-resources` of this lab says, if it is there and somebody has started it."""
    command = [program, "--lab", str(home), "status", "--json"]
    try:
        said = subprocess.run(command, capture_output=True, timeout=5, check=True).stdout
        status = json.loads(said)
        waiting, totals = status["waiting"], status["totals"]
        began = time.time() - status["up_s"]
        return [
            gauge("cc_lab.builds.active", "", len(status["active"])),
            gauge("cc_lab.builds.waiting", "", len(waiting)),
            gauge("cc_lab.build.longest_wait", "s", max((one["for_s"] for one in waiting), default=0)),
            total("cc_lab.builds.granted", "", [({}, totals["granted"])], began),
            total("cc_lab.build.waited", "s", [({}, totals["waited_s"])], began),
        ]
    except (OSError, subprocess.SubprocessError, ValueError, KeyError, TypeError):
        return []


def nanoseconds(when):
    return str(int(when * 1e9))


def point(value, labels, **more):
    pairs = [{"key": key, "value": {"stringValue": text}} for key, text in labels.items()]
    return {"asDouble": float(value), "timeUnixNano": nanoseconds(time.time()), "attributes": pairs, **more}


def gauge(name, unit, value):
    return {"name": name, "unit": unit, "gauge": {"dataPoints": [point(value, {})]}}


def total(name, unit, values, began):
    points = [point(value, labels, startTimeUnixNano=nanoseconds(began)) for labels, value in values]
    return {"name": name, "unit": unit, "sum": {"aggregationTemporality": 2, "isMonotonic": True, "dataPoints": points}}


def spans(report):
    """What `cc-report` says of a run, as a trace: the run, its agents, and what each one did.

    Of a name only what cannot be of somebody goes: the model, and the tools that Claude Code itself brings. Whoever
    starts a build or writes a check gives it any name that they like, so theirs stays here."""
    run, view, started = report["run_id"], report["view"], report["started"]
    # Python before 3.11 does not read nine digits after the second.
    second = datetime.datetime.fromisoformat(started[:19] + "+00:00").timestamp()
    began = int(second) * 10**9 + int(float("0" + started[19:].rstrip("Z")) * 1e9)

    # The same run always has the same numbers.
    def number(size, *what):
        return hashlib.sha256("\0".join(map(str, ("cc-lab", run, *what))).encode()).hexdigest()[:size]

    def span(ids, parent, name, one, **more):
        says = {"cc_lab.run": run, "cc_lab.sure": one.get("sure", True), **more}
        made = {
            "traceId": number(32),
            "spanId": number(16, *ids),
            "name": f"cc_lab.{name}",
            "kind": 1,
            "startTimeUnixNano": str(began + int(one["begin_ms"] * 1e6)),
            "endTimeUnixNano": str(began + int(one["end_ms"] * 1e6)),
            "attributes": [{"key": key, "value": {"stringValue": str(text)}} for key, text in says.items()],
            "status": {"code": 2 if one.get("ok") is False else 0},
        }
        return {**made, "parentSpanId": number(16, *parent)} if parent else made

    def whose(who):
        return who["agent"] if isinstance(who, dict) else who

    whole = {"begin_ms": 0, "end_ms": view["length_ms"]}
    out = [span(["run"], None, "run", whole, **{"cc_lab.dataset": report["dataset"]})]
    for lane in view["lanes"]:
        who, above = whose(lane["who"]), lane["parent"]
        parent = ["agent", whose(above)] if above else ["run"]
        out.append(span(["agent", who], parent, "agent", lane, agent_id=who))
        for piece in lane["pieces"]:
            kind, name, more = piece["kind"], piece["name"], {"cc_lab.phase": piece["phase"]}
            if kind == "request":
                more["model"] = name
            elif kind == "tool":
                more["tool_name_safe"] = name if name.isalpha() else "of a server"
            out.append(span(["piece", piece["piece"]], ["agent", who], kind, piece, **more))
    return out


def trace(url, home, run):
    """Sends the trace of a run that has ended. Says why if it cannot."""
    try:
        command = ["cc-report", "--lab", str(home), "--json", "run", run]
        report = json.loads(subprocess.run(command, capture_output=True, timeout=300, check=True, text=True).stdout)
    except subprocess.CalledProcessError as problem:
        return problem.stderr.strip() or f"cc-report ended with {problem.returncode} and does not say why"
    except (OSError, subprocess.SubprocessError, ValueError) as problem:
        return f"cc-report does not say what there was in {run}: {problem}"
    if report["goes_on"] or not report["view"] or not report["started"]:
        return f"{report['run_id']} has not ended, or its events are not here any more"
    made = spans(report)
    try:
        send(url, "traces", "resourceSpans", "scopeSpans", {"spans": made})
    except OSError as problem:
        return f"{url} does not take it: {problem}"
    print(f"{len(made)} spans of {report['run_id']}, in the trace {made[0]['traceId']}")
    return None


def send(url, signal, outer, inner, what):
    who = {"attributes": [{"key": "service.name", "value": {"stringValue": "cc-lab"}}]}
    body = json.dumps({outer: [{"resource": who, inner: [what]}]}).encode()
    request = urllib.request.Request(f"{url}/v1/{signal}", body, {"Content-Type": "application/json"})
    urllib.request.urlopen(request, timeout=5).close()


def lab(said):
    """The lab that somebody means, as our programs find it."""
    named = said or os.environ.get("CC_LAB_HOME")
    if named:
        return pathlib.Path(named)
    here = pathlib.Path.cwd()
    return next((folder for folder in (here, *here.parents) if (folder / "lab.toml").is_file()), None)


def main():
    options = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    options.add_argument("--lab", help="the folder of the lab. Without it, CC_LAB_HOME or the nearest one with a lab.toml")
    options.add_argument("--to", default="http://127.0.0.1:4318", help="where the Collector is")
    options.add_argument("--every", type=float, default=5.0, help="how often, in seconds")
    options.add_argument("--run", help="send the trace of this run that has ended, or of the `last` one, and stop")
    said = options.parse_args()
    if not 0.1 <= said.every <= 60:
        options.error("--every goes from 0.1 to 60")
    home = lab(said.lab)
    if home is None:
        options.error("there is no lab here: say --lab FOLDER")
    if said.run:
        problem = trace(said.to, home, said.run)
        if problem:
            print(problem, file=sys.stderr)
        return 2 if problem else 0

    machine = None
    if host := shutil.which("cc-host"):
        machine = Machine(host, home, said.every)
    else:
        print("cc-host is not in the PATH, so nothing is said of the machine", file=sys.stderr)
    resources = shutil.which("cc-resources")
    if not resources:
        print("cc-resources is not in the PATH, so nothing is said of builds", file=sys.stderr)
    runs, began, down = Runs(home / "data/runs"), time.time(), False
    try:
        while True:
            runs.look()
            metrics = runs.metrics(began)
            metrics += machine.metrics(said.every) if machine else []
            metrics += builds(resources, home) if resources else []
            try:
                send(said.to, "metrics", "resourceMetrics", "scopeMetrics", {"metrics": metrics})
                if down:
                    print("it answers again", file=sys.stderr)
                down = False
            except (urllib.error.URLError, OSError) as problem:
                if not down:
                    print(f"{said.to} does not take it, and we go on trying: {problem}", file=sys.stderr)
                down = True
            time.sleep(said.every)
    except KeyboardInterrupt:
        return 130
    finally:
        if machine:
            machine.stop()


if __name__ == "__main__":
    sys.exit(main())
