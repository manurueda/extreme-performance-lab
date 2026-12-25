#!/usr/bin/env python3
"""Checks a running stack from the outside: what Claude Code would send arrives, and what is of a person does not.

    docker compose -f deploy/compose.yaml up -d --wait
    python3 deploy/check.py

It sends invented telemetry, so run it on a stack that you will throw away (`docker compose down -v`), and not on the
one that you use. It ends with 0 if everything is as it should be, and says what is not.
"""

import contextlib
import json
import os
import pathlib
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.parse
import urllib.request

COLLECTOR = "http://127.0.0.1:4318"
HEALTH = "http://127.0.0.1:13133/"
JAEGER = "http://127.0.0.1:16686"
PROMETHEUS = "http://127.0.0.1:9090"
GRAFANA = "http://127.0.0.1:3000"
HERE = pathlib.Path(__file__).resolve().parent

# If this is found anywhere afterwards, something private went through.
SECRET = "planted-" + os.urandom(6).hex()
PERSONAL = {
    "user.id": SECRET,
    "user.email": f"{SECRET}@example.com",
    "user.account_uuid": SECRET,
    "user.account_id": SECRET,
    "organization.id": SECRET,
    "enduser.id": SECRET,
    "terminal.type": SECRET,
    "host.name": SECRET,
    "workspace.host_paths": f"/home/{SECRET}",
    "vcs.repository.name": SECRET,
}
CONTENT = {
    "user_prompt": SECRET,
    "prompt": SECRET,
    "response": SECRET,
    "response.model_output": SECRET,
    "new_context": SECRET,
    "system_prompt_preview": SECRET,
    "tool_input": SECRET,
    "tool_parameters": SECRET,
    "full_command": SECRET,
    "file_path": f"/home/{SECRET}/a.rs",
    "error": SECRET,
    "gen_ai.input.messages": SECRET,
    "gen_ai.tool.call.arguments": SECRET,
    "something_that_a_new_version_adds": SECRET,
}
problems = []


def ask(url, body=None):
    data = None if body is None else json.dumps(body).encode()
    request = urllib.request.Request(url, data, {"Content-Type": "application/json"})
    with urllib.request.urlopen(request, timeout=30) as answer:
        text = answer.read().decode()
    return json.loads(text) if text.strip() else {}


def wait(what, find, seconds=90):
    """Asks until there is an answer. Gives it back, or notes that it never came."""
    end = time.monotonic() + seconds
    last = "nothing came"
    while time.monotonic() < end:
        try:
            found = find()
            if found:
                print(f"ok    {what}")
                return found
        except (urllib.error.URLError, OSError, ValueError, KeyError, IndexError) as error:
            last = repr(error)
        time.sleep(1)
    expect(False, f"{what}: not in {seconds} s ({last})")
    return None


def expect(true, what):
    print(f"{'ok   ' if true else 'WRONG'} {what}")
    if not true:
        problems.append(what)


def attributes(pairs):
    def value(one):
        if isinstance(one, bool):
            return {"boolValue": one}
        if isinstance(one, int):
            return {"intValue": str(one)}
        if isinstance(one, float):
            return {"doubleValue": one}
        return {"stringValue": one}

    return [{"key": key, "value": value(one)} for key, one in pairs.items()]


def resource():
    return {"attributes": attributes({"service.name": "claude-code", "service.version": "0.0.0", **PERSONAL})}


def nanoseconds(ago=0.0):
    return str(int((time.time() - ago) * 1e9))


def trace(trace_id):
    """A turn with a request and a tool, as in https://code.claude.com/docs/en/monitoring-usage."""
    ids = [os.urandom(8).hex() for _ in range(3)]
    session = {"session.id": "s-1", **PERSONAL, **CONTENT}
    request = {"model": "claude-opus-5-6", "input_tokens": 100, "output_tokens": 50, "ttft_ms": 800, "duration_ms": 2800}
    spans = [
        ("claude_code.interaction", None, {"interaction.duration_ms": 3000}),
        ("claude_code.llm_request", 0, request),
        ("claude_code.tool", 0, {"tool_name_safe": "Bash", "duration_ms": 200}),
    ]
    made = []
    for number, (name, parent, more) in enumerate(spans):
        span = {
            "traceId": trace_id,
            "spanId": ids[number],
            "name": name,
            "kind": 1,
            "startTimeUnixNano": nanoseconds(3),
            "endTimeUnixNano": nanoseconds(1),
            "attributes": attributes({**session, **more}),
            "status": {"code": 2, "message": SECRET},
            "events": [{"name": "tool.output", "timeUnixNano": nanoseconds(2), "attributes": attributes({"output": SECRET})}],
        }
        if parent is not None:
            span["parentSpanId"] = ids[parent]
        made.append(span)
    return {"resourceSpans": [{"resource": resource(), "scopeSpans": [{"spans": made}]}]}


