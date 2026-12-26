#!/usr/bin/env python3
"""Una referencia de `cc-past`, para probar el examen: hace lo que pide la petición, lo justo y sin prisa.

    python3 ref.py list|show|cost|compare|page … [--from CARPETA] [--prices FICHERO] [--json] [--no-names]
"""

import argparse
import html
import json
import os
import re
import signal
import sys
import time
import tomllib
from bisect import bisect
from datetime import datetime, timezone
from pathlib import Path

KINDS = ("input", "output", "cache_read", "cache_write_5m", "cache_write_1h")
# Los tipos de agente que trae Claude Code. Los demás los ha nombrado alguien.
TYPES = {"main", "general-purpose", "Explore", "Plan", "fork", "claude", "claude-code-guide", "statusline-setup"}


class Cannot(Exception):
    """No se puede hacer lo que se pide: se dice por la salida de errores y acaba con 2."""


# ───────────────────────────── Leer ─────────────────────────────


class Agent:
    """Un agente, y el principal es uno más: cuándo trabajó y qué herramientas usó."""

    def __init__(self, id, meta):
        self.id = id
        self.name = words(meta.get("description"))
        self.kind = "main" if id == "main" else words(meta.get("agentType"))
        self.parent = None if id == "main" else words(meta.get("parentAgentId")) or "main"
        self.effort = words(meta.get("effort"))
        self.launched = words(meta.get("toolUseId"))
        self.stretches = []  # (de, a), en milisegundos
        self.calls = {}


class Call:
    def __init__(self, tool, start):
        self.tool, self.start, self.end, self.failed = tool, start, None, False


class Request:
    def __init__(self, agent, at, model, tokens):
        self.agent, self.at, self.model, self.tokens = agent, at, model, tokens
        self.last, self.project = at, None


class Session:
    def __init__(self, id):
        self.id, self.project = id, None
        self.rounds, self.agents, self.requests, self.broken = [], [], {}, 0
        self.lines, self.calls = set(), set()  # los `uuid` y las herramientas de los ficheros ya leídos

    def close(self):
        """Ya está leída: los ratos entre un cambio y el siguiente, con quién trabaja en cada uno y hasta cuándo."""
        cuts = sorted({moment for agent in self.agents for span in agent.stretches for moment in span})
        self.ratos = []
        for start, end in zip(cuts, cuts[1:]):
            busy = {}
            for agent in self.agents:
                ends = [b for a, b in agent.stretches if a <= start and end <= b]
                if ends:
                    busy[agent.id] = max(ends)
            self.ratos.append((start, end, busy))
        self.elapsed = cuts[-1] - cuts[0] if cuts else 0
        cuts = cuts or sorted(request.at for request in self.requests.values())
        self.started, self.ended = (cuts[0], cuts[-1]) if cuts else (None, None)


def words(value):
    """Un texto, si lo es. Medio emoji no se puede escribir en ningún sitio, y se cambia."""
    if not isinstance(value, str) or not value:
        return None
    return value if value.isascii() else value.encode("utf-16", "surrogatepass").decode("utf-16", "replace")


def last_folder(cwd):
    return cwd.rstrip("/").rsplit("/", 1)[-1] or "/"


def number(value):
    return value if isinstance(value, int) and not isinstance(value, bool) else 0


def moment(value):
    try:
        return round(datetime.fromisoformat(value.replace("Z", "+00:00")).timestamp() * 1000)
    except (AttributeError, ValueError):
        return None


def lines(session, path):
    """Las líneas de un fichero. Las rotas se cuentan; la última, si no acaba en salto de línea, no lo es."""
    with open(path, "rb") as file:
        for raw in file:
            try:
                line = json.loads(raw)
            except ValueError:
                if raw.endswith(b"\n"):
                    session.broken += 1
                continue
            if isinstance(line, dict):
                yield line


def tool_name(name):
    """El nombre de una herramienta. Si lleva algo que un nombre no lleva, puede ser lo que se dijo, y no sale."""
    name = words(name) or "unknown"
    return name if re.fullmatch(r"[A-Za-z0-9_.:-]{1,200}", name) else "another tool"


def message_for(agent, line, blocks, first):
    """Si esta línea `user` es un mensaje para el agente: `person`, `other` o nada."""
    origin = line.get("origin")
    kind = origin.get("kind") if isinstance(origin, dict) else None
    if line.get("isCompactSummary"):
        return None
    if kind in ("task-notification", "peer"):
        return "other"
    if agent.id != "main":
        text = isinstance(line["message"].get("content"), str) or any(block.get("type") == "text" for block in blocks)
        return "other" if first or line.get("isMeta") and text else None
    if line.get("isMeta") or any(str(block.get("text")).startswith("[Request interrupted") for block in blocks):
        return None
    if str(line["message"].get("content")).startswith("<command-message>"):  # una skill escrita con barra
        return "person"
    return "person" if line.get("promptSource") in ("typed", "queued", "sdk", "suggestion_accepted") else None


def tokens_of(usage):
    if not isinstance(usage, dict):
        return (0,) * 5
    inside = usage.get("cache_creation")
    if isinstance(inside, dict):
        five, hour = number(inside.get("ephemeral_5m_input_tokens")), number(inside.get("ephemeral_1h_input_tokens"))
    else:
        five, hour = number(usage.get("cache_creation_input_tokens")), 0
    return (number(usage.get("input_tokens")), number(usage.get("output_tokens")),
            number(usage.get("cache_read_input_tokens")), five, hour)


def read(session, agent, path):
    """Lee el fichero de un agente: sus tramos, sus peticiones y sus herramientas. Lo que ya estaba en el de quien lo
    lanzó no es suyo."""
    since = until = cwd = project = None
    own = set()

    def cut():
        if since is not None and until is not None:
            agent.stretches.append((since, max(since, until)))

    for line in lines(session, path):
        message, at = line.get("message"), moment(line.get("timestamp"))
        if line.get("type") not in ("assistant", "user") or not isinstance(message, dict) or at is None:
            continue
        if isinstance(line.get("uuid"), str):
            uuid = hash(line["uuid"])
            if uuid in session.lines:
                continue
            own.add(uuid)
        if line.get("cwd") != cwd:
            cwd = line.get("cwd")
            project = last_folder(words(cwd)) if words(cwd) else None
        if project and (agent.id == "main" or session.project is None):
            session.project = project
        blocks = message.get("content")
        blocks = [block for block in blocks if isinstance(block, dict)] if isinstance(blocks, list) else []
        results = [block for block in blocks if block.get("type") == "tool_result"]
        if line["type"] == "assistant":
            id, model = words(message.get("id")), words(message.get("model"))
            if id and model and model != "<synthetic>":
                request = session.requests.setdefault(id, Request(agent, at, model, None))
                request.project = request.project or project
                if request.agent is agent or at > request.last:
                    request.tokens, request.last = tokens_of(message.get("usage")), at
            for block in blocks:
                if block.get("type") == "tool_use" and words(block.get("id")) and block["id"] not in session.calls:
                    agent.calls[block["id"]] = Call(tool_name(block.get("name")), at)
            agent.effort = agent.effort or words(line.get("effort"))
            until = at
        elif results and not (agent.id != "main" and since is None and len(results) < len(blocks)):  # un encargo los puede llevar
            for block in results:
                call = agent.calls.get(words(block.get("tool_use_id")))
                if call:
                    call.end, call.failed = max(at, call.start), block.get("is_error") is True
            until = at
        else:
            kind = message_for(agent, line, blocks, since is None)
            if kind:
                cut()
                since, until = at, None
            if kind == "person":
                session.rounds.append(at)
    cut()
    session.lines |= own
    session.calls |= agent.calls.keys()


def inside(folder, begins="", ends="", deep=False):
    """Lo que hay en una carpeta y se llama así; con `deep`, también más adentro. Si no se puede leer, se dice y se sigue."""
    try:
        there = [*folder.iterdir()]
        found = sorted(path for path in there if path.name.startswith(begins) and path.name.endswith(ends))
        return found + [path for place in sorted(there) if deep and place.is_dir() for path in inside(place, begins, ends, deep)]
    except (FileNotFoundError, NotADirectoryError):
        return []
    except OSError as error:
        print(f"cc-past: a folder cannot be read: {error.strerror}", file=sys.stderr)
        return []