def logs(session):
    # The documents write most values as strings, so some of these are too.
    request = {
        "model": "claude-opus-5-6",
        "effort": "medium",
        "query_source": "sdk",
        "duration_ms": "2800",
        "ttft_ms": "800",
        "input_tokens": 100,
        "output_tokens": 50,
    }
    events = [
        ("api_request", request),
        ("api_request", {**request, "query_source": "quota_check"}),
        ("api_error", {"model": "claude-opus-5-6", "status_code": "529", "attempt": 11}),
        ("tool_result", {"tool_name": SECRET, "success": "true", "duration_ms": "200"}),
        ("subagent_completed", {"duration_ms": 1000}),
        ("compaction", {"trigger": "auto", "duration_ms": 1000}),
    ]
    records = [
        {
            "timeUnixNano": nanoseconds(),
            "body": {"stringValue": f"{name} {SECRET}"},
            "attributes": attributes({"event.name": name, "session.id": session, **PERSONAL, **CONTENT, **more}),
        }
        for name, more in events
    ]
    return {"resourceLogs": [{"resource": resource(), "scopeLogs": [{"logRecords": records}]}]}


def total(name, unit, points):
    """A sum of what is new since the last time, as Claude Code sends it."""
    return {
        "name": name,
        "unit": unit,
        "sum": {
            "aggregationTemporality": 1,
            "isMonotonic": True,
            "dataPoints": [
                {
                    "asDouble": float(value),
                    "startTimeUnixNano": nanoseconds(60),
                    "timeUnixNano": nanoseconds(),
                    "attributes": attributes(labels),
                }
                for labels, value in points
            ],
        },
    }


def claude_metrics(session):
    who = {"session.id": session, "model": "claude-opus-5-6", **PERSONAL}
    tokens = [({**who, "type": kind}, 100 * times) for times, kind in enumerate(TYPES, 1)]
    metrics = [
        total("claude_code.token.usage", "tokens", tokens),
        total("claude_code.cost.usage", "USD", [(who, 0.25)]),
        total("claude_code.session.count", "", [({**who, "start_type": "fresh"}, 1)]),
        total("claude_code.lines_of_code.count", "", [({**who, "type": "added"}, 10)]),
        total("claude_code.active_time.total", "s", [({**who, "type": "cli"}, 3)]),
    ]
    return {"resourceMetrics": [{"resource": resource(), "scopeMetrics": [{"metrics": metrics}]}]}


TYPES = ["input", "output", "cacheRead", "cacheCreation"]


RESOURCES = {
    "up_s": 60.0,
    "active": [{"ticket": 1, "for_s": 5.0}, {"ticket": 2, "for_s": 4.0}],
    "waiting": [{"ticket": 3, "for_s": 2.5}],
    "totals": {"granted": 3, "waited_s": 6.0},
}
HOST = {"v": 1, "kind": "host_sample", "cpu": 0.5, "gpu": 0.1, "memory_used_bytes": 2**34, "swap_used_bytes": 0}


def piece(number, kind, name, phase, **more):
    what = {"piece": number, "kind": kind, "name": name, "phase": phase}
    return {**what, "begin_ms": 100, "end_ms": 900, "sure": True, **more}


# What `cc-report --json run` says of a run with a subagent that builds. Whatever somebody could have named is a secret.
REPORT = {
    "run_id": "r-" + os.urandom(4).hex(),
    "dataset": "simulated",
    "goes_on": False,
    "started": time.strftime("%Y-%m-%dT%H:%M:%S", time.gmtime(time.time() - 60)) + ".123456789Z",
    "arm": SECRET,
    "view": {
        "length_ms": 1000.5,
        "lanes": [
            {
                "who": "main",
                "agent_type": None,
                "parent": None,
                "begin_ms": 0,
                "end_ms": 1000.5,
                "sure": True,
                "pieces": [
                    piece(1, "request", "claude-opus-5-6", "ttft"),
                    piece(2, "check", SECRET, "validation", ok=True),
                ],
            },
            {
                "who": {"agent": "a-1"},
                "agent_type": SECRET,
                "parent": "main",
                "begin_ms": 50,
                "end_ms": 950,
                "sure": False,
                "pieces": [
                    piece(3, "tool", "Bash", "tools"),
                    piece(4, "tool", f"mcp__{SECRET}__look", "mcp"),
                    piece(5, "build", f"cargo test {SECRET}", "build", ok=False),
                ],
            },
        ],
    },
}


@contextlib.contextmanager
def feeding():
    """`feed.py` with a lab that is made up, and programs that always answer the same."""
    with tempfile.TemporaryDirectory() as folder:
        folder = pathlib.Path(folder)
        programs, runs = folder / "bin", folder / "data/runs"
        programs.mkdir()
        for name, body in {
            "cc-host": f"while :; do echo '{json.dumps(HOST)}'; sleep 1; done",
            "cc-resources": f"echo '{json.dumps(RESOURCES)}'",
            "cc-report": f"echo '{json.dumps(REPORT)}'",
        }.items():
            (programs / name).write_text(f"#!/bin/sh\n{body}\n")
            (programs / name).chmod(0o755)
        # One run goes on, with the main agent and one of its two subagents.
        (runs / "r-1").mkdir(parents=True)
        events = [
            {"kind": "prompt_sent"},
            {"kind": "agent_started", "agent_id": "a", "source": "cli"},
            {"kind": "agent_started", "agent_id": "b", "source": "cli"},
            {"kind": "agent_finished", "agent_id": "a", "source": "hook"},
            {"kind": "agent_started", "agent_id": "a", "source": "otel"},
            {"kind": "note", "text": SECRET},
        ]
        (runs / "r-1/events.jsonl").write_text("".join(json.dumps(one) + "\n" for one in events) + '{"kind": "agent_st')
        path = f"{programs}{os.pathsep}{os.environ['PATH']}"
        command = [sys.executable, str(HERE / "feed.py"), "--lab", str(folder), "--every", "1"]
        child = subprocess.Popen(command, env={**os.environ, "PATH": path})
        try:
            wait("the feed says how many agents are alive", lambda: query("cc_lab_agents_active")[0][1] == 2)
            for number, (dataset, outcome) in enumerate(
                [("real", "accepted"), ("real", "accepted"), ("real", "rejected"), ("simulated", "accepted")], 2
            ):
                (runs / f"r-{number}").mkdir()
                record = {"dataset": dataset, "task": "EP-01", "outcome": {"is": outcome}, "cost_usd": {"known": 0.5}}
                (runs / f"r-{number}/run.json").write_text(json.dumps(record))
            # Twice, and it has to be there once.
            for _ in range(2):
                sent = subprocess.run([*command, "--run", "last"], env={**os.environ, "PATH": path})
                expect(sent.returncode == 0, "the feed sends the trace of a run")
            yield
        finally:
            child.terminate()
            child.wait()


def query(expression):
    answer = ask(f"{PROMETHEUS}/api/v1/query?" + urllib.parse.urlencode({"query": expression}))
    return [(one["metric"], float(one["value"][1])) for one in answer["data"]["result"]]


def check_arrival():
    trace_id = os.urandom(16).hex()
    ask(f"{COLLECTOR}/v1/traces", trace(trace_id))
    # Two sessions, and each one says everything only once: that is what `claude -p` does.
    for session in ("s-1", "s-2"):
        ask(f"{COLLECTOR}/v1/metrics", claude_metrics(session))
        ask(f"{COLLECTOR}/v1/logs", logs(session))

    def whole():
        found = ask(f"{JAEGER}/api/v3/traces/{trace_id}")
        text = json.dumps(found)
        return text if text.count('"spanId"') >= 3 else None

    text = wait("the trace is in Jaeger", whole) or ""
    expect(SECRET not in text, "nothing private is in the trace")
    for kept in ("claude_code.llm_request", "ttft_ms", "session.id", "service.version"):
        expect(kept in text, f"the trace has {kept}")

    for times, kind in enumerate(TYPES, 1):
        name = f'sum(claude_code_token_usage_tokens_total{{type="{kind}"}})'
        wait(f"both sessions are in the {kind} tokens", lambda: query(name)[0][1] == 200 * times)
    for name, value in {
        "claude_code_cost_usage_USD_total": 0.5,
        "claude_code_session_count_total": 2,
        "claude_code_lines_of_code_count_total": 20,
        "claude_code_active_time_seconds_total": 6,
        "cc_lab_request_ttft_seconds_count": 2,
        "cc_lab_request_ttft_seconds_sum": 1.6,
        "cc_lab_request_duration_seconds_sum": 5.6,
        "cc_lab_request_generation_seconds_total": 4,
        "cc_lab_request_output_tokens_total": 100,
        "cc_lab_requests_total": 2,
        "cc_lab_request_errors_total": 2,
        "cc_lab_tool_duration_seconds_count": 2,
        "cc_lab_subagents_finished_total": 2,
        "cc_lab_compactions_total": 2,
    }.items():
        wait(f"{name} is {value}", lambda: abs(query(f"sum({name})")[0][1] - value) < 1e-6)
    wait(
        "what is said only once counts as an increase",
        lambda: query("sum(increase(claude_code_cost_usage_USD_total[10m]))")[0][1] > 0,
    )