def files_of(path):
    """Los agentes de una sesión, con su fichero: el principal, y cada uno después de quien lo lanzó."""
    found, waiting = [(Agent("main", {}), path)], []
    for file in inside(path.with_suffix("") / "subagents", "agent-", ".jsonl", deep=True):
        try:
            meta = json.loads(file.with_suffix(".meta.json").read_bytes())
        except (OSError, ValueError):
            meta = {}
        waiting.append((Agent(file.stem[len("agent-"):], meta if isinstance(meta, dict) else {}), file))
    while waiting:
        known = {agent.id for agent, _file in found}
        now = [item for item in waiting if item[0].parent in known] or waiting
        found, waiting = found + now, [item for item in waiting if item not in now]
    return found


def load(folder, only=""):
    """Las sesiones de la carpeta, de la más vieja a la más nueva: la más nueva es la última en que se trabajó."""
    if not folder.is_dir():
        raise Cannot("the folder of --from is not there")
    found = []
    for path in [path for project in inside(folder) for path in inside(project) if path.is_dir()]:
        if path.name.startswith(only) and not path.with_suffix(".jsonl").exists() and inside(path / "subagents", "agent-"):
            print(f"cc-past: session {path.name}: only its agents are left, and they do not count", file=sys.stderr)
    for path in [path for project in inside(folder) for path in inside(project, ends=".jsonl")]:
        if not path.stem.startswith(only) or path.name.startswith("agent-"):
            continue
        session = Session(path.stem)
        for agent, file in files_of(path):
            try:
                read(session, agent, file)
            except OSError as error:
                print(f"cc-past: session {session.id}: a file cannot be read: {error.strerror}", file=sys.stderr)
                continue
            session.agents.append(agent)
        session.close()
        if session.started is not None:
            found.append(session)
        elif session.broken:
            print(f"cc-past: session {session.id}: none of its lines can be understood", file=sys.stderr)
    if not found and not only:
        print("cc-past: there are no sessions there", file=sys.stderr)
    return sorted(found, key=lambda session: (session.ended, session.started))


# ───────────────────────────── Contar ─────────────────────────────


def money(requests, prices):
    """Peticiones, tokens y coste. De un modelo sin precio no se sabe el coste."""
    tokens, known, missing, count = [0] * 5, 0.0, set(), 0
    for request in requests:
        count += 1
        tokens = [a + b for a, b in zip(tokens, request.tokens)]
        price = prices.get(request.model)
        if price is None or any(n and kind not in price for n, kind in zip(request.tokens, KINDS)):
            missing.add(request.model)
        else:
            known += sum(n * price[kind] for n, kind in zip(request.tokens, KINDS) if n) / 1e6
    return {"requests": count, "tokens": dict(zip(KINDS, tokens)), "cost_usd": None if missing else round(known, 9),
            "cost_known_usd": round(known, 9), "no_price": sorted(missing)}


def written(ms):
    when = datetime.fromtimestamp(ms / 1000, timezone.utc)
    return when.strftime("%Y-%m-%dT%H:%M:%S.") + f"{ms % 1000:03d}Z"


def day_of(ms):
    return time.strftime("%Y-%m-%d", time.localtime(ms / 1000))


def facts(session, prices):
    """Los números de una sesión: la línea de `list`."""
    working = sum(end - start for start, end, busy in session.ratos if busy)
    elapsed = session.elapsed
    return {"session": session.id, "project": session.project, "started": written(session.started),
            "ended": written(session.ended), "elapsed_ms": elapsed, "working_ms": working,
            "waiting_ms": elapsed - working, "rounds": len(session.rounds), "agents": len(session.agents) - 1,
            **money(session.requests.values(), prices), "broken_lines": session.broken}


def rounds_of(session, prices):
    rows, starts = [], [*sorted(session.rounds), float("inf")]
    asked = [[] for _start in starts]  # las de antes de la primera quedan al final, con `inf`
    for request in session.requests.values():
        asked[bisect(starts, request.at) - 1].append(request)
    for n, (start, stop) in enumerate(zip(starts, starts[1:]), 1):
        spans = [(max(a, start), min(b, stop)) for a, b, busy in session.ratos if busy and a < stop and b > start]
        spent = money(asked[n - 1], prices)
        rows.append({"n": n, "started": written(start), "ended": written(max([start, *(b for _a, b in spans)])),
                     "working_ms": sum(max(0, b - a) for a, b in spans),
                     "requests": spent["requests"], "cost_usd": spent["cost_usd"]})
    return rows


def agents_of(session, prices):
    rows = []
    for agent in session.agents:
        mine = [request for request in session.requests.values() if request.agent is agent]
        spent = money(mine, prices)
        spans = agent.stretches
        rows.append({"agent": agent.id, "name": agent.name, "type": agent.kind, "parent": agent.parent,
                     "effort": agent.effort, "models": sorted({request.model for request in mine}),
                     "started": written(min(a for a, _b in spans)) if spans else None,
                     "ended": written(max(b for _a, b in spans)) if spans else None,
                     "stretches": len(spans), "working_ms": sum(b - a for a, b in spans),
                     "requests": spent["requests"], "tokens": spent["tokens"], "cost_usd": spent["cost_usd"],
                     "tools": len(agent.calls)})
    return rows


def tools_of(session):
    rows = {}
    for agent in session.agents:
        for call in agent.calls.values():
            row = rows.setdefault(call.tool, {"tool": call.tool, "calls": 0, "failed": 0, "unfinished": 0,
                                              "total_ms": 0, "longest_ms": 0})
            row["calls"] += 1
            if call.end is None:
                row["unfinished"] += 1
                continue
            row["failed"] += call.failed
            row["total_ms"] += call.end - call.start
            row["longest_ms"] = max(row["longest_ms"], call.end - call.start)
    return sorted(rows.values(), key=lambda row: (-row["total_ms"], row["tool"]))


def at_once_of(session):
    ms = {}
    for start, end, busy in session.ratos:
        ms[len(busy)] = ms.get(len(busy), 0) + end - start
    return {"most": max(ms, default=1), "ms": {str(count): ms[count] for count in sorted(ms)}}


def path_of(session):
    """A quién esperó el final. Cada rato se mira desde el principal. Si está trabajando es suyo o, si tiene agentes
    llamados y sin contestar, del último en acabar de ellos. Si está parado, del último en acabar de los que trabajan. Y
    desde ese, igual con los suyos."""
    agents = {agent.id: agent for agent in session.agents}
    below, calls = {}, {}

    def above(agent):
        """Quién lo lanzó. Si no está, o si se lanzaron en círculo, el principal."""
        up, seen = agent, {agent.id}
        while up.parent in agents and up.parent != "main":
            up = agents[up.parent]
            if up.id in seen:
                return "main"
            seen.add(up.id)
        return agent.parent if agent.parent in agents else "main"

    for agent in session.agents:
        if agent.id == "main" or not agent.stretches:
            continue
        parent = above(agent)
        below.setdefault(parent, []).append(agent.id)
        mine = agents[parent].calls if parent in agents else {}
        near = min((call for call in mine.values() if call.tool == "Agent"), default=None,
                   key=lambda call: abs(call.start - agent.stretches[0][0]))
        calls[agent.id] = mine.get(agent.launched) or near  # si no dice de qué llamada es, la que más cerca le cae

    pieces = []
    for start, end, busy in session.ratos:
        if not busy:
            continue

        def until(id):
            """Hasta cuándo trabaja ahora este agente, o alguno de los que lanzó."""
            return max([busy.get(id, 0), *(until(child) for child in below.get(id, []))])

        def waited(id):
            call = calls[id]
            return call is not None and call.start <= start and (call.end is None or start < call.end)

        who = "main"
        while True:
            some = [child for child in below.get(who, []) if until(child) and (who not in busy or waited(child))]
            last = max(some, key=lambda child: busy.get(child) or until(child), default=None)
            if last is None:
                break
            who = last
        if pieces and pieces[-1][0] == who and pieces[-1][2] == start:
            pieces[-1][2] = end
        else:
            pieces.append([who, start, end])
    return [{"agent": who, "started": written(start), "ms": end - start} for who, start, end in pieces]


def details(session, prices):
    """Lo de `show`: lo de `list` y la sesión por dentro."""
    return {**facts(session, prices), "by_round": rounds_of(session, prices), "by_agent": agents_of(session, prices),
            "by_tool": tools_of(session), "at_once": at_once_of(session), "path": path_of(session)}


def costs(sessions, kind, prices, wanted):
    """El dinero por grupos. Lo que está en dos sesiones se cuenta una vez, y vale lo que dice su última línea."""
    groups, best = {}, {}
    for session in sessions:
        for id, request in session.requests.items():
            if id not in best or request.last > best[id][0].last:
                best[id] = (request, session)
    for request, session in best.values():
        if not wanted(request):
            continue
        key = {"day": lambda: day_of(request.at), "project": lambda: request.project or session.project,
               "model": lambda: request.model, "agent": lambda: request.agent.kind}[kind]()
        group = groups.setdefault(key, ([], set()))
        group[0].append(request)
        group[1].add(session.id)
    return [{"by": kind, "key": key, "sessions": len(ids), **money(requests, prices)}
            for key, (requests, ids) in sorted(groups.items(), key=lambda item: str(item[0]))]