def check_builds():
    """A build of a run is in Jaeger, under the agent that asked for it."""
    where = {"service": "cc-lab", "operation": "cc_lab.build", "tags": json.dumps({"cc_lab.run": REPORT["run_id"]})}

    def whole():
        found = ask(f"{JAEGER}/api/traces?" + urllib.parse.urlencode({**where, "lookback": "1h", "limit": 20}))["data"]
        return found if sum(len(one["spans"]) for one in found) >= 8 else None

    found = wait("the build of a run is in Jaeger", whole) or []
    expect(len(found) == 1 and len(found[0]["spans"]) == 8, "a run that is sent twice is there once")
    expect(SECRET not in json.dumps(found), "no name of a build, a check, a server or an agent is there")
    if found:
        spans = {one["spanID"]: one for one in found[0]["spans"]}
        build = next(one for one in spans.values() if one["operationName"] == "cc_lab.build")
        above = [spans[one["spanID"]] for one in build["references"]]
        tags = {one["key"]: one["value"] for agent in above for one in agent["tags"]}
        expect(tags.get("agent_id") == "a-1", "it is under the agent that asked for it")
        expect(build["duration"] == 800_000, "it takes as long as it took")


def check_feed():
    for name, value in {
        'cc_lab_tasks_total{outcome="accepted"}': 2,
        'cc_lab_tasks_total{outcome="rejected"}': 1,
        "cc_lab_tasks_cost_usd_total": 1.5,
        "cc_lab_builds_active": 2,
        "cc_lab_builds_waiting": 1,
        "cc_lab_build_longest_wait_seconds": 2.5,
        "cc_lab_builds_granted_total": 3,
        "cc_lab_build_waited_seconds_total": 6,
        "cc_lab_host_cpu_ratio": 0.5,
        "cc_lab_host_memory_used_bytes": 2**34,
        "cc_lab_host_swap_used_bytes": 0,
    }.items():
        wait(f"{name} is {value}", lambda: abs(query(f"sum({name})")[0][1] - value) < 1e-6)


def check_privacy():
    everything = urllib.parse.urlencode({"match[]": '{__name__=~".+"}'})
    series = ask(f"{PROMETHEUS}/api/v1/series?{everything}")["data"]
    expect(len(series) > 100, f"Prometheus has {len(series)} series")
    expect(SECRET not in json.dumps(series), "nothing private is in Prometheus")
    ours = [one for one in series if one["__name__"].startswith(("claude_code_", "cc_lab_"))]
    names = {label for one in ours for label in one}
    personal = {name for name in names if name.startswith(("user", "organization", "session", "host", "vcs", "terminal"))}
    expect(not personal, f"no label is of somebody {sorted(personal) or ''}")
    print("      labels:", ", ".join(sorted(names)))
    print("      metrics:", ", ".join(sorted({one["__name__"] for one in ours})))


def check_grafana():
    sources = {one["uid"] for one in ask(f"{GRAFANA}/api/datasources")}
    for path in sorted((HERE / "grafana/dashboards").glob("*.json")):
        written = json.loads(path.read_text())
        uid = written["uid"]
        loaded = wait(f"Grafana has {path.name}", lambda: ask(f"{GRAFANA}/api/dashboards/uid/{uid}"))
        if not loaded:
            continue
        expect(loaded["meta"].get("provisioned") is True, f"{path.name} comes from its file")
        expect(len(loaded["dashboard"]["panels"]) == len(written["panels"]), f"{path.name} has all its panels")
        for panel in written["panels"]:
            for target in panel.get("targets", []):
                expect(target["datasource"]["uid"] in sources, f"`{panel['title']}` asks a source that exists")
                wait(f"`{panel['title']}` {target['refId']} has an answer", lambda: numbers(target), 40)


def numbers(target):
    """What Grafana gets for a query of a panel, asked as the panel would."""
    try:
        answer = ask(
            f"{GRAFANA}/api/ds/query",
            {"from": "now-15m", "to": "now", "queries": [{**target, "intervalMs": 5000, "maxDataPoints": 200}]},
        )["results"][target["refId"]]
    except urllib.error.HTTPError as error:
        raise ValueError(error.read().decode()[:300]) from error
    if answer.get("error"):
        raise ValueError(answer["error"])
    columns = [column for frame in answer.get("frames", []) for column in frame["data"]["values"][1:]]
    return [one for column in columns for one in column if one is not None and one != "NaN"] or None


def main():
    wait("the Collector is up", lambda: ask(HEALTH)["status"] == "Server available")
    wait("Prometheus hears everybody", lambda: len(query("up == 1")) == 5)
    if problems:
        return 1
    check_arrival()
    with feeding():
        check_feed()
        check_builds()
        check_privacy()
        check_grafana()
    print(f"\n{len(problems)} wrong" if problems else "\nEverything is as it should be.")
    for problem in problems:
        print(f"- {problem}")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