def difference(a, b):
    """`b - a` de cada número. Si uno no se sabe, la diferencia tampoco."""
    found = {}
    for key in a:
        if isinstance(a[key], dict):
            found[key] = difference(a[key], b[key])
        elif all(isinstance(side[key], (int, float)) for side in (a, b)):
            found[key] = round(b[key] - a[key], 9)
        elif key == "cost_usd":
            found[key] = None
    return found


# ───────────────────────────── Enseñar ─────────────────────────────


def lasted(ms):
    seconds = ms / 1000
    if seconds < 60:
        return f"{seconds:.1f}".removesuffix(".0") + " s"
    minutes = int(seconds // 60)
    return f"{minutes // 60} h {minutes % 60} min" if minutes >= 60 else f"{minutes} min {int(seconds % 60)} s"


def paid(row):
    if row["cost_usd"] is not None:
        return f"${row['cost_usd']:.2f}"
    if "cost_known_usd" not in row:
        return "unknown"
    return f"unknown (${row['cost_known_usd']:.2f} known; no price for {', '.join(row['no_price'])})"


def table(rows):
    rows = [[re.sub(r"[\x00-\x1f\x7f-\x9f]+", " ", str(cell)) for cell in row] for row in rows]
    widths = [max(map(len, column)) for column in zip(*rows)]
    for row in rows:
        print("  ".join(cell.ljust(width) for cell, width in zip(row, widths)).rstrip())


def seen(ms_or_text):
    ms = moment(ms_or_text) if isinstance(ms_or_text, str) else ms_or_text
    return time.strftime("%Y-%m-%d %H:%M:%S", time.localtime(ms / 1000)) if ms is not None else "never"


def show_list(rows):
    table([("session", "project", "started", "lasted", "worked", "waited", "agents", "cost")] + [
        (row["session"][:8], row["project"] or "unknown", seen(row["started"]),
         *(lasted(row[name]) if row["working_ms"] or not row["requests"] else "unknown"
           for name in ("elapsed_ms", "working_ms", "waiting_ms")), row["agents"], paid(row)) for row in rows])


def show_details(row):
    show_list([row])
    print()
    table([("round", "started", "worked", "requests", "cost")] + [
        (r["n"], seen(r["started"]), lasted(r["working_ms"]), r["requests"], paid(r)) for r in row["by_round"]])
    print()
    table([("agent", "name", "type", "started", "worked", "tokens", "cost")] + [
        (a["agent"], a["name"] or "", a["type"] or "", seen(a["started"]), lasted(a["working_ms"]),
         sum(a["tokens"].values()), paid(a)) for a in row["by_agent"]])
    print()
    table([("tool", "calls", "failed", "unfinished", "total", "longest")] + [
        (t["tool"], t["calls"], t["failed"], t["unfinished"], lasted(t["total_ms"]), lasted(t["longest_ms"]))
        for t in row["by_tool"]])
    print(f"\nat once: {row['at_once']['most']} at most")
    table([("the end waited for", "from", "for")] + [
        (piece["agent"], seen(piece["started"]), lasted(piece["ms"])) for piece in row["path"]])


def show_costs(rows):
    table([(rows[0]["by"] if rows else "nothing", "sessions", "requests", "tokens", "cost")] + [
        (row["key"] or "unknown", row["sessions"], row["requests"], sum(row["tokens"].values()), paid(row)) for row in rows])


def show_compare(row):
    table([("", "a", "b", "b - a")] + [
        (key, paid(row["a"]) if key == "cost_usd" else row["a"][key], paid(row["b"]) if key == "cost_usd" else row["b"][key],
         "unknown" if row["difference"][key] is None else row["difference"][key])
        for key in row["difference"] if key != "tokens"])


STYLE = """
:root { color-scheme: light dark; --ink: #1d1d1f; --paper: #fff; --bar: #3b6fd4; --line: #ddd }
@media (prefers-color-scheme: dark) { :root { --ink: #eee; --paper: #17171a; --bar: #7aa5ff; --line: #333 } }
body { font: 16px/1.5 system-ui, sans-serif; color: var(--ink); background: var(--paper); margin: 1rem }
.bar { position: relative; height: 1.4rem; border-bottom: 1px solid var(--line) }
.bar i { position: absolute; top: .3rem; height: .8rem; background: var(--bar) }
.wide { overflow-x: auto } td, th { text-align: left; padding: .2rem .6rem; border-bottom: 1px solid var(--line) }
"""


def page_of(session, row):
    """La página: los números, el dibujo con una fila por agente y la misma información en una tabla."""
    whole = max(1, row["elapsed_ms"])
    bars, cells = [], []
    for agent, spans in zip(row["by_agent"], (agent.stretches for agent in session.agents)):
        name = html.escape(agent["name"] or agent["agent"])
        pieces = "".join(f'<i style="left:{(a - session.started) * 100 / whole:.3f}%;width:{(b - a) * 100 / whole:.3f}%"></i>'
                         for a, b in spans)
        bars.append(f'<div>{name}</div><div class="bar">{pieces}</div>')
        when = ", ".join(f"{lasted(a - session.started)} – {lasted(b - session.started)}" for a, b in spans)
        cells.append(f"<tr><td>{name}</td><td>{when}</td><td>{lasted(agent['working_ms'])}</td>"
                     f"<td>{agent['requests']}</td><td>{html.escape(paid(agent))}</td></tr>")
    return f"""<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<title>{html.escape(row["project"] or "session")}</title><style>{STYLE}</style></head><body>
<h1>{html.escape(row["project"] or "session")}</h1>
<p>{seen(row["started"])}: {lasted(row["elapsed_ms"])}, {lasted(row["working_ms"])} working, {row["agents"]} agents,
{html.escape(paid(row))}</p>
<section>{"".join(bars)}</section>
<div class="wide"><table><tr><th>agent</th><th>when</th><th>worked</th><th>requests</th><th>cost</th></tr>
{"".join(cells)}</table></div>
</body></html>
"""


# ───────────────────────────── La orden ─────────────────────────────


def prices_of(args):
    """La tabla de `--prices`, o la del laboratorio si está. Sin ninguna, no se sabe ningún precio."""
    path = Path(args.prices) if args.prices else None
    if path is None:
        labs = [Path(args.lab or os.environ["CC_LAB_HOME"])] if args.lab or os.environ.get("CC_LAB_HOME") else [
            folder for folder in (Path.cwd(), *Path.cwd().parents) if (folder / "lab.toml").is_file()]
        path = labs[0] / "prices.toml" if labs else None
        if path is None or not path.is_file():
            return {}
    try:
        table = tomllib.loads(path.read_text("utf-8"))
        found = {model: {kind: float(price[kind]) for kind in KINDS if kind in price} for model, price in table.items()}
        if all(found.values()):
            return found
    except OSError as error:
        raise Cannot(f"the prices cannot be read: {error.strerror}") from None
    except (ValueError, TypeError):
        pass
    raise Cannot("the prices are not a table of models with their prices")


def a_day(text):
    try:
        return datetime.strptime(text, "%Y-%m-%d").strftime("%Y-%m-%d")
    except ValueError:
        raise argparse.ArgumentTypeError("a day is like 2026-12-01") from None


class Parser(argparse.ArgumentParser):
    def error(self, message):
        """Lo que no se entiende se repite, menos si lleva una ruta."""
        super().error("an option is not written like that" if "/" in message else message)


def options():
    common = argparse.ArgumentParser(add_help=False)
    common.add_argument("--from", dest="folder", help="where the sessions are")
    common.add_argument("--prices", help="a table of prices in TOML")
    common.add_argument("--lab", help="where the lab is")
    common.add_argument("--no-names", action="store_true", help="numbers instead of projects and agents")
    answers = argparse.ArgumentParser(add_help=False)
    answers.add_argument("--json", action="store_true")
    filters = argparse.ArgumentParser(add_help=False)
    filters.add_argument("--project")
    filters.add_argument("--since", type=a_day)
    filters.add_argument("--until", type=a_day)
    filters.add_argument("--limit", type=int)
    parser = Parser(prog="cc-past", description="Where the time and the money of past sessions went.")
    orders = parser.add_subparsers(dest="order", required=True)
    orders.add_parser("list", parents=[common, answers, filters])
    orders.add_parser("show", parents=[common, answers]).add_argument("session")
    orders.add_parser("cost", parents=[common, answers, filters]).add_argument(
        "--by", choices=("day", "project", "model", "agent"), required=True)
    compare = orders.add_parser("compare", parents=[common, answers])
    compare.add_argument("a")
    compare.add_argument("b")
    page = orders.add_parser("page", parents=[common])
    page.add_argument("session")
    page.add_argument("--out", required=True)
    return parser.parse_args()


def without_names(sessions):
    """Cada proyecto y cada agente se llama con un número. Y lo demás que alguien ha nombrado, igual."""
    projects, others = {}, {}
    for session in sessions:
        session.project = "project " + str(projects.setdefault(session.project, len(projects) + 1))
        for request in session.requests.values():
            request.project = request.project and "project " + str(projects.setdefault(request.project, len(projects) + 1))
        for agent in session.agents:
            if agent.kind and agent.kind not in TYPES:
                agent.kind = "type " + str(others.setdefault(agent.kind, len(others) + 1))
            for call in agent.calls.values():
                if call.tool.startswith("mcp__"):
                    call.tool = "mcp tool " + str(others.setdefault(call.tool, len(others) + 1))
        for n, agent in enumerate(session.agents):
            agent.name = f"agent {n}" if n else None


def main():
    args = options()
    folder = Path(args.folder) if args.folder else Path.home() / ".claude" / "projects"
    prices = prices_of(args)

    def one(text):
        found = load(folder, text)
        if len(found) != 1:
            raise Cannot("no session begins like that" if not found else f"{len(found)} sessions begin like that")
        return found[0]

    def of_project(name):
        return args.project is None or args.project.lower() in (name or "").lower()

    def in_days(first, last):
        """Si algo que va de un momento a otro cae, aunque sea en parte, en los días que se piden."""
        return (args.since is None or day_of(last) >= args.since) and (args.until is None or day_of(first) <= args.until)

    if args.order in ("list", "cost"):
        sessions = [session for session in load(folder) if of_project(session.project) and (
            any(in_days(a, b) for agent in session.agents for a, b in agent.stretches)
            or any(in_days(request.at, request.at) for request in session.requests.values()))]
        if args.limit is not None:
            sessions = sessions[max(0, len(sessions) - args.limit):]
    elif args.order == "compare":
        sessions = [one(args.a), one(args.b)]
    else:
        sessions = [one(args.session)]
    broken = sum(session.broken for session in sessions)
    if broken:
        print(f"cc-past: {broken} broken lines were left out", file=sys.stderr)
    wanted = {id(request) for session in sessions for request in session.requests.values()
              if args.order == "cost" and of_project(request.project or session.project) and in_days(request.at, request.at)}
    if args.no_names:
        without_names(sessions)

    if args.order == "list":
        rows, show = [facts(session, prices) for session in reversed(sessions)], show_list
    elif args.order == "cost":
        rows, show = costs(sessions, args.by, prices, lambda request: id(request) in wanted), show_costs
    elif args.order == "show":
        rows, show = [details(sessions[0], prices)], lambda rows: show_details(rows[0])
    elif args.order == "compare":
        a, b = (facts(session, prices) for session in sessions)
        rows, show = [{"a": a, "b": b, "difference": difference(a, b)}], lambda rows: show_compare(rows[0])
    else:
        page = page_of(sessions[0], details(sessions[0], prices))
        there = Path(args.out).resolve()
        if any(there.is_relative_to(place.resolve()) for place in (folder, Path.home() / ".claude")):
            raise Cannot("the page cannot be inside the folder of Claude Code: it is only read")
        try:
            Path(args.out).write_text(page, "utf-8")
        except OSError as error:
            raise Cannot(f"the page cannot be written: {error.strerror}") from None
        return 0
    if args.json:
        for row in rows:
            print(json.dumps(row, ensure_ascii=False))
    else:
        show(rows)
    return 0


if __name__ == "__main__":
    signal.signal(signal.SIGPIPE, signal.SIG_DFL)  # `cc-past list | head` acaba sin decir nada
    sys.stdout.reconfigure(encoding="utf-8")
    try:
        sys.exit(main())
    except Cannot as error:
        print(f"cc-past: {error}", file=sys.stderr)
        sys.exit(2)
    except KeyboardInterrupt:
        sys.exit(130)
