#!/usr/bin/env python3
"""El examen de `cc-past`.

    python3 exam.py --program cc-past [--only GRUPO] [--speed] [--json FICHERO]

Cada comprobación escribe sus propias sesiones, inventadas, en una carpeta temporal, con los datos
justos para lo que mira; ejecuta el programa con ellas y compara lo que contesta con lo que está
calculado a mano en su comentario. Sale una línea por comprobación, `ok` o `FAIL`, y al final cuántas
por grupo. Acaba con 0 si están todas bien, con 1 si falla alguna y con 2 si no se pudo examinar.

Los tiempos de las sesiones van en segundos desde que empieza la sesión: `person(0).reply(60)` es la
persona que escribe en el segundo 0 y una respuesta en el 60.

Nunca se lee el `~/.claude/projects` de verdad: el programa se ejecuta siempre con otro HOME.
"""

import argparse
import concurrent.futures
import contextlib
import datetime as dt
import hashlib
import json
import os
import re
import shutil
import signal
import subprocess
import sys
import tempfile
import time
from html.parser import HTMLParser
from pathlib import Path

GROUPS = ("list", "show", "agents", "cost", "compare", "page", "private", "files", "manners",
          "expected", "speed")
LIMIT = 20  # segundos que se espera a una ejecución antes de darla por colgada
KEPT = ("PATH", "LD_LIBRARY_PATH", "DYLD_LIBRARY_PATH", "DYLD_FALLBACK_LIBRARY_PATH")

OPUS, HAIKU = "claude-opus-5-6", "claude-haiku-5-5"
PRICES = """
[claude-opus-5-6]
input = 4.0
output = 20.0
cache_read = 0.2
cache_write_5m = 5.0
cache_write_1h = 8.0

[claude-haiku-5-5]
input = 1.0
output = 5.0
cache_read = 0.1
cache_write_5m = 1.25
cache_write_1h = 2.0
"""
M = 1_000_000  # los precios son por millón de tokens
START = "2026-12-01T10:00:00"
LIST_FIELDS = ("session", "project", "started", "ended", "elapsed_ms", "working_ms", "waiting_ms",
               "rounds", "agents", "requests", "tokens", "cost_usd", "cost_known_usd", "no_price",
               "broken_lines")


# ───────────────────────────── Sesiones inventadas ─────────────────────────────


def uid(head):
    """Un id de sesión con la forma de los de verdad, que empieza por `head`."""
    digits = (head + "0" * 32)[:32]
    return "-".join((digits[:8], digits[8:12], "4" + digits[13:16], "8" + digits[17:20], digits[20:]))


ONE, TWO, THREE = uid("5f3c"), uid("8a2b"), uid("c41d")


def clock(t, start=START):
    """El segundo `t` de una sesión, escrito como en sus líneas: `2026-12-01T10:01:00.000Z`."""
    when = dt.datetime.fromisoformat(start) + dt.timedelta(milliseconds=round(t * 1000))
    return when.strftime("%Y-%m-%dT%H:%M:%S.") + f"{when.microsecond // 1000:03d}Z"


class Transcript:
    """Un fichero de Claude Code, el de la sesión o el de un agente, que se escribe línea a línea."""

    def __init__(self, folder, path, session, cwd, start, agent=None, effort="medium", depth=0):
        self.folder, self.path, self.session, self.cwd = folder, path, session, cwd
        self.start, self.agent_id, self.effort, self.depth = start, agent, effort, depth
        path.parent.mkdir(parents=True, exist_ok=True)
        path.touch()

    def raw(self, data):
        """Lo que se le dé, tal cual: con su salto de línea si lo trae."""
        with open(self.path, "ab") as file:
            file.write(data if isinstance(data, bytes) else data.encode())
        return self

    def put(self, **line):
        return self.raw(json.dumps(line, ensure_ascii=False) + "\n")

    def line(self, kind, t, **fields):
        """Una línea con lo que llevan todas las que cuentan el tiempo."""
        line = {"type": kind, "uuid": self.folder.new("u"), "timestamp": clock(t, self.start),
                "sessionId": self.session, "cwd": self.cwd, "version": "2.1.358",
                "isSidechain": self.agent_id is not None}
        if self.agent_id:
            line["agentId"] = self.agent_id
        return self.put(**{**line, **fields})

    # Lo que entra: líneas `user`.

    def user(self, t, content, **fields):
        return self.line("user", t, message={"role": "user", "content": content}, **fields)

    def person(self, t, content="Haz algo", source="typed", **fields):
        return self.user(t, content, promptSource=source, **fields)

    def notice(self, t, content="<task-notification>Ha acabado</task-notification>"):
        return self.user(t, content, promptSource="system", origin={"kind": "task-notification"})

    def peer(self, t, content="Un recado"):
        return self.user(t, content, isMeta=True, origin={"kind": "peer"})

    def again(self, t, content="Sigue con esto"):
        """Un mensaje posterior para un subagente."""
        return self.user(t, content, isMeta=True)

    def compact(self, t, content="Lo de antes, resumido"):
        """La conversación no cabía: la línea que lo dice y, justo después, el resumen."""
        self.line("system", t, subtype="compact_boundary", content="Conversation compacted")
        return self.user(t, content, isCompactSummary=True)

    def result(self, t, *calls, error=False, content="hecho", **fields):
        """Los resultados de una o de varias herramientas, en una sola línea."""
        blocks = [{"type": "tool_result", "tool_use_id": call, "content": content} for call in calls]
        for block in blocks:
            if error:
                block["is_error"] = True
        return self.user(t, blocks, **fields)

    # Lo que sale: líneas `assistant`.

    def reply(self, t, tokens=(10, 20), model=OPUS, id=None, block=None, usage=None, **fields):
        """Un trozo de una respuesta. `tokens`: entrada, salida, caché leída, y escrita de 5 min y de 1 h."""
        fresh, output, read, five, hour = (*tokens, 0, 0, 0, 0)[:5]
        block = block or {"type": "text", "text": "Hecho."}
        message = {
            "id": id or self.folder.new("msg_"), "role": "assistant", "model": model,
            "content": [block],
            "stop_reason": "tool_use" if block["type"] == "tool_use" else "end_turn",
            "usage": usage or {
                "input_tokens": fresh, "output_tokens": output, "cache_read_input_tokens": read,
                "cache_creation_input_tokens": five + hour,
                "cache_creation": {"ephemeral_5m_input_tokens": five, "ephemeral_1h_input_tokens": hour}}}
        return self.line("assistant", t, effort=self.effort, message=message, **fields)

    def call(self, t, tool, call, input=None, **more):
        """Una respuesta que es usar una herramienta."""
        block = {"type": "tool_use", "id": call, "name": tool, "input": input or {}}
        return self.reply(t, block=block, **more)

    # Otros agentes.

    def agent(self, t, id, name="Mirar algo", kind="general-purpose", effort="medium", model=OPUS, meta=True,
              task="Tu encargo", **more):
        """El fichero de un agente que ha lanzado este, con su `meta.json` y su encargo en `t`."""
        path = self.folder.path(self.session, self.cwd).with_suffix("") / "subagents" / f"agent-{id}.jsonl"
        child = Transcript(self.folder, path, self.session, self.cwd, self.start, id, effort, self.depth + 1)
        if meta:
            facts = {"agentType": kind, "description": name, "toolUseId": "toolu_" + id,
                     "spawnDepth": child.depth, "model": model, "effort": effort, "finished": True, **more}
            if self.agent_id:
                facts["parentAgentId"] = self.agent_id
            path.with_suffix(".meta.json").write_text(json.dumps(facts, ensure_ascii=False), "utf-8")
        return child.user(t, task)

    def launch(self, t, id, tokens=(10, 20), **more):
        """Este agente lanza otro: su llamada a `Agent` y el agente, que nace en el mismo momento."""
        self.call(t, "Agent", "toolu_" + id, tokens=tokens)
        return self.agent(t, id, **more)


class Folder:
    """Una carpeta `~/.claude/projects` inventada, dentro de su propio HOME."""

    def __init__(self, home):
        self.home, self.root, self.count = home, home / ".claude" / "projects", 0
        self.root.mkdir(parents=True)

    def new(self, prefix):
        self.count += 1
        return f"{prefix}{self.count:05d}"

    def path(self, session, cwd):
        return self.root / cwd.replace("/", "-") / f"{session}.jsonl"

    def session(self, id=ONE, cwd="/home/ana/shop", start=START):
        return Transcript(self, self.path(id, cwd), id, cwd, start)


# ───────────────────────────── Ejecutar y comparar ─────────────────────────────


class Fail(Exception):
    """No salió lo que se esperaba."""

    def __init__(self, want, got):
        super().__init__(want, got)
        self.want, self.got = want, got


class Skip(Exception):
    """Aquí no se puede comprobar, y se dice por qué."""


class Either:
    """Vale cualquiera: la petición no dice cuál."""

    def __init__(self, *options):
        self.options = options

    def __str__(self):
        return " o ".join(shown(option) for option in self.options)


class Between:
    """Vale cualquiera entre estos dos."""

    def __init__(self, low, high):
        self.low, self.high = low, high

    def __str__(self):
        return f"entre {shown(self.low)} y {shown(self.high)}"


def equal(want, got):
    """Si es lo que se esperaba. Un dinero, que aquí siempre es un `float`, con medio céntimo de margen."""
    if isinstance(want, Either):
        return any(equal(option, got) for option in want.options)
    if isinstance(want, Between):
        return type(got) is type(want.low) and want.low <= got <= want.high
    if isinstance(want, dict):
        return isinstance(got, dict) and all(key in got and equal(want[key], got[key]) for key in want)
    if isinstance(want, (list, tuple)):
        return isinstance(got, (list, tuple)) and len(want) == len(got) and all(map(equal, want, got))
    if isinstance(want, bool) or isinstance(got, bool) or want is None:
        return want is got
    if isinstance(want, float):
        return isinstance(got, (int, float)) and abs(want - got) < 0.005
    return want == got


def shown(value):
    """Un valor en corto, para la línea de su comprobación."""
    if isinstance(value, dict):
        items = ((shown(key), shown(item), isinstance(item, dict)) for key, item in value.items())
        return " ".join(f"{key}=({item})" if inside else f"{key}={item}" for key, item, inside in items) or "nada"
    if isinstance(value, (list, tuple)):
        return "[" + ", ".join(map(shown, value)) + "]"
    if value is None:
        return "null"
    return re.sub(r"\b([0-9a-f]{4})[0-9a-f]{4}(-[0-9a-f]{4}){3}-[0-9a-f]{12}\b", r"\1…", str(value))


def short(text, size):
    text = " ".join(str(text).split())
    return text if len(text) <= size else text[: size - 1] + "…"


def pick(row, *names):
    """Los campos que se dicen de una fila. `tokens.input` es el `input` de `tokens`."""
    found = {}
    for name in names:
        value = row
        for part in name.split("."):
            value = value.get(part, "no está") if isinstance(value, dict) else "no está"
        found[name] = value
    return found


def rows_of(row, field):
    """La lista de objetos de un campo, o vacía si no es eso."""
    value = row.get(field)
    return [item for item in value if isinstance(item, dict)] if isinstance(value, list) else []


def by(rows, field):
    return {row.get(field): row for row in rows if isinstance(row.get(field), (str, int))}


def instant(value):
    """Una fecha, escrita siempre igual para compararla. Cómo se escribe lo mira `list`."""
    try:
        when = dt.datetime.fromisoformat(value.replace("Z", "+00:00")).astimezone(dt.timezone.utc)
    except (AttributeError, ValueError):
        return value
    return when.strftime("%Y-%m-%dT%H:%M:%S.") + f"{when.microsecond // 1000:03d}Z"


def zone(name):
    """La zona horaria para TZ; si el ordenador no tiene esa ciudad, con su diferencia en diciembre."""
    fixed = {"America/New_York": "EST5", "Asia/Tokyo": "JST-9", "UTC": "UTC0"}
    return name if os.path.exists(f"/usr/share/zoneinfo/{name}") else fixed[name]


def objects(text):
    """Los objetos de un texto JSON, que puede ser uno o una lista de ellos."""
    try:
        value = json.loads(text)
    except ValueError:
        return []
    return [item for item in (value if isinstance(value, list) else [value]) if isinstance(item, dict)]


class Run:
    """Lo que hizo el programa una vez."""

    def __init__(self, code, out, err):
        self.code, self.out, self.err = code, out, err

    def __str__(self):
        said = short(self.err.strip().split("\n")[0], 60) or "nada en los errores"
        return f"código {self.code}, {len(self.out.split())} palabras en la salida; {said}"

    def rows(self):
        """Los objetos de la salida. Aquí se perdona cómo vengan: que sea uno por línea lo mira `manners`."""
        found = []
        for text in self.out.splitlines():
            found += objects(text)
        return found or objects(self.out)


def crashed(code, said):
    """Si se rompió: cómo acaba y qué escribe un programa de Rust, o de Python, que se sale por donde no debía."""
    return code in (101, 134, -signal.SIGABRT, -signal.SIGSEGV) or bool(re.search(r"panicked|Traceback", said))


class Work:
    """Lo que tiene a mano una comprobación: el programa, una carpeta suya y dónde apuntar lo que mira."""

    def __init__(self, program, tmp):
        self.program, self.tmp, self.big, self.count, self.notes = program, tmp, tmp.parent / "big", 0, []
        self.home, self.cwd = self.place("home"), self.place("cwd")

    def place(self, name="d"):
        """Una carpeta nueva y vacía."""
        self.count += 1
        path = self.tmp / f"{name}{self.count}"
        path.mkdir()
        return path

    def folder(self):
        return Folder(self.place("mac"))

    def prices(self, text=PRICES):
        self.count += 1
        path = self.tmp / f"prices{self.count}.toml"
        path.write_text(text)
        return path

    # Ejecutar.

    def run(self, *args, tz="UTC", home=None, cwd=None, **env):
        """El programa con esto y nada más, en un sitio vacío y sin nada de este ordenador."""
        clean = {key: os.environ[key] for key in KEPT if key in os.environ}
        clean.update(HOME=str(home or self.home), TZ=zone(tz), TERM="xterm-256color", LANG="en_US.UTF-8")
        clean.update({key: str(value) for key, value in env.items()})
        process = subprocess.Popen(
            [*self.program, *map(str, args)], stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
            stderr=subprocess.PIPE, env=clean, cwd=cwd or self.cwd, start_new_session=True)
        try:
            out, err = process.communicate(timeout=LIMIT)
        except subprocess.TimeoutExpired:
            os.killpg(process.pid, signal.SIGKILL)
            process.communicate()
            raise Fail("que acabe", f"seguía a los {LIMIT} s") from None
        return Run(process.returncode, out.decode("utf-8", "replace"), err.decode("utf-8", "replace"))

    def ask(self, folder, *args, prices=PRICES, **more):
        """Una orden, con `--from` y con precios, y lo que contesta para leer."""
        extra = ["--prices", self.prices(prices)] if prices else []
        return self.run(*args, "--from", folder.root, *extra, **more)

    def rows(self, folder, *args, **more):
        """Los objetos que contesta una orden con `--json`."""
        run = self.ask(folder, *args, "--json", **more)
        rows = run.rows()
        if not rows:
            raise Fail("objetos JSON", str(run))
        return rows

    def row(self, folder, *args, **more):
        """El primero, para cuando solo hay uno."""
        return self.rows(folder, *args, **more)[0]

    def main(self, folder, *args, **more):
        """La fila del agente principal de `show`, en una sesión donde está él solo."""
        agents = rows_of(self.row(folder, "show", ONE, *args, **more), "by_agent")
        return by(agents, "agent").get("main") or (agents[0] if len(agents) == 1 else {})

    # Comparar.

    def same(self, want, got, about=""):
        """Apunta lo que se esperaba y lo que salió, y para aquí si no es lo mismo."""
        about = about and about + ": "
        self.notes.append((about + shown(want), about + shown(got)))
        if equal(want, got):
            return
        if isinstance(want, dict) and isinstance(got, dict):  # solo lo que no cuadra
            wrong = [key for key in want if not (key in got and equal(want[key], got[key]))]
            want = {key: want[key] for key in wrong}
            got = {key: got.get(key, "no está") for key in wrong}
        raise Fail(about + shown(want), about + shown(got))

    def need(self, right, want, got):
        """Apunta algo que se cumple o no, dicho con palabras."""
        self.notes.append((want, want if right else got))
        if not right:
            raise Fail(want, shown(got))


# ───────────────────────────── La lista de comprobaciones ─────────────────────────────


class Quote:
    def __init__(self, source, text):
        self.source, self.text = source, text


def asks(text):
    return Quote("petición", text)


def says(text):
    return Quote("formato", text)


def lab(text):
    return Quote("arquitectura", text)


def assumed(text):
    return Quote("no está escrito", text)


class Check:
    def __init__(self, group, name, quotes, function):
        self.group, self.name, self.quotes, self.function = group, name, quotes, function


CHECKS = []


def check(group, name, *quotes):
    """Apunta una comprobación con las frases de las que sale."""

    def keep(function):
        CHECKS.append(Check(group, name, quotes, function))
        return function

    return keep


# ───────────────────────────── list ─────────────────────────────


@check("list", "de la más nueva a la más vieja", asks("mis sesiones, de la más nueva a la más vieja"))
def _(w):
    # Se escriben en el orden 1, 3 y 2 de diciembre, y los ids tampoco van por fecha.
    # De la más nueva a la más vieja: la del 3 (1000…), la del 2 (9000…) y la del 1 (5000…).
    f = w.folder()
    for head, day in (("5", 1), ("1", 3), ("9", 2)):
        f.session(uid(head), start=f"2026-12-0{day}T10:00:00").person(0).reply(10)
    w.same([uid("1"), uid("9"), uid("5")], [row.get("session") for row in w.rows(f, "list")])


@check("list", "el proyecto sale de cwd, no de la carpeta",
       asks("`project` (la última carpeta de donde se trabajó)"),
       says("El nombre de la carpeta no dice bien la ruta (`/home/ana/shop` y `/home/ana-shop` dan la misma): "
            "el proyecto sale del campo `cwd` de las líneas."))
def _(w):
    # Las dos sesiones están en la misma carpeta, `-home-ana-shop`: solo `cwd` dice de cuál es cada una.
    f = w.folder()
    f.session(ONE, cwd="/home/ana/shop").person(0).reply(10)
    f.session(TWO, cwd="/home/ana-shop").person(0).reply(10)
    found = {id: row.get("project") for id, row in by(w.rows(f, "list"), "session").items()}
    w.same({ONE: "shop", TWO: "ana-shop"}, found)


@check("list", "las fechas, en UTC y con milisegundos",
       asks("las fechas, en UTC, como `2026-12-01T10:00:00.000Z`"))
def _(w):
    # Empieza a las 10:00:00 + 0,25 s y acaba a las 10:00:00 + 90,5 s = 10:01:30,500. El ordenador está
    # en Tokio, nueve horas por delante, y eso no se nota: van en UTC.
    f = w.folder()
    f.session().person(0.25).reply(90.5)
    w.same({"started": "2026-12-01T10:00:00.250Z", "ended": "2026-12-01T10:01:30.500Z"},
           pick(w.row(f, "list", tz="Asia/Tokyo"), "started", "ended"))


@check("list", "cuánto duró, cuánto trabajó y cuánto esperó",
       asks("va del primer tramo al final del último, y **`waiting_ms`** es lo que queda: `elapsed_ms - working_ms`"),
       asks("Los tiempos son enteros en milisegundos"))
def _(w):
    # Tramos: de 0 a 60,25 s y de 300 a 330,5 s.
    # elapsed = 330,5 − 0 = 330 500 ms; working = 60 250 + 30 500 = 90 750 ms; waiting = 239 750 ms.
    f = w.folder()
    f.session().person(0).reply(60.25).person(300).reply(330.5)
    got = pick(w.row(f, "list"), "elapsed_ms", "working_ms", "waiting_ms")
    w.same({"elapsed_ms": 330_500, "working_ms": 90_750, "waiting_ms": 239_750}, got)
    w.same(["int"] * 3, [type(value).__name__ for value in got.values()], "tipo")


@check("list", "una vuelta por cada mensaje de la persona",
       asks("empieza con cada mensaje de la persona y llega hasta el siguiente"),
       says("con `promptSource` `typed`, `queued` o `sdk`. El contenido es un texto, o una lista con textos e imágenes"))
def _(w):
    # Cuatro mensajes de la persona, uno de cada manera: escrito, en cola, por el sdk y con una imagen.
    f = w.folder()
    m = f.session()
    m.person(0).reply(10)
    m.person(20, source="queued").reply(30)
    m.person(40, source="sdk").reply(50)
    m.person(60, [{"type": "text", "text": "Mira"},
                  {"type": "image", "source": {"type": "base64", "media_type": "image/png", "data": "iVBORw0KGgo="}}])
    m.reply(70)
    w.same({"rounds": 4}, pick(w.row(f, "list"), "rounds"))


@check("list", "cuántos agentes, sin contar el principal", asks("`agents` (sin contar el principal)"))
def _(w):
    # En una sesión el principal lanza un agente, y ese lanza otro: hubo 2. En la otra, ninguno.
    f = w.folder()
    m = f.session(ONE).person(0)
    a = m.launch(10, "a1")
    a.launch(12, "b2").reply(20)
    a.result(20, "toolu_b2").reply(25)
    m.result(25, "toolu_a1").reply(30)
    f.session(TWO).person(0).reply(10)
    found = {id: row.get("agents") for id, row in by(w.rows(f, "list"), "session").items()}
    w.same({ONE: 2, TWO: 0}, found)


@check("list", "tres líneas de una respuesta son una petición",
       asks("cada `message.id` una sola vez, aunque ocupe varias líneas"),
       says("Una respuesta ocupa varias líneas, una por bloque, todas con el mismo `message.id` y el mismo `usage`"))
def _(w):
    # `msg_a` ocupa tres líneas (piensa, dice y usa una herramienta) y `msg_b`, una: son 2 peticiones,
    # con 100 + 7 = 107 tokens de entrada, y no 3 × 100 + 7.
    f = w.folder()
    m = f.session().person(0)
    m.reply(1, (100, 0), id="msg_a", block={"type": "thinking", "thinking": "…"})
    m.reply(2, (100, 0), id="msg_a")
    m.call(3, "Bash", "t1", tokens=(100, 0), id="msg_a").result(4, "t1")
    m.reply(5, (7, 0), id="msg_b")
    w.same({"requests": 2, "tokens.input": 107}, pick(w.row(f, "list"), "requests", "tokens.input"))


@check("list", "los tokens y el coste, con los de sus agentes",
       asks("`cost_usd` (número, o `null` si falta el precio de algún modelo), `cost_known_usd` (la parte que sí se sabe)"))
def _(w):
    # Con opus, a 4 $ el millón de entrada y 20 $ el de salida:
    #   lanzar el agente: 1 000 000 y 100 000 → 4 + 2 = 6 $
    #   el agente:          500 000 y 200 000 → 2 + 4 = 6 $
    #   acabar:             250 000 y  50 000 → 1 + 1 = 2 $
    # Entrada 1 750 000, salida 350 000, 3 peticiones, 14 $, y se sabe todo.
    f = w.folder()
    m = f.session().person(0)
    m.launch(10, "a1", tokens=(1_000_000, 100_000)).reply(20, (500_000, 200_000))
    m.result(20, "toolu_a1").reply(30, (250_000, 50_000))
    w.same({"requests": 3, "tokens.input": 1_750_000, "tokens.output": 350_000,
            "cost_usd": 14.0, "cost_known_usd": 14.0, "no_price": []},
           pick(w.row(f, "list"), "requests", "tokens.input", "tokens.output",
                "cost_usd", "cost_known_usd", "no_price"))


@check("list", "--project", asks("Con `--project TEXTO`, `--since FECHA`, `--until FECHA` y `--limit N`."))
def _(w):
    # El texto es el nombre entero de uno de los dos proyectos. Si vale un trozo, la petición no lo dice.
    f = w.folder()
    f.session(ONE, cwd="/home/ana/shop").person(0).reply(10)
    f.session(TWO, cwd="/home/ana/garden").person(0).reply(10)
    w.same([TWO], [row.get("session") for row in w.rows(f, "list", "--project", "garden")])


@check("list", "--since y --until", asks("Con `--project TEXTO`, `--since FECHA`, `--until FECHA` y `--limit N`."))
def _(w):
    # Sesiones del 1, del 3 y del 5; se pregunta por el 2 y por el 4, donde no hay ninguna, porque la
    # petición no dice si el día que se escribe entra.
    f = w.folder()
    for id, day in ((ONE, 1), (TWO, 3), (THREE, 5)):
        f.session(id, start=f"2026-12-0{day}T10:00:00").person(0).reply(10)
    for args, want in ((["--since", "2026-12-02"], [THREE, TWO]), (["--until", "2026-12-04"], [TWO, ONE]),
                       (["--since", "2026-12-02", "--until", "2026-12-04"], [TWO])):
        found = {row.get("session") for row in w.rows(f, "list", *args)}
        w.same(sorted(want), sorted(map(str, found)), " ".join(args))


@check("list", "los días de los filtros son los del ordenador", asks("**El día** es el de la zona horaria del ordenador."))
def _(w):
    # Una sesión a las 22:00 UTC del 1 de diciembre y otra a las 03:00 UTC del 2. En Tokio, 9 horas más, las dos
    # son del 2, y hasta el 1 no hay ninguna; en Nueva York, 5 menos, las dos son del 1, y desde el 2 tampoco.
    # Con eso da igual si el día que se escribe entra. Las otras dos están para que haya algo que contestar.
    f = w.folder()
    early, late = uid("1"), uid("9")
    for id, start in ((ONE, "2026-12-01T22:00:00"), (TWO, "2026-12-02T03:00:00"),
                      (early, "2026-11-20T12:00:00"), (late, "2026-12-10T12:00:00")):
        f.session(id, start=start).person(0).reply(10)
    for city, args, want in (("Asia/Tokyo", ("--until", "2026-12-01"), early),
                             ("America/New_York", ("--since", "2026-12-02"), late)):
        found = [row.get("session") for row in w.rows(f, "list", *args, tz=city)]
        w.same([want], found, f"{city}, {' '.join(args)}")


@check("list", "--limit", asks("Con `--project TEXTO`, `--since FECHA`, `--until FECHA` y `--limit N`."))
def _(w):
    # De tres sesiones, las dos más nuevas, que son las primeras de la lista. En qué orden lo mira la primera.
    f = w.folder()
    for id, day in ((ONE, 1), (TWO, 2), (THREE, 3)):
        f.session(id, start=f"2026-12-0{day}T10:00:00").person(0).reply(10)
    found = {str(row.get("session")) for row in w.rows(f, "list", "--limit", "2")}
    w.same(sorted([TWO, THREE]), sorted(found))


@check("list", "sin --from, la carpeta de Claude Code",
       asks("de dónde se leen; si no se dice, la de Claude Code de este ordenador"),
       asks("Claude Code deja en `~/.claude/projects` un fichero por sesión"))
def _(w):
    f = w.folder()
    f.session().person(0).reply(10)
    run = w.run("list", "--json", "--prices", w.prices(), home=f.home)
    w.same([ONE], [row.get("session") for row in run.rows()])


# ───────────────────────────── show ─────────────────────────────


def lacking(w, folder, row, name=""):
    """Los campos de `list` que no están en esta fila. El que tampoco está en `list` lo notan las de `list`."""
    missing = [field for field in LIST_FIELDS if field not in row]
    known = [field for found in w.ask(folder, "list", "--json").rows() for field in found] if missing else []
    return [name + field for field in missing if field in known]


@check("show", "una sesión por su id o por el principio",
       asks("La sesión se dice con su id o con el principio de su id."))
def _(w):
    f = w.folder()
    f.session(ONE).person(0).reply(10)
    f.session(TWO).person(0).reply(10)
    for text, want in ((TWO, TWO), (ONE[:4], ONE), (TWO[:10], TWO)):
        w.same([want], [row.get("session") for row in w.rows(f, "show", text)], shown(text))


@check("show", "lleva los campos de list", asks("**`show`**, uno solo: los de `list` y además"))
def _(w):
    f = w.folder()
    f.session().person(0).reply(10)
    row = w.row(f, "show", ONE)
    more = ("by_round", "by_agent", "by_tool", "at_once", "path")
    w.same([], [*lacking(w, f, row), *(field for field in more if field not in row)], "faltan")


@check("show", "vuelta a vuelta", asks("`by_round`: `n`, `started`, `ended`, `working_ms`, `requests`, `cost_usd`"))
def _(w):
    # Primera: de 0 a 60 s, una petición de 1 000 000 de entrada = 4 $.
    # Segunda: de 300 a 330 s, dos peticiones: 100 000 y 50 000 de salida = 2 + 1 = 3 $.
    # La primera acaba en algún momento entre su última línea (60) y el siguiente mensaje (300): vale
    # cualquiera de los dos. Los números van seguidos; si empiezan en 0 o en 1 no lo dice.
    f = w.folder()
    m = f.session().person(0).reply(60, (M, 0))
    m.person(300).call(310, "Bash", "t1", tokens=(0, 100_000)).result(320, "t1").reply(330, (0, 50_000))
    rounds = rows_of(w.row(f, "show", ONE), "by_round")
    w.same([{"working_ms": 60_000, "requests": 1, "cost_usd": 4.0},
            {"working_ms": 30_000, "requests": 2, "cost_usd": 3.0}],
           [pick(r, "working_ms", "requests", "cost_usd") for r in rounds])
    w.same([clock(0), clock(300)], [instant(r.get("started")) for r in rounds], "started")
    w.same([Between(clock(60), clock(300)), clock(330)], [instant(r.get("ended")) for r in rounds], "ended")
    w.same(Either([0, 1], [1, 2]), [r.get("n") for r in rounds], "n")


@check("show", "un aviso de que algo ha acabado no es una vuelta",
       says("no siempre la escribe una persona"),
       says("Aviso de que un agente o una orden ha acabado | `promptSource` `system` y `origin` `{\"kind\":\"task-notification\"}`"))
def _(w):
    # La persona escribe dos veces. En la primera, una orden de fondo acaba a los 40 s, entra el aviso y
    # Claude sigue: eso es de la misma vuelta, que hace 3 peticiones (en 5, en 10 y en 50). La segunda, 1.
    f = w.folder()
    m = f.session().person(0).call(5, "Bash", "t1").result(5, "t1").reply(10)
    m.notice(40).reply(50)
    m.person(100).reply(130)
    row = w.row(f, "show", ONE)
    w.same({"rounds": 2}, pick(row, "rounds"))
    w.same([3, 1], [r.get("requests") for r in rows_of(row, "by_round")], "by_round, requests")


@check("show", "órdenes con barra y recordatorios no son vueltas",
       says("`isMeta` verdadero, o sin `promptSource` y con un texto que empieza por `<command-name>`, "
            "`<local-command-stdout>` o `<local-command-caveat>`. Tampoco es un mensaje para nadie"))
def _(w):
    # La persona escribe una vez. Lo demás lo pone el programa.
    f = w.folder()
    m = f.session().person(0).reply(10)
    m.user(20, "<local-command-caveat>Lo de abajo es de órdenes</local-command-caveat>")
    m.user(20, "<command-name>/model</command-name>\n<command-args></command-args>")
    m.user(21, "<local-command-stdout>Cambiado</local-command-stdout>")
    m.user(22, "Recuerda esto", isMeta=True)
    m.user(23, [{"type": "text", "text": "Y esto"}], isMeta=True)
    w.same({"rounds": 1}, pick(w.row(f, "show", ONE), "rounds"))


@check("show", "un resumen, una interrupción y otra sesión no son vueltas",
       says("`isCompactSummary` verdadero, justo después de una línea `system` con `subtype` `compact_boundary`. "
            "No es un mensaje para nadie"),
       says("Una lista con un texto que empieza por `[Request interrupted`. No empieza nada"),
       says("Mensaje de otra sesión | `origin` `{\"kind\":\"peer\"}`"))
def _(w):
    # En las tres sesiones la persona escribe una sola vez.
    f = w.folder()
    f.session(ONE).person(0).reply(10).compact(11).reply(20)
    m = f.session(TWO).person(0).call(5, "Bash", "t1").result(8, "t1", error=True)
    m.user(8, [{"type": "text", "text": "[Request interrupted by user for tool use]"}])
    f.session(THREE).person(0).reply(10).peer(40).reply(50)
    for name, id in (("resumen", ONE), ("interrupción", TWO), ("otra sesión", THREE)):
        w.same({"rounds": 1}, pick(w.row(f, "show", id), "rounds"), name)


@check("show", "cuánto tardó cada herramienta",
       asks("va de la línea con el `tool_use` a la línea con su `tool_result`"),
       asks("`by_tool`: `tool`, `calls`, `failed`, `unfinished`, `total_ms`, `longest_ms`"),
       says("(`tool_use_id`, y `is_error` si falló). Una línea puede traer varios"))
def _(w):
    # Bash: de 10 a 25 = 15 s, y de 30 a 35 = 5 s, que falla. Son 2, 1 fallida, 20 s en total y 15 la que más.
    # Read empieza en 40 y Grep en 41, y los dos resultados llegan en la misma línea, en 50: 10 s y 9 s.
    f = w.folder()
    m = f.session().person(0)
    m.call(10, "Bash", "t1").result(25, "t1")
    m.call(30, "Bash", "t2").result(35, "t2", error=True)
    m.call(40, "Read", "t3").call(41, "Grep", "t4").result(50, "t3", "t4").reply(60)
    tools = by(rows_of(w.row(f, "show", ONE), "by_tool"), "tool")
    for name, want in (("Bash", (2, 1, 0, 20_000, 15_000)), ("Read", (1, 0, 0, 10_000, 10_000)),
                       ("Grep", (1, 0, 0, 9_000, 9_000))):
        fields = ("calls", "failed", "unfinished", "total_ms", "longest_ms")
        w.same(dict(zip(fields, want)), pick(tools.get(name, {}), *fields), name)


@check("show", "la herramienta que no acabó no tiene tiempo",
       asks("La que no tiene resultado no acabó: se cuenta aparte y no tiene tiempo."))
def _(w):
    # Una acaba, de 10 a 20 = 10 s. De la otra, en 30, no hay resultado, y la sesión sigue hasta 90.
    # Si `calls` cuenta también la que no acabó no lo dice: valen 1 y 2.
    f = w.folder()
    m = f.session().person(0)
    m.call(10, "Bash", "t1").result(20, "t1").call(30, "Bash", "t2").reply(90)
    tools = by(rows_of(w.row(f, "show", ONE), "by_tool"), "tool")
    w.same({"calls": Either(1, 2), "unfinished": 1, "total_ms": 10_000, "longest_ms": 10_000},
           pick(tools.get("Bash", {}), "calls", "unfinished", "total_ms", "longest_ms"))


@check("show", "quién es cada agente",
       asks("`agent` (`main` o su id), `name` (su descripción, o `null`), `type`, `parent` (`main`, un id o `null`), "
            "`effort`, `models`"),
       says("`agent-….meta.json`: `{\"agentType\":\"general-purpose\",\"description\":\"Look for the slow test\""))
def _(w):
    f = w.folder()
    m = f.session().person(0)
    a = m.launch(10, "a1b2c3", name="Look for the slow test", kind="Explore", effort="high", model=HAIKU)
    a.reply(20, model=HAIKU)
    m.result(20, "toolu_a1b2c3").reply(30)
    agents = by(rows_of(w.row(f, "show", ONE), "by_agent"), "agent")
    w.same(["a1b2c3", "main"], sorted(map(str, agents)), "agent")
    w.same({"name": "Look for the slow test", "type": "Explore", "effort": "high", "models": [HAIKU]},
           pick(agents["a1b2c3"], "name", "type", "effort", "models"))


@check("show", "el esfuerzo y los modelos del principal salen de sus líneas",
       asks("`agent` (`main` o su id), `name` (su descripción, o `null`), `type`, `parent` (`main`, un id o `null`), "
            "`effort`, `models`"),
       says('"isSidechain":false,"effort":"medium","message":{"id":"msg_01","role":"assistant","model":"claude-opus-5-6"'))
def _(w):
    # El principal no tiene `meta.json`, y cada una de sus líneas `assistant` lo dice: esfuerzo alto y dos modelos.
    f = w.folder()
    m = f.session().person(0)
    m.effort = "high"
    m.reply(10).reply(20, model=HAIKU)
    w.same({"effort": "high", "models": Either([OPUS, HAIKU], [HAIKU, OPUS])}, pick(w.main(f), "effort", "models"))


@check("show", "lo que hizo y costó cada agente",
       asks("agente a agente (cuándo, cuánto trabajó cada uno, sus tokens y su coste)"),
       asks("`stretches` (cuántos tramos), `working_ms`, `requests`, `tokens`, `cost_usd`, `tools` (cuántas usó)"))
def _(w):
    # El principal hace 2 peticiones: lanzarlo, 1 000 000 de entrada = 4 $, y acabar, 100 000 de salida = 2 $.
    # Son 6 $.
    # El agente hace 3: dos de 250 000 de entrada = 1 + 1 $, y una de 50 000 de salida = 1 $. Son 3 $,
    # 500 000 de entrada y 50 000 de salida. Usa dos herramientas distintas, una vez cada una: 2, se cuente
    # como se cuente.
    # El agente trabaja de 10 a 50 s; el principal, de 0 a 60.
    f = w.folder()
    m = f.session().person(0)
    a = m.launch(10, "a1", tokens=(M, 0))
    a.call(20, "Bash", "t1", tokens=(250_000, 0)).result(30, "t1")
    a.call(31, "Read", "t2", tokens=(250_000, 0)).result(32, "t2").reply(50, (0, 50_000))
    m.result(50, "toolu_a1").reply(60, (0, 100_000))
    agents = by(rows_of(w.row(f, "show", ONE), "by_agent"), "agent")
    for id, start, end, want in (("main", 0, 60, (60_000, 2, 6.0, M, 100_000)),
                                 ("a1", 10, 50, (40_000, 3, 3.0, 500_000, 50_000))):
        fields = ("working_ms", "requests", "cost_usd", "tokens.input", "tokens.output")
        row = agents.get(id, {})
        w.same(dict(zip(fields, want)), pick(row, *fields), id)
        w.same([clock(start), clock(end)], [instant(row.get("started")), instant(row.get("ended"))], id)
    w.same({"tools": 2}, pick(agents["a1"], "tools"), "a1")


@check("show", "un agente sin meta.json está igual, sin nombre",
       says("Puede faltar el fichero, o cualquier campo."), asks("`name` (su descripción, o `null`)"))
def _(w):
    # Del primero falta el fichero; del segundo, la descripción.
    f = w.folder()
    m = f.session().person(0)
    m.agent(10, "a1", meta=False).reply(30)
    m.agent(10, "b2").reply(40).path.with_suffix(".meta.json").write_text('{"agentType":"Explore"}')
    m.reply(50)
    agents = by(rows_of(w.row(f, "show", ONE), "by_agent"), "agent")
    w.same({"name": None, "working_ms": 20_000}, pick(agents.get("a1", {}), "name", "working_ms"), "a1")
    w.same({"name": None, "type": "Explore", "working_ms": 30_000},
           pick(agents.get("b2", {}), "name", "type", "working_ms"), "b2")


# ───────────────────────────── agents ─────────────────────────────


@check("agents", "las líneas de otros tipos no alargan un tramo",
       asks("acaban con la última línea suya de tipo `assistant`, o `user` con un `tool_result`, antes del siguiente "
            "mensaje para él"),
       says("no cuentan para nada de lo que se pide"))
def _(w):
    # Una línea `system` en 0, la persona en 60, la respuesta en 100, y otras dos en 500 y en 600.
    # El tramo es de 60 a 100 = 40 s, y la sesión también dura eso.
    f = w.folder()
    m = f.session().line("system", 0, subtype="informational", content="Aviso")
    m.person(60).reply(100)
    m.line("system", 500, subtype="turn_duration").line("attachment", 600, attachment={"type": "x"})
    row = w.main(f)
    w.same({"stretches": 1, "working_ms": 40_000}, pick(row, "stretches", "working_ms"))
    w.same([clock(60), clock(100)], [instant(row.get("started")), instant(row.get("ended"))])
    w.same({"elapsed_ms": 40_000}, pick(w.row(f, "show", ONE), "elapsed_ms"))


@check("agents", "un tramo puede acabar en un resultado",
       asks("acaban con la última línea suya de tipo `assistant`, o `user` con un `tool_result`"))
def _(w):
    # La herramienta se pide en 10 y contesta en 45, y ahí se cerró la sesión: 45 s, y no 10.
    f = w.folder()
    f.session().person(0).call(10, "Bash", "t1").result(45, "t1")
    w.same({"stretches": 1, "working_ms": 45_000}, pick(w.main(f), "stretches", "working_ms"))


@check("agents", "un mensaje que no provoca nada no es un tramo",
       asks("Un mensaje que no provoca nada no es un tramo."))
def _(w):
    # Trabaja de 0 a 10. En 100 la persona escribe otra vez y no hay nada más: un tramo, que acaba en 10.
    f = w.folder()
    f.session().person(0).reply(10).person(100)
    row = w.main(f)
    w.same({"stretches": 1, "working_ms": 10_000}, pick(row, "stretches", "working_ms"))
    w.same({"elapsed_ms": 10_000, "waiting_ms": 0}, pick(w.row(f, "show", ONE), "elapsed_ms", "waiting_ms"))


@check("agents", "un aviso y un mensaje de otra sesión empiezan un tramo",
       asks("un mensaje de otro agente o el aviso de que algo ha acabado"),
       says("menos un mensaje de otra sesión (`origin` `peer`), que sí es un mensaje para el principal"))
def _(w):
    # En las dos sesiones: de 0 a 10; en 40 llega lo que sea, y sigue hasta 55. 10 + 15 = 25 s en 2 tramos.
    for name in ("notice", "peer"):
        f = w.folder()
        m = f.session().person(0).reply(10)
        getattr(m, name)(40).reply(55)
        w.same({"stretches": 2, "working_ms": 25_000}, pick(w.main(f), "stretches", "working_ms"),
               {"notice": "aviso", "peer": "otra sesión"}[name])


@check("agents", "un mensaje a mitad de una herramienta corta el tramo",
       asks("acaban con la última línea suya de tipo `assistant`, o `user` con un `tool_result`, antes del siguiente "
            "mensaje para él"))
def _(w):
    # La herramienta se pide en 10, la persona escribe en 25, el resultado llega en 40 y la respuesta, en 50. La
    # última línea antes de ese mensaje es la de 10: de 0 a 10 y de 25 a 50 = 10 + 25 = 35 s, en 2 tramos.
    f = w.folder()
    f.session().person(0).call(10, "Bash", "t1").person(25, source="queued").result(40, "t1").reply(50)
    w.same({"stretches": 2, "working_ms": 35_000}, pick(w.main(f), "stretches", "working_ms"))


@check("agents", "un agente que sigue una hora después",
       says("Un subagente que ha acabado puede recibir otro mensaje y seguir en el mismo fichero, minutos u horas después."),
       says("Otra línea `user` de su fichero con un texto, con `isMeta` verdadero"))
def _(w):
    # Trabaja de 10 a 30 = 20 s y, con otro mensaje, de 3610 a 3640 = 30 s: 50 s en 2 tramos. La hora de
    # en medio no la trabaja.
    f = w.folder()
    m = f.session().person(0)
    a = m.launch(10, "a1").reply(30)
    m.result(30, "toolu_a1").reply(40)
    a.again(3610).reply(3640)
    row = by(rows_of(w.row(f, "show", ONE), "by_agent"), "agent").get("a1", {})
    w.same({"stretches": 2, "working_ms": 50_000}, pick(row, "stretches", "working_ms"))
    w.same([clock(10), clock(3640)], [instant(row.get("started")), instant(row.get("ended"))])


@check("agents", "ni un resumen ni un recordatorio cortan un tramo",
       says("No es un mensaje para nadie"), says("Tampoco es un mensaje para nadie"))
def _(w):
    # Los tres trabajan de 0 a 30 en un solo tramo. Si lo que entra en 25 lo cortase, serían de 0 a 10 y de 25 a
    # 30 = 15 s en 2.
    f = w.folder()
    m = f.session(ONE).person(0).reply(10).compact(25).reply(30)
    f.session(TWO).person(0).reply(10).user(25, "Recuerda esto", isMeta=True).reply(30)
    m.agent(0, "a1").reply(10).compact(25).reply(30)
    for name, id, agent in (("resumen", ONE, "main"), ("recordatorio", TWO, "main"), ("resumen de un agente", ONE, "a1")):
        row = by(rows_of(w.row(f, "show", id), "by_agent"), "agent").get(agent, {})
        w.same({"stretches": 1, "working_ms": 30_000}, pick(row, "stretches", "working_ms"), name)


@check("agents", "lo que se solapa no se suma dos veces",
       asks("El de la sesión es el tiempo en que trabaja al menos uno: lo que se solapa no se suma dos veces."))
def _(w):
    # El principal lanza dos agentes de fondo, en 5 y en 10, y acaba en 10. El primero trabaja de 5 a 40 y
    # el segundo de 10 a 60. Por separado, 10 + 35 + 50 = 95 s; la sesión, de 0 a 60 = 60 s y sin esperar.
    f = w.folder()
    m = f.session().person(0)
    m.launch(5, "a1").reply(40)
    m.result(5, "toolu_a1")
    m.launch(10, "b2").reply(60)
    m.result(10, "toolu_b2")
    row = w.row(f, "show", ONE)
    w.same({"working_ms": 60_000, "elapsed_ms": 60_000, "waiting_ms": 0},
           pick(row, "working_ms", "elapsed_ms", "waiting_ms"))
    each = {id: agent.get("working_ms") for id, agent in by(rows_of(row, "by_agent"), "agent").items()}
    w.same({"main": 10_000, "a1": 35_000, "b2": 50_000}, each)


def two_at_once(w):
    """El principal, de 0 a 70, espera a dos agentes que nacen en 10 y acaban en 40 y en 60."""
    f = w.folder()
    m = f.session().person(0)
    a, b = m.launch(10, "a1"), m.launch(10, "b2")
    a.reply(40)
    m.result(40, "toolu_a1")
    b.reply(60)
    m.result(60, "toolu_b2").reply(70)
    return f, m


@check("agents", "cuántos trabajaron a la vez",
       asks("`at_once`: `most` y `ms`, con cuánto tiempo trabajaron exactamente 0, 1, 2… agentes: `{\"0\": 1000, \"1\": 5000}`"),
       asks("De cada agente, y el principal es uno más"))
def _(w):
    # Principal de 0 a 70, a1 de 10 a 40 y b2 de 10 a 60; después nadie hasta 170, y el principal hasta 180.
    #   3 a la vez: de 10 a 40 = 30 s          2: de 40 a 60 = 20 s
    #   1: de 0 a 10, de 60 a 70 y de 170 a 180 = 30 s          0: de 70 a 170 = 100 s
    f, m = two_at_once(w)
    m.person(170).reply(180)
    at_once = w.row(f, "show", ONE).get("at_once")
    w.same({"most": 3, "ms": {"0": 100_000, "1": 30_000, "2": 20_000, "3": 30_000}}, at_once)


def path_of(row, start=START):
    """El `path`, con cada trozo como (agente, segundo en que empieza, segundos), y juntos los seguidos del
    mismo agente: en cuántos trozos se parte no lo dice."""
    zero = dt.datetime.fromisoformat(clock(0, start).replace("Z", "+00:00"))
    pieces = []
    for piece in rows_of(row, "path"):
        begin, ms = instant(piece.get("started")), piece.get("ms")
        try:
            at = (dt.datetime.fromisoformat(begin.replace("Z", "+00:00")) - zero).total_seconds()
        except (AttributeError, ValueError):
            raise Fail("trozos con `started`", shown(piece)) from None
        if not isinstance(ms, (int, float)):
            raise Fail("trozos con `ms`", shown(piece))
        if pieces and pieces[-1][0] == piece.get("agent") and pieces[-1][1] + pieces[-1][2] == at:
            pieces[-1][2] += ms / 1000
        elif ms:
            pieces.append([piece.get("agent"), at, ms / 1000])
    return [(agent, round(at, 3), round(seconds, 3)) for agent, at, seconds in pieces]


@check("agents", "path: cuando espera a dos, el rato es del último en acabar",
       asks("Cuando el principal espera a varios, ese rato es del último en acabar"))
def _(w):
    # Espera a los dos de 10 a 60, y el último en acabar es b2. Los agentes nacen en el momento justo de la
    # llamada y acaban en el de su resultado, para que no haya un rato que pueda ser de uno o de otro.
    f, _m = two_at_once(w)
    w.same([("main", 0, 10), ("b2", 10, 50), ("main", 60, 10)], path_of(w.row(f, "show", ONE)))


@check("agents", "path: y así también dentro de un agente", asks("y así también dentro de ellos"))
def _(w):
    # El principal espera a b2 de 10 a 60. b2 espera a c3 (de 20 a 30) y a d4 (de 20 a 50): ese rato es de d4.
    f = w.folder()
    m = f.session().person(0)
    b = m.launch(10, "b2")
    c, d = b.launch(20, "c3"), b.launch(20, "d4")
    c.reply(30)
    b.result(30, "toolu_c3")
    d.reply(50)
    b.result(50, "toolu_d4").reply(60)
    m.result(60, "toolu_b2").reply(70)
    w.same([("main", 0, 10), ("b2", 10, 10), ("d4", 20, 30), ("b2", 50, 10), ("main", 60, 10)],
           path_of(w.row(f, "show", ONE)))


@check("agents", "path: con agentes de fondo, uno detrás de otro",
       asks("el tiempo que trabajó la sesión, repartido sin huecos ni solapes entre los agentes"),
       says("En segundo plano, el `tool_result` llega enseguida y, cuando el agente acaba, entra un aviso."))
def _(w):
    # Aquí nunca trabajan dos a la vez, así que cada rato solo puede ser de uno: principal de 0 a 10, a1 de
    # 10 a 30, el aviso despierta al principal de 30 a 35, que lanza b2, de 35 a 60, y el principal acaba de
    # 60 a 70.
    f = w.folder()
    m = f.session().person(0)
    m.launch(10, "a1").reply(30)
    m.result(10, "toolu_a1").notice(30)
    m.launch(35, "b2").reply(60)
    m.result(35, "toolu_b2").notice(60).reply(70)
    w.same([("main", 0, 10), ("a1", 10, 20), ("main", 30, 5), ("b2", 35, 25), ("main", 60, 10)],
           path_of(w.row(f, "show", ONE)))


@check("agents", "path: cuadra con lo que trabajó la sesión",
       asks("el tiempo que trabajó la sesión, repartido sin huecos ni solapes entre los agentes"),
       asks("`path`: trozos en orden, `agent`, `started`, `ms`"))
def _(w):
    # Principal de 0 a 20, a1 de 5 a 45, b2 de 15 a 90, y el principal otra vez de 45 a 60, de 90 a 100 y de
    # 200 a 230. Trabaja alguien de 0 a 100 y de 200 a 230 = 130 s. De quién es cada rato en que coinciden
    # se puede entender de varias maneras, y no se mira: solo que los trozos, en orden, cubren justo eso. De 100
    # a 200 no trabaja nadie, y ese rato no es de nadie.
    f = w.folder()
    m = f.session().person(0)
    m.launch(5, "a1").reply(45)
    m.result(5, "toolu_a1")
    m.launch(15, "b2").reply(90)
    m.result(15, "toolu_b2").reply(20)
    m.notice(45).reply(60).notice(90).reply(100).person(200).reply(230)
    covered = []
    for _agent, at, seconds in path_of(w.row(f, "show", ONE)):
        if covered and covered[-1][1] == at:
            covered[-1][1] = at + seconds
        else:
            covered.append([at, at + seconds])
    w.same([[0, 100], [200, 230]], covered, "trabajado")


@check("agents", "un agente lanzado por otro agente",
       says("Si a ese agente lo lanzó otro subagente, trae también `\"parentAgentId\":\"a1b2c3\"`; si no, lo lanzó el principal."),
       asks("`parent` (`main`, un id o `null`)"))
def _(w):
    # El principal lanza a1, a1 lanza b2 y b2 lanza c3. Cada uno dice quién lo lanzó, y al principal, nadie.
    f = w.folder()
    m = f.session().person(0)
    a = m.launch(10, "a1")
    b = a.launch(20, "b2")
    b.launch(30, "c3").reply(40)
    b.result(40, "toolu_c3").reply(50)
    a.result(50, "toolu_b2").reply(60)
    m.result(60, "toolu_a1").reply(70)
    agents = by(rows_of(w.row(f, "show", ONE), "by_agent"), "agent")
    w.same({"main": None, "a1": "main", "b2": "a1", "c3": "b2"}, {id: row.get("parent") for id, row in agents.items()})


# ───────────────────────────── cost ─────────────────────────────

SUMS = ("requests", "tokens.input", "tokens.output", "cost_usd")


@check("cost", "por modelo", asks("`cc-past cost --by day|project|model|agent`** — el dinero y los tokens, sumados."),
       asks("uno por grupo: `by`, `key`, `sessions`, `requests`, `tokens`, `cost_usd`, `cost_known_usd`, `no_price`"))
def _(w):
    # opus: 2 peticiones de 1 000 000 de entrada = 4 + 4 = 8 $. haiku: 1 de 1 000 000 de salida = 5 $.
    f = w.folder()
    f.session().person(0).reply(10, (M, 0)).reply(20, (0, M), model=HAIKU).reply(30, (M, 0))
    found = by(w.rows(f, "cost", "--by", "model"), "key")
    w.same([HAIKU, OPUS], sorted(map(str, found)), "key")
    w.same({"by": "model", "sessions": 1, **dict(zip(SUMS, (2, 2 * M, 0, 8.0)))},
           pick(found[OPUS], "by", "sessions", *SUMS), "opus")
    w.same(dict(zip(SUMS, (1, 0, M, 5.0))), pick(found[HAIKU], *SUMS), "haiku")


@check("cost", "cada clase de token, a su precio",
       asks("**El coste** sale de una tabla de precios en TOML, en dólares por millón de tokens"),
       says("`cache_creation_input_tokens` es la suma de los dos de dentro"))
def _(w):
    # Con estos precios cada clase cae en una cifra del total: 1 M × 1 + 2 M × 10 + 3 M × 100 + 4 M × 1 000 +
    # 5 M × 10 000 = 1 + 20 + 300 + 4 000 + 50 000 = 54 321 $. Si lo de 1 h se cobra como lo de 5 min, sale
    # 9 321; si se cobra también `cache_creation_input_tokens`, sale de más.
    prices = f"[{OPUS}]\ninput = 1.0\noutput = 10.0\ncache_read = 100.0\ncache_write_5m = 1000.0\ncache_write_1h = 10000.0\n"
    f = w.folder()
    f.session().person(0).reply(10, (M, 2 * M, 3 * M, 4 * M, 5 * M))
    row = w.row(f, "cost", "--by", "model", prices=prices)
    w.same({"input": M, "output": 2 * M, "cache_read": 3 * M, "cache_write_5m": 4 * M, "cache_write_1h": 5 * M},
           row.get("tokens"))
    w.same({"cost_usd": 54_321.0}, pick(row, "cost_usd"))


@check("cost", "sin el desglose de la caché, todo es de 5 minutos",
       says("`cache_creation_input_tokens` es la suma de los dos de dentro; si no están, todo es de 5 minutos."))
def _(w):
    # 1 000 000 escrito en la caché, sin decir de cuánto: de 5 min, a 5 $ el millón = 5 $.
    f = w.folder()
    usage = {"input_tokens": 0, "output_tokens": 0, "cache_read_input_tokens": 0, "cache_creation_input_tokens": M}
    f.session().person(0).reply(10, usage=usage)
    w.same({"tokens.cache_write_5m": M, "tokens.cache_write_1h": 0, "cost_usd": 5.0},
           pick(w.row(f, "cost", "--by", "model"), "tokens.cache_write_5m", "tokens.cache_write_1h", "cost_usd"))


@check("cost", "de un modelo sin precio no se sabe el coste",
       asks("De un modelo sin precio no se sabe el coste, y se dice; nunca es cero."),
       asks("`cost_usd` (número, o `null` si falta el precio de algún modelo), `cost_known_usd` (la parte que sí se sabe), "
            "`no_price` (los modelos sin precio)"))
def _(w):
    # 1 000 000 de entrada con opus = 4 $, y otro con un modelo que no está en la tabla. El total no se sabe;
    # la parte que sí, 4 $.
    f = w.folder()
    f.session().person(0).reply(10, (M, 0)).reply(20, (M, 0), model="claude-nova-9")
    w.same({"cost_usd": None, "cost_known_usd": 4.0, "no_price": ["claude-nova-9"], "tokens.input": 2 * M},
           pick(w.row(f, "cost", "--by", "project"), "cost_usd", "cost_known_usd", "no_price", "tokens.input"))


@check("cost", "el precio es del nombre exacto del modelo", asks("con el nombre exacto del modelo"))
def _(w):
    # En la tabla está `claude-opus-5-6`, y este se llama casi igual: sus 1 000 000 de entrada no cuestan los 4 $
    # del otro. Que entonces no se sabe, y no es cero, lo mira la anterior.
    f = w.folder()
    f.session().person(0).reply(10, (M, 0), model="claude-opus-5-6-20261101")
    w.same({"cost_usd": Either(None, 0.0), "cost_known_usd": Either(0.0, None)},
           pick(w.row(f, "cost", "--by", "model"), "cost_usd", "cost_known_usd"))


@check("cost", "si las líneas de una respuesta difieren, vale la última",
       says("si alguna vez difieren, vale el de la última"))
def _(w):
    # La misma respuesta en tres líneas, con 10, 200 y 100 000 tokens de salida: son 100 000, a 20 $ el
    # millón = 2 $. Y no 10, ni 100 210.
    f = w.folder()
    m = f.session().person(0)
    for t, output in ((1, 10), (2, 200), (3, 100_000)):
        m.reply(t, (0, output), id="msg_a")
    w.same(dict(zip(SUMS, (1, 0, 100_000, 2.0))), pick(w.row(f, "cost", "--by", "model"), *SUMS))


@check("cost", "la misma respuesta en dos ficheros se cuenta una vez",
       asks("cada `message.id` una sola vez, aunque ocupe varias líneas o esté en varios ficheros"))
def _(w):
    # `msg_a` está en el fichero principal y también en el de su agente, que además tiene `msg_b`. Son 2
    # peticiones de 1 000 000 de entrada: 8 $, y no 12.
    f = w.folder()
    m = f.session().person(0).reply(10, (M, 0), id="msg_a")
    m.agent(10, "a1").reply(10, (M, 0), id="msg_a").reply(20, (M, 0), id="msg_b")
    w.same(dict(zip(SUMS, (2, 2 * M, 0, 8.0))), pick(w.row(f, "cost", "--by", "model"), *SUMS))


@check("cost", "un mensaje `<synthetic>` no es una petición",
       asks("Los mensajes con modelo `<synthetic>` no son peticiones."))
def _(w):
    # Una petición de 4 $ y un error que escribe el propio programa: 1 petición, 4 $, y no falta ningún precio.
    f = w.folder()
    f.session().person(0).reply(10, (M, 0)).reply(20, (0, 0), model="<synthetic>", isApiErrorMessage=True)
    w.same({"requests": 1, "cost_usd": 4.0, "no_price": []},
           pick(w.row(f, "cost", "--by", "project"), "requests", "cost_usd", "no_price"))


@check("cost", "el día es el de la zona horaria del ordenador",
       asks("**El día** es el de la zona horaria del ordenador."))
def _(w):
    # Una sesión a las 22:00 UTC del 1 de diciembre (4 $) y otra a las 03:00 UTC del 2 (8 $).
    # En Nueva York, 5 horas menos, son las 17:00 y las 22:00 del día 1: 12 $ el 1.
    # En Tokio, 9 horas más, son las 07:00 y las 12:00 del día 2: 12 $ el 2.
    f = w.folder()
    f.session(ONE, start="2026-12-01T22:00:00").person(0).reply(10, (M, 0))
    f.session(TWO, start="2026-12-02T03:00:00").person(0).reply(10, (2 * M, 0))
    for city, day in (("America/New_York", "2026-12-01"), ("Asia/Tokyo", "2026-12-02")):
        rows = w.rows(f, "cost", "--by", "day", tz=city)
        w.same({day: 12.0}, {str(row.get("key"))[:10]: row.get("cost_usd") for row in rows}, city)
        w.same(1, len(rows), f"{city}, días")


@check("cost", "por proyecto", asks("`cc-past cost --by day|project|model|agent`"))
def _(w):
    # shop: dos sesiones de 1 000 000 de entrada = 8 $. garden: una = 4 $.
    f = w.folder()
    f.session(ONE, cwd="/home/ana/shop").person(0).reply(10, (M, 0))
    f.session(TWO, cwd="/home/ana/shop").person(0).reply(10, (M, 0))
    f.session(THREE, cwd="/home/ana/garden").person(0).reply(10, (M, 0))
    found = {key: pick(row, "sessions", "requests", "cost_usd")
             for key, row in by(w.rows(f, "cost", "--by", "project"), "key").items()}
    w.same({"shop": {"sessions": 2, "requests": 2, "cost_usd": 8.0},
            "garden": {"sessions": 1, "requests": 1, "cost_usd": 4.0}}, found)


@check("cost", "por tipo de agente", asks("Con `--by agent`, `key` es el tipo de agente, y `main` para el principal."))
def _(w):
    # Principal: 1 000 000 de entrada = 4 $. Dos agentes `Explore`, de 500 000 y de 250 000 = 2 + 1 = 3 $.
    # Uno `general-purpose`, con 100 000 de salida = 2 $.
    f = w.folder()
    m = f.session().person(0).reply(5, (M, 0))
    m.agent(10, "a1", kind="Explore").reply(20, (500_000, 0))
    m.agent(10, "b2", kind="Explore").reply(20, (250_000, 0))
    m.agent(10, "c3", kind="general-purpose").reply(20, (0, 100_000))
    found = {key: row.get("cost_usd") for key, row in by(w.rows(f, "cost", "--by", "agent"), "key").items()}
    w.same({"main": 4.0, "Explore": 3.0, "general-purpose": 2.0}, found)


@check("cost", "con los filtros de list", asks("Con los mismos filtros que `list`."))
def _(w):
    # Cuatro sesiones, de 1, 2, 4 y 8 millones de entrada, a 4 $: 4, 8, 16 y 32 $. Cada filtro deja unas:
    #   de shop, la 1.ª y la 2.ª = 12 $; desde el 2, todas menos la 1.ª = 56 $; hasta el 4, las dos
    #   primeras = 12 $; de garden y hasta el 6, la 3.ª = 16 $.
    f = w.folder()
    for n, (cwd, day) in enumerate((("shop", 1), ("shop", 3), ("garden", 5), ("garden", 7))):
        s = f.session(uid(f"{n + 1}"), cwd=f"/home/ana/{cwd}", start=f"2026-12-0{day}T10:00:00")
        s.person(0).reply(10, (M * 2**n, 0))
    for args, want in (("--project shop", 12.0), ("--since 2026-12-02", 56.0), ("--until 2026-12-04", 12.0),
                       ("--project garden --until 2026-12-06", 16.0)):
        got = w.row(f, "cost", "--by", "model", *args.split())
        w.same({"cost_usd": want}, pick(got, "cost_usd"), args)


@check("cost", "sin --prices, prices.toml del laboratorio, si está",
       asks("Sin `--prices`, se usa `prices.toml` del laboratorio, si está."),
       lab("**`--lab FOLDER`**, or the variable `CC_LAB_HOME`, says where [the lab](../crates/lab-core/src/lab.rs) is. "
           "Without them it is the nearest folder above with a `lab.toml`."))
def _(w):
    # 1 000 000 de entrada, a los 7 $ que dice el `prices.toml` de ese laboratorio, dicho de las tres
    # maneras. Fuera de un laboratorio y sin `--prices` contesta igual, sin ningún precio.
    f = w.folder()
    f.session().person(0).reply(10, (M, 0))
    home = w.place("lab")
    (home / "lab.toml").write_text("")
    (home / "prices.toml").write_text(PRICES.replace("input = 4.0", "input = 7.0"))
    (home / "inside").mkdir()
    cost = ("cost", "--by", "model", "--json", "--from", f.root)
    for name, args, more in (("--lab", ("--lab", home), {}), ("CC_LAB_HOME", (), {"CC_LAB_HOME": home}),
                             ("dentro", (), {"cwd": home / "inside"})):
        run = w.run(*cost, *args, **more)
        if not run.rows() and "lab.toml" in run.err:
            raise Skip("el laboratorio no acepta un lab.toml vacío")
        w.same([7.0], [row.get("cost_usd") for row in run.rows()], name)
    w.same([Either(None, 0.0)], [row.get("cost_usd") for row in w.run(*cost).rows()], "sin laboratorio")


# ───────────────────────────── compare ─────────────────────────────


@check("compare", "a y b, en su orden y con los campos de list", asks("**`compare`**: `a` y `b`, con los campos de `list`"))
def _(w):
    f = w.folder()
    f.session(ONE, start="2026-12-01T10:00:00").person(0).reply(10)
    f.session(TWO, start="2026-12-02T10:00:00").person(0).reply(10)
    row = w.row(f, "compare", TWO, ONE)
    a, b = (row.get(side) if isinstance(row.get(side), dict) else {} for side in "ab")
    w.same({"a": TWO, "b": ONE}, {"a": a.get("session"), "b": b.get("session")})
    w.same([], [*lacking(w, f, a, "a."), *lacking(w, f, b, "b.")], "faltan")


@check("compare", "la diferencia es b - a", asks("`difference`, con `b - a` de cada número"))
def _(w):
    # a: de 0 a 60 s. elapsed 60, working 60, waiting 0, 1 vuelta y 3 peticiones.
    # b: de 0 a 10 y de 100 a 130 s. elapsed 130, working 40, waiting 90, 2 vueltas y 2 peticiones.
    # b − a: +70 s, −20 s, +90 s, +1 y −1.
    f = w.folder()
    f.session(ONE).person(0).reply(20).reply(40).reply(60)
    f.session(TWO).person(0).reply(10).person(100).reply(130)
    want = {"elapsed_ms": 70_000, "working_ms": -20_000, "waiting_ms": 90_000, "rounds": 1, "requests": -1}
    w.same(want, pick(w.row(f, "compare", ONE, TWO).get("difference"), *want))


@check("compare", "la diferencia en tokens, en dinero y en agentes", asks("`difference`, con `b - a` de cada número"))
def _(w):
    # a: 1 000 000 de entrada y 100 000 de salida = 4 + 2 = 6 $, y un agente que no gasta nada.
    # b: 500 000 y 300 000 = 2 + 6 = 8 $, y ninguno.
    # b − a: −500 000, +200 000, +2 $ y −1.
    f = w.folder()
    m = f.session(ONE).person(0).reply(10, (1_000_000, 100_000))
    m.agent(5, "a1").reply(10, (0, 0))
    f.session(TWO).person(0).reply(10, (500_000, 300_000))
    want = {"tokens.input": -500_000, "tokens.output": 200_000, "cost_usd": 2.0, "agents": -1}
    w.same(want, pick(w.row(f, "compare", ONE, TWO).get("difference"), *want))


@check("compare", "si a una le falta un precio, la diferencia no se sabe",
       asks("De un modelo sin precio no se sabe el coste, y se dice; nunca es cero."))
def _(w):
    # a cuesta 4 $ y b no se sabe: la diferencia es null, o no está; −4 $ sería decir que b no costó nada.
    f = w.folder()
    f.session(ONE).person(0).reply(10, (M, 0))
    f.session(TWO).person(0).reply(10, (M, 0), model="claude-nova-9")
    row = w.row(f, "compare", ONE, TWO)
    if not isinstance(row.get("difference"), dict):
        raise Fail("`difference`", shown(row.get("difference")))
    w.same({"cost_usd": None}, {"cost_usd": row["difference"].get("cost_usd")})


# ───────────────────────────── page ─────────────────────────────


class Page(HTMLParser):
    """Una página leída como texto, sin ejecutar nada de ella."""

    EMPTY = {"area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "source", "track", "wbr"}

    def __init__(self, source):
        super().__init__(convert_charrefs=True)
        self.source, self.tags, self.styles, self.scripts = source, [], [], []
        self.open, self.tables, self.rows = [], [], []
        self.pieces = []  # cada texto que se lee, y el número de la tabla en que está: 0 si en ninguna
        self.feed(source)
        self.close()

    def handle_starttag(self, tag, attrs):
        attrs = {name: value or "" for name, value in attrs}
        self.tags.append((tag, attrs))
        if tag not in self.EMPTY:
            self.open.append(tag)
        if tag == "table":
            self.tables.append(len(self.pieces))
        if tag == "tr" and "template" not in self.open:
            self.rows.append([])

    def handle_startendtag(self, tag, attrs):
        self.tags.append((tag, {name: value or "" for name, value in attrs}))

    def handle_endtag(self, tag):
        if tag in self.open:
            while self.open.pop() != tag:
                pass

    def handle_data(self, data):
        if "style" in self.open:
            self.styles.append(data)
        elif "script" in self.open:
            self.scripts.append(data)
        elif "template" not in self.open and ("title" not in self.open or "svg" in self.open) and data.strip():
            self.pieces.append((data, len(self.tables) if "table" in self.open else 0))
            if "tr" in self.open and self.rows:
                self.rows[-1].append(data)

    def css(self):
        return "\n".join([*self.styles, *(attrs.get("style", "") for _tag, attrs in self.tags)])

    def row(self, who):
        """El texto de las filas de una tabla que dicen esto."""
        return " ".join(" ".join(row) for row in self.rows if re.search(who, " ".join(row)))


def page_of(w, folder, *args, **more):
    """La página de la primera sesión, y lo que dijo el programa al hacerla."""
    out = w.place("out") / "page.html"
    run = w.ask(folder, "page", ONE, "--out", out, *args, **more)
    if not out.is_file():
        raise Fail("una página", str(run))
    return Page(out.read_text("utf-8", "replace")), run, out


# Los dos agentes de la página: en ella pueden salir por su nombre o por su id.
ALFA, BETA = r"Alfa|\ba1\b", r"Beta|\bb2\b"


def page_session(w):
    """De 0 a 47 s, sin esperar. Alfa trabaja de 10 a 33 = 23 s, y Beta de 10 a 41 = 31 s. Cuesta 12,5 $:
    1 000 000 de entrada con opus = 4 $ y 425 000 de salida = 8,5 $."""
    f = w.folder()
    m = f.session().person(0)
    a, b = m.launch(10, "a1", name="Alfa", tokens=(M, 0)), m.launch(10, "b2", name="Beta", tokens=(0, 425_000))
    a.reply(33, (0, 0))
    m.result(33, "toolu_a1")
    b.reply(41, (0, 0))
    m.result(41, "toolu_b2").reply(47, (0, 0))
    return f


@check("page", "es un solo fichero", asks("La página es un solo fichero"),
       asks("`cc-past page SESIÓN --out FICHERO`"))
def _(w):
    page, _run, out = page_of(w, page_session(w))
    w.same(["page.html"], sorted(path.name for path in out.parent.iterdir()))
    w.need(any(tag == "html" for tag, _attrs in page.tags) or "<!doctype html" in page.source.lower(),
           "HTML", short(page.source, 60))


@check("page", "no pide nada a la red", asks("no pide nada a la red"))
def _(w):
    # Un enlace que se pulsa no pide nada al abrirla. Lo de `data:` y lo que apunta a la propia página, tampoco.
    page, _run, _out = page_of(w, page_session(w))
    asked = []
    for tag, attrs in page.tags:
        names = {"src", "srcset", "poster", "data", "background"} if tag != "a" else set()
        names |= {"href", "xlink:href"} if tag in ("link", "use", "image", "script", "base") else set()
        asked += [f"<{tag} {name}={short(attrs[name], 40)}>" for name in names & set(attrs)
                  if attrs[name].strip() and not attrs[name].strip().startswith(("data:", "#"))]
    asked += re.findall(r"@import[^;]{0,40}", page.css())
    asked += [url for url in re.findall(r"url\(\s*[\"']?\s*([^)\"']{1,40})", page.css()) if not url.startswith(("data:", "#"))]
    calls = r"\bfetch\s*\(|XMLHttpRequest|\bWebSocket\b|\bEventSource\b|sendBeacon|\bimport\s*\(|importScripts"
    asked += re.findall(calls, "\n".join(page.scripts))
    w.same([], asked, "pide")


@check("page", "se lee en claro y en oscuro", asks("se lee en claro y en oscuro"))
def _(w):
    # Una de las dos maneras de seguir lo que tenga puesto el ordenador: preguntárselo en el CSS, o decir que
    # valen las dos y dejar los colores al navegador.
    page, _run, _out = page_of(w, page_session(w))
    metas = [attrs.get("content", "") for tag, attrs in page.tags if attrs.get("name", "").lower() == "color-scheme"]
    declared = re.findall(r"color-scheme\s*:\s*([^;}]*)", page.css()) + metas
    both = any({"light", "dark"} <= set(re.findall(r"\w+", value)) for value in declared)
    w.need("prefers-color-scheme" in page.css() or both, "claro y oscuro", "nada de prefers-color-scheme ni color-scheme")


@check("page", "se lee en un teléfono", asks("en un teléfono y sin JavaScript"))
def _(w):
    # Sin esto un teléfono la pinta como si midiera 980 píxeles, y la letra no se lee.
    page, _run, _out = page_of(w, page_session(w))
    found = [attrs.get("content", "") for tag, attrs in page.tags
             if tag == "meta" and attrs.get("name", "").lower() == "viewport"]
    w.need("width=device-width" in " ".join(found).replace(" ", ""), "viewport width=device-width", found)


@check("page", "arriba los números, sin JavaScript", asks("arriba los números"), asks("sin JavaScript"))
def _(w):
    # Antes de la tabla de los agentes, en lo que se lee sin ejecutar nada: los 12,5 $ y los 47 s que duró
    # (47 s, 0:47, 47.0 s o 47000 ms llevan todos un 47).
    page, _run, _out = page_of(w, page_session(w))
    texts = [text for text, _table in page.pieces]
    named = [at for at, (text, table) in enumerate(page.pieces) if table and re.search(ALFA, text)]
    first = max([at for at in page.tables if named and at <= named[0]], default=len(texts))
    above = " ".join(texts[:first])
    w.need(re.search(r"12[.,]5", above), "12.5 antes de la tabla", short(above, 80) or "nada")
    w.need("47" in above, "47 s antes de la tabla", short(above, 80))


@check("page", "la tabla, con una fila por agente y sin JavaScript",
       asks("debajo, la misma información en una tabla"), asks("lo que dice el dibujo está también en la tabla"))
def _(w):
    # El dibujo dice cuándo trabajó cada uno. En la tabla, la fila de Alfa dice sus 23 s, o que fue de 10 a 33;
    # la de Beta, 31, o de 10 a 41. Y hay otra para el principal: 3 filas o más.
    page, _run, _out = page_of(w, page_session(w))
    for name, who, seconds, end in (("Alfa", ALFA, "23", "33"), ("Beta", BETA, "31", "41")):
        row = page.row(who)
        w.need(seconds in row or ("10" in row and end in row), f"{name} con {seconds} s", short(row, 60) or "no está")
    w.need(len(page.rows) >= 3, "3 filas o más", len(page.rows))


@check("page", "el dibujo, con una fila por agente", asks("una línea de tiempo con una fila por agente"))
def _(w):
    # Cómo se dibuja da igual, y puede hacerlo con JavaScript o ser otra tabla: solo que cada agente esté, por su
    # nombre o por su id, en algún sitio más que en la última tabla que lo dice.
    page, _run, _out = page_of(w, page_session(w))
    unseen = " ".join([*page.scripts, *(value for _tag, attrs in page.tags for value in attrs.values())])
    missing = []
    for name, who in (("Alfa", ALFA), ("Beta", BETA)):
        places = {table for text, table in page.pieces if re.search(who, text)}
        if not re.search(who, unseen) and 0 not in places and len(places) < 2:
            missing.append(name)
    w.same([], missing, "sin fila")


# ───────────────────────────── private ─────────────────────────────


class Words:
    """Palabras que solo están en un sitio, y de qué sitio es cada una."""

    def __init__(self):
        self.places = {}

    def __call__(self, place):
        word = f"zq{len(self.places):02d}kwv"
        self.places[word] = place
        return word

    def leaked(self, *texts):
        """Los sitios cuyas palabras se ven en estos textos."""
        together = "\n".join(texts)
        return [place for word, place in self.places.items() if word in together]


def talk(folder, id, words):
    """Una sesión con una palabra distinta en cada sitio donde puede haber algo dicho."""
    s = words
    m = folder.session(id, cwd=f"/home/{s('carpeta de arriba')}/{s('carpeta de en medio')}/shop")
    m.put(type="summary", summary=s("resumen de la sesión"), leafUuid="u1")
    m.put(type="custom-title", customTitle=s("título puesto"), sessionId=id)
    m.put(type="ai-title", aiTitle=s("título inventado"), sessionId=id)
    m.put(type="last-prompt", lastPrompt=s("última pregunta"), sessionId=id)
    m.put(type="file-history-snapshot", messageId="u1",
          snapshot={"trackedFileBackups": {f"/srv/{s('ruta de una copia')}/a.py": {"version": 1}}})
    m.put(type="zz-nuevo", text=s("tipo que no se conoce"))
    m.line("queue-operation", 0, operation="enqueue", content=s("pregunta en cola"))
    m.line("system", 0, subtype="informational", content=s("línea system"))
    m.line("attachment", 0, attachment={"type": "file", "filename": f"/srv/{s('ruta de un adjunto')}.txt",
                                        "content": s("lo de dentro de un adjunto")})
    m.person(0, s("pregunta") + " y algo más", gitBranch=s("rama"), slug=s("slug"),
             futureField={"note": s("campo que no se conoce")})
    m.reply(1, block={"type": "thinking", "thinking": s("lo que piensa"), "signature": s("firma")})
    m.reply(2, block={"type": "text", "text": s("respuesta") + " y algo más"})
    m.call(3, "Bash", "t1", {"command": s("orden") + " --all", "description": s("para qué es la orden")})
    m.result(4, "t1", content=s("lo que devuelve la orden"),
             toolUseResult={"stdout": s("stdout"), "stderr": s("stderr")})
    m.call(5, "Read", "t2", {"file_path": f"/srv/{s('ruta que se lee')}/b.py"})
    m.result(6, "t2", content=[{"type": "text", "text": s("lo que hay en el fichero")}])
    m.call(7, "Bash", "t3", {"command": "false"})
    m.result(8, "t3", error=True, content=s("lo de dentro de un error"))
    m.reply(9, (0, 0), model="<synthetic>", isApiErrorMessage=True, error=s("campo error"),
            block={"type": "text", "text": s("error que escribe el programa")})
    m.user(10, f"<command-name>/deploy</command-name><command-args>{s('argumentos de una orden con barra')}</command-args>")
    m.user(10, f"<local-command-stdout>{s('lo que imprime una orden con barra')}</local-command-stdout>")
    m.user(10, s("recordatorio"), isMeta=True)
    m.compact(11, s("resumen de lo anterior"))
    m.person(20, [{"type": "text", "text": s("pregunta con imagen")},
                  {"type": "image", "source": {"type": "base64", "media_type": "image/png", "data": s("imagen")}}])
    m.call(21, "Agent", "toolu_a1", {"description": "Alfa", "prompt": s("encargo, en la llamada")})
    a = m.agent(21, "a1", name="Alfa", task=s("encargo de un agente"), prompt=s("campo de meta.json"))
    a.reply(22, block={"type": "thinking", "thinking": s("lo que piensa un agente")})
    a.call(23, "Bash", "t4", {"command": s("orden de un agente")})
    a.result(24, "t4", content=s("lo que devuelve la orden de un agente")).reply(25, block={
        "type": "text", "text": s("respuesta de un agente")})
    a.again(26, s("mensaje posterior para un agente")).reply(27)
    m.agent(21, "b2", meta=False, task=s("encargo de un agente sin meta.json")).reply(28)
    m.result(28, "toolu_a1", content=s("resultado de un agente"))
    m.notice(30, f"<task-notification>{s('aviso de que algo ha acabado')}</task-notification>").reply(31)
    m.peer(32, s("mensaje de otra sesión")).reply(33)
    kept = folder.path(id, m.cwd).with_suffix("") / "tool-results" / f"{s('nombre de otra cosa')}.txt"
    kept.parent.mkdir(parents=True, exist_ok=True)
    kept.write_text(s("lo de dentro de otra cosa"))
    return m


def every_order(*sessions):
    """Todas las órdenes que contestan con texto o con JSON."""
    yield ("list",)
    for id in sessions:
        yield ("show", id)
    for kind in ("day", "project", "model", "agent"):
        yield ("cost", "--by", kind)
    if len(sessions) > 1:
        yield ("compare", *sessions[:2])


def search(w, folder, words, *options, page=False, sessions=(ONE, TWO)):
    """Busca las palabras en la salida y en los errores de todas las órdenes."""
    leaks, answered = [], 0
    for order in every_order(*sessions):
        run = w.ask(folder, *order, *options)
        answered += bool(run.out.strip())
        leaks += [f"{order[0]}: {place}" for place in words.leaked(run.out, run.err)]
    if page:
        found, run, _out = page_of(w, folder, *(option for option in options if option != "--json"))
        leaks += [f"page: {place}" for place in words.leaked(found.source, run.out, run.err)]
    w.need(answered, "alguna respuesta", "nada")  # quien no contesta nada tampoco enseña nada
    w.same([], leaks, "sale")


@check("private", "nada de lo dicho, en el JSON",
       asks("**Nada de lo que se dijo sale nunca**: ni preguntas, ni respuestas, ni órdenes, ni resultados, ni rutas, "
            "ni en la pantalla, ni en el JSON, ni en la página, ni en un error."),
       says("Algunas contienen lo que se dijo."))
def _(w):
    f, words = w.folder(), Words()
    talk(f, ONE, words)
    talk(f, TWO, words)
    search(w, f, words, "--json")


@check("private", "nada de lo dicho, en la pantalla",
       asks("ni preguntas, ni respuestas, ni órdenes, ni resultados, ni rutas, ni en la pantalla"))
def _(w):
    f, words = w.folder(), Words()
    talk(f, ONE, words)
    talk(f, TWO, words)
    search(w, f, words)


@check("private", "nada de lo dicho, en la página", asks("ni en la página"))
def _(w):
    f, words = w.folder(), Words()
    talk(f, ONE, words)
    page, run, _out = page_of(w, f)
    w.same([], words.leaked(page.source, run.out, run.err), "sale")


@check("private", "nada de una línea rota o a medias", asks("ni en un error"),
       asks("Una línea rota se cuenta y se sigue."))
def _(w):
    # Una cortada, una que no es JSON, un `meta.json` roto y la última a medias, en el principal y en un agente.
    f, s = w.folder(), Words()
    m = f.session().person(0).reply(10)
    m.raw('{"type":"user","message":{"role":"user","content":"' + s("línea cortada") + "\n")
    m.raw(s("línea que no es JSON") + " y algo más\n")
    a = m.agent(20, "a1").reply(30)
    a.path.with_suffix(".meta.json").write_text('{"agentType":"Explore","description":"' + s("meta.json roto"))
    a.raw('{"type":"assistant","message":{"content":"' + s("línea cortada de un agente") + "\n").reply(35)
    a.raw('{"type":"assistant","message":{"content":"' + s("última de un agente, a medias"))
    m.reply(40).raw('{"type":"user","message":{"content":"' + s("última a medias"))
    for options in (("--json",), ()):
        search(w, f, s, *options, page=not options, sessions=(ONE,))


@check("private", "nada de un campo que no tiene la forma que se espera", asks("ni en un error"),
       says("Es un formato sin documentar"))
def _(w):
    # Todo esto es JSON, pero con un texto donde suele haber otra cosa. Los errores de «esperaba un número y es
    # el texto tal» llevan el texto dentro.
    f, s = w.folder(), Words()
    m = f.session().person(0).reply(10)
    m.line("user", 11, message=s("message, un texto"))
    m.line("assistant", 11, message={"id": "m1", "model": OPUS, "content": s("content, un texto"), "usage": s("usage, un texto")})
    m.line("assistant", 11, message={"id": "m2", "model": OPUS, "content": [s("bloque, un texto")],
                                     "usage": {"input_tokens": s("tokens, un texto")}})
    m.line("user", 11, message={"content": "x"}, origin=s("origin, un texto"), promptSource={"a": s("promptSource, otra cosa")})
    m.line("user", 11, message={"content": "x"}, isMeta=s("isMeta, un texto"))
    m.put(type="user", timestamp=s("una fecha que no lo es"), message={"content": "x"})
    m.raw(json.dumps(s("una línea que es un texto")) + "\n").raw(json.dumps([s("una línea que es una lista")]) + "\n")
    a = m.agent(20, "a1").reply(30)
    a.path.with_suffix(".meta.json").write_text(json.dumps({"agentType": "Explore", "spawnDepth": s("spawnDepth, un texto")}))
    m.reply(40)
    for options in (("--json",), ()):
        search(w, f, s, *options, page=not options, sessions=(ONE,))


@check("private", "nada cuando algo falla", asks("ni en un error"))
def _(w):
    # Órdenes que no se pueden hacer, sobre dos sesiones llenas de cosas dichas y con el mismo principio.
    f, words = w.folder(), Words()
    first, second = uid("5f3c1"), uid("5f3c2")
    talk(f, first, words)
    talk(f, second, words)
    out = w.place("out")
    (out / "file").write_text("")
    leaks = []
    for order in (("show", "ffff"), ("show", "5f3c"), ("show", first, "--prices", out / "none.toml"),
                  ("compare", first, "ffff"), ("compare", first), ("cost", "--by", "planet"), ("list", "--since", "ayer"),
                  ("page", "ffff", "--out", out / "p.html"), ("page", first, "--out", out / "file" / "p.html")):
        for options in ((), ("--json",)):
            run = w.run(*order, "--from", f.root, *(options if order[0] != "page" else ()))
            leaks += [f"{order[0]}: {place}" for place in words.leaked(run.out, run.err)]
    w.need(w.ask(f, "list").out.strip(), "alguna respuesta", "nada")
    w.same([], leaks, "sale")


@check("private", "el error de un fichero que no se puede leer no enseña su ruta",
       asks("ni rutas, ni en la pantalla, ni en el JSON, ni en la página, ni en un error"),
       asks("Un fichero que no se puede leer se dice y se sigue con los demás."))
def _(w):
    # La carpeta de un proyecto se llama como la ruta donde se trabajó, `-home-…-shop`. Aquí esa palabra solo
    # está en el nombre de la carpeta: si sale, es que se ha enseñado la ruta del fichero. El id de la sesión
    # basta para decir cuál es. Que se siga con los demás lo mira `files`; aquí vale con que diga algo.
    f, s = w.folder(), Words()
    f.session(ONE).person(0).reply(10)
    m = f.session(TWO).person(0)
    m.agent(5, "a1").reply(10)
    m.reply(20)
    folder = (f.root / "-home-ana-shop").rename(f.root / f"-home-{s('carpeta de arriba')}-shop")
    unreadable(folder / f"{ONE}.jsonl", folder / TWO / "subagents" / "agent-a1.jsonl")
    said, leaks = "", []
    for order in every_order(ONE, TWO):
        for options in ((), ("--json",)):
            run = w.ask(f, *order, *options)
            said += run.out + run.err
            leaks += [order[0]] if s.leaked(run.out, run.err) else []
    w.need(said.strip(), "que diga algo", "nada")
    w.same([], leaks, "enseñan la ruta")


def hidden(w, folder, names):
    """Que con `--no-names` no salga ninguno de estos nombres, en ninguna orden ni en la página."""
    for options in (("--json", "--no-names"), ("--no-names",)):
        search(w, folder, names, *options, page="--json" not in options)


@check("private", "--no-names: el proyecto es un número",
       asks("con `--no-names`, tampoco: cada uno se llama entonces con un número, para poder enseñarlo"))
def _(w):
    f, s = w.folder(), Words()
    shop, garden = s("un proyecto"), s("otro proyecto")
    f.session(ONE, cwd=f"/home/ana/{shop}").person(0).reply(10)
    f.session(TWO, cwd=f"/home/ana/{garden}").person(0).reply(10)
    hidden(w, f, s)
    names = [str(row.get("project")) for row in w.rows(f, "list", "--no-names")]
    w.need(len(set(names)) == 2 and all(re.search(r"\d", name) for name in names), "dos números distintos", names)


@check("private", "--no-names: cada agente es un número",
       asks("Sí salen el nombre del proyecto y la descripción de cada agente; con `--no-names`, tampoco"))
def _(w):
    f, s = w.folder(), Words()
    for id in (ONE, TWO):
        m = f.session(id).person(0)
        m.launch(10, "a1", name=s("un agente")).reply(20)
        m.launch(10, "b2", name=s("otro agente")).reply(30)
        m.result(30, "toolu_a1", "toolu_b2").reply(40)
    hidden(w, f, s)
    agents = rows_of(w.row(f, "show", ONE, "--no-names"), "by_agent")
    names = [str(agent.get("name")) for agent in agents if agent.get("agent") != "main"]
    w.need(len(names) == len(set(names)) == 2 and all(re.search(r"\d", name) for name in names),
           "dos números distintos", names)


# ───────────────────────────── files ─────────────────────────────


def unreadable(*paths):
    """Quita el permiso de leer estos ficheros."""
    if os.geteuid() == 0:
        raise Skip("root lee también lo que no tiene permiso")
    for path in paths:
        path.chmod(0)


def photo(folder):
    """Todo lo que hay en una carpeta: qué es, cuánto ocupa, cuándo cambió y lo que tiene dentro."""
    found = {}
    for path in [folder, *sorted(folder.rglob("*"))]:
        facts = path.lstat()
        inside = hashlib.sha1(path.read_bytes()).hexdigest() if path.is_file() else ""
        found[str(path.relative_to(folder))] = (facts.st_mode, facts.st_size, facts.st_mtime_ns, facts.st_ino, inside)
    return found


@check("files", "una línea rota se cuenta y se sigue", asks("Una línea rota se cuenta y se sigue."))
def _(w):
    # Dos líneas rotas, una cortada y otra que no es JSON, entre dos respuestas: 2 rotas y 2 peticiones.
    f = w.folder()
    m = f.session().person(0).reply(10)
    m.raw('{"type":"assistant","uuid":"u9","timest\n').raw("esto no es JSON\n").reply(20)
    w.same({"broken_lines": 2, "requests": 2, "working_ms": 20_000},
           pick(w.row(f, "list"), "broken_lines", "requests", "working_ms"))


@check("files", "la última línea, si está a medias, no es rota",
       asks("La última, si está a medias porque se está escribiendo, no es una línea rota."))
def _(w):
    # Dos sesiones que se están escribiendo. La segunda se corta en mitad de una letra: la «ñ» ocupa dos bytes.
    # Si no hay `broken_lines`, lo dice la de las rotas y no esta.
    f = w.folder()
    f.session(ONE).person(0).reply(10).raw('{"type":"assistant","uuid":"u9","timest')
    f.session(TWO).person(0).reply(10).raw('{"type":"user","message":{"content":"ma'.encode() + "ñ".encode()[:1])
    rows = by(w.rows(f, "list"), "session")
    for name, id in (("cortada", ONE), ("en mitad de una letra", TWO)):
        w.same({"broken_lines": Either(0, "no está"), "requests": 1}, pick(rows.get(id, {}), "broken_lines", "requests"), name)


@check("files", "sin permiso para uno, se sigue con los demás",
       asks("Un fichero que no se puede leer se dice y se sigue con los demás."))
def _(w):
    # No se puede leer una sesión entera, ni uno de los dos agentes de otra.
    f = w.folder()
    f.session(ONE).person(0).reply(10)
    m = f.session(TWO).person(0)
    m.agent(5, "a1").reply(20)
    m.agent(5, "b2").reply(20)
    m.reply(30)
    unreadable(f.path(ONE, "/home/ana/shop"),
               f.path(TWO, "/home/ana/shop").with_suffix("") / "subagents" / "agent-a1.jsonl")
    w.need(TWO in [row.get("session") for row in w.rows(f, "list")], "la otra sesión, en list", "no está")
    agents = by(rows_of(w.row(f, "show", TWO), "by_agent"), "agent")
    w.same({"main": 30_000, "b2": 15_000}, {id: row.get("working_ms") for id, row in agents.items()})


@check("files", "sin permiso para uno, se dice", asks("Un fichero que no se puede leer se dice"),
       lab("the system does not allow something without root, that is one line and not a crash, and the rest goes on"))
def _(w):
    # La misma carpeta con un fichero de más que no se puede leer: algo tiene que cambiar en lo que dice, para
    # leer o con --json. Dónde y con qué palabras da igual.
    f = w.folder()
    f.session(TWO).person(0).reply(10)
    before = [w.ask(f, "list"), w.ask(f, "list", "--json")]
    f.session(ONE).person(0).reply(10)
    unreadable(f.path(ONE, "/home/ana/shop"))
    after = [w.ask(f, "list"), w.ask(f, "list", "--json")]
    said = any((a.err.strip() and a.err != b.err) or a.out != b.out for a, b in zip(after, before))
    w.need(said, "que lo diga", "lo mismo que si no estuviera")
    w.need(not any(crashed(run.code, run.err) for run in after), "sin romperse", after[0])


@check("files", "lo que copia una sesión retomada se cuenta una vez",
       asks("Una sesión retomada copia líneas de otra: lo que está en dos sitios se cuenta una vez al sumar."),
       says("mismos `uuid`, `message.id` y `timestamp`, y otro `sessionId`"))
def _(w):
    # La primera tiene dos peticiones de 1 000 000 de entrada. La segunda empieza con una copia de ella y añade
    # una. Son 3 peticiones y 12 $; contando la copia, 5 y 20 $.
    f = w.folder()
    old = f.session(ONE).person(0).reply(10, (M, 0)).reply(20, (M, 0))
    new = f.session(TWO)
    new.raw(old.path.read_text().replace(ONE, TWO)).person(600).reply(610, (M, 0))
    for kind in ("model", "project", "day"):
        w.same(dict(zip(SUMS, (3, 3 * M, 0, 12.0))), pick(w.row(f, "cost", "--by", kind), *SUMS), kind)


@check("files", "vacíos, y otras cosas que hay en la carpeta",
       says("otras cosas: se ignoran"),
       asks("Un fichero que no se puede leer se dice y se sigue con los demás."))
def _(w):
    # Al lado de una sesión con un agente (2 peticiones de 1 000 000 de entrada = 8 $; si a la sesión no se le
    # suma lo de su agente, 1 y 4 $, que eso lo mira `list`): un fichero de sesión vacío, otro con una pregunta y
    # nada más, uno de agente vacío, una carpeta vacía, ficheros sueltos y, en `tool-results`, uno que parece de
    # un agente. Si una sesión en la que nadie trabajó sale o no en la lista no lo dice. Y en una carpeta sin nada
    # no hay nada que listar, que no es romperse.
    f = w.folder()
    m = f.session(ONE).person(0).reply(10, (M, 0))
    m.agent(5, "a1").reply(20, (M, 0))
    f.path(TWO, "/home/ana/shop").touch()
    f.session(THREE).person(0)
    inside = f.path(ONE, "/home/ana/shop").with_suffix("")
    (inside / "subagents" / "agent-c3.jsonl").touch()
    (inside / "tool-results").mkdir()
    (inside / "tool-results" / "agent-b2.jsonl").write_text((inside / "subagents" / "agent-a1.jsonl").read_text()
                                                            .replace("msg_", "msg_otra"))
    (f.root / "-home-ana-empty").mkdir()
    (f.root / "notes.txt").write_text("Una nota suelta")
    (f.root / "-home-ana-shop" / "memory").mkdir()
    (f.root / "-home-ana-shop" / "memory" / "MEMORY.md").write_text("# Otra cosa")
    row = by(w.rows(f, "list"), "session").get(ONE, {})
    w.same({"requests": Either(2, 1), "cost_usd": Either(8.0, 4.0)}, pick(row, "requests", "cost_usd"))
    run = w.ask(w.folder(), "list", "--json")
    w.need(not run.rows() and run.code in (0, 1, 2) and not crashed(run.code, run.err), "carpeta sin nada: nada", run)


@check("files", "los tipos y los campos que no se conocen se ignoran",
       says("puede traer campos y tipos que no están aquí, y se ignoran"),
       says("muchas no llevan `timestamp`"))
def _(w):
    # Entre una pregunta y su respuesta, líneas de tipos conocidos y no, unas con fecha y otras sin ella, y una
    # que lleva dentro una respuesta entera. No cuentan para nada y tampoco son rotas.
    f = w.folder()
    m = f.session()
    m.put(type="summary", summary="Algo", leafUuid="u1").put(type="mode", mode="plan")
    m.person(0, newField={"a": [1, None]})
    m.put(type="zz-nuevo", value=1).line("zz-otro", 5, value=[])
    m.line("progress", 6, data={"message": {"type": "assistant", "message": {
        "id": "msg_dentro", "model": OPUS, "usage": {"input_tokens": M, "output_tokens": M}}}})
    m.reply(10, (M, 0), newField="b").put(type="ai-title", aiTitle="Algo")
    w.same({"requests": 1, "cost_usd": 4.0, "working_ms": 10_000, "rounds": 1, "broken_lines": Either(0, "no está")},
           pick(w.row(f, "list"), "requests", "cost_usd", "working_ms", "rounds", "broken_lines"))


def times_in(value, name=""):
    """Todos los números de un JSON que son un tiempo, con su nombre."""
    if isinstance(value, dict):
        for key, item in value.items():
            yield from times_in(item, key if not key.isdigit() else name)
    elif isinstance(value, list):
        for item in value:
            yield from times_in(item, name)
    elif name.endswith("ms") and isinstance(value, (int, float)):
        yield name, value


@check("files", "el reloj da un salto hacia atrás", says("El reloj del ordenador puede dar saltos hacia atrás."))
def _(w):
    # A mitad de una herramienta el reloj se atrasa una hora: se pide en 10 y su resultado llega en −3590.
    # Cuánto trabajó se puede contar de varias maneras y no se mira. Sí que ningún tiempo sea negativo ni pase
    # de un día, que es lo que sale al restar al revés, y que estén las 3 peticiones.
    f = w.folder()
    m = f.session().person(0).call(10, "Bash", "t1").result(-3590, "t1").reply(-3580)
    m.person(-3300).reply(-3290)
    row = w.row(f, "show", ONE)
    found = list(times_in(row))
    w.need(len(found) > 5, "tiempos", found)
    w.same([], [f"{name}={value}" for name, value in found if not 0 <= value <= 86_400_000], "imposibles")
    w.same({"requests": 3}, pick(row, "requests"))


@check("files", "no cambia, ni crea, ni borra nada",
       asks("Solo lee. No cambia, ni crea, ni borra nada en la carpeta de Claude Code."))
def _(w):
    f = w.folder()
    m = f.session(ONE).person(0)
    m.agent(5, "a1").reply(20)
    m.reply(30).raw('{"type":"assistant","uu')
    f.session(TWO).person(0).reply(10)
    before, answered = photo(f.home / ".claude"), 0
    for order in every_order(ONE, TWO):
        for options in ((), ("--json",)):
            answered += bool(w.ask(f, *order, *options).out.strip())
    w.ask(f, "page", ONE, "--out", w.place("out") / "p.html")
    w.run("list", home=f.home)
    after = photo(f.home / ".claude")
    w.need(answered, "alguna respuesta", "nada")
    w.same([], sorted(name for name in {*before, *after} if before.get(name) != after.get(name)), "cambia")


@check("files", "una línea de 5 MB se lee entera", says("Un fichero de 200 MB, líneas de 5 MB y sesiones con 150 subagentes."))
def _(w):
    # Una respuesta que ocupa 5 MB, sin pasarse, y otra corta después. Cada una con 1 000 000 de entrada: 2
    # peticiones y 8 $.
    f = w.folder()
    text = "Una línea larga. " * (4_990_000 // 18)  # la «í» ocupa dos bytes: 18 cada vez
    f.session().person(0).reply(10, (M, 0), block={"type": "text", "text": text}).reply(20, (M, 0))
    w.same({"requests": 2, "cost_usd": 8.0}, pick(w.row(f, "list"), "requests", "cost_usd"))


@check("files", "unos bytes que no son texto no paran el resto", asks("Una línea rota se cuenta y se sigue."))
def _(w):
    # Una línea con dos bytes que no son UTF-8, entre dos respuestas. Si es rota o se lee como se pueda no lo
    # dice, y no se mira; que lo de después está, sí.
    f = w.folder()
    m = f.session().person(0).reply(10)
    m.raw(b'{"type":"system","content":"\xff\xfe"}\n').reply(20)
    w.same({"requests": 2, "working_ms": 20_000}, pick(w.row(f, "list"), "requests", "working_ms"))


# ───────────────────────────── manners ─────────────────────────────


def refused(run):
    """Cómo dijo que no: el código, si contestó algo y si dijo algo a quien mira."""
    return {"código": run.code, "salida": "algo" if run.out.strip() else "vacía",
            "errores": "algo" if run.err.strip() else "nada"}


REFUSED = {"código": 2, "salida": "vacía", "errores": "algo"}
CODES = lab("**It ends with** 0 if it did what it was asked, 1 if it did and the answer is no (a check fails, two "
            "things differ, a limit is passed), 2 if it could not (wrong arguments, a file that is not there), and "
            "130 after Ctrl-C.")
ANSWER = lab("**Standard output is the answer** and standard error is for whoever watches.")


@check("manners", "acaba con 0 cuando lo hace", CODES)
def _(w):
    # En `compare` dos sesiones distintas son «two things differ», que podría ser un 1: valen los dos.
    # Acabar con 0 sin contestar no es haberlo hecho.
    f = w.folder()
    f.session(ONE).person(0).reply(10)
    f.session(TWO).person(0).reply(20)
    codes = {}
    for order in every_order(ONE, TWO):
        for options in ((), ("--json",)):
            run = w.ask(f, *order, *options)
            codes[" ".join([order[0], *options])] = run.code if run.out.strip() else "sin respuesta"
    _page, run, _out = page_of(w, f)
    codes["page"] = run.code
    w.same({name: Either(0, 1) if "compare" in name else 0 for name in codes}, codes)


@check("manners", "con argumentos malos acaba con 2 y lo dice por los errores", CODES, ANSWER)
def _(w):
    f = w.folder()
    f.session(ONE).person(0).reply(10)
    for order in ("recipe", "cost --by planet", "list --limit many", "list --since someday", "show", f"compare {ONE}"):
        w.same(REFUSED, refused(w.ask(f, *order.split())), shown(order))


@check("manners", "si no está la carpeta o los precios, acaba con 2", CODES, ANSWER)
def _(w):
    # Y si no puede escribir la página: el sitio que se le da está dentro de un fichero.
    f = w.folder()
    f.session(ONE).person(0).reply(10)
    file = w.place("out") / "file"
    file.write_text("")
    for name, order in (("--from", ("list", "--from", w.tmp / "none")),
                        ("--prices", ("list", "--from", f.root, "--prices", w.tmp / "none.toml")),
                        ("--out", ("page", ONE, "--from", f.root, "--out", file / "p.html"))):
        run = w.run(*order)
        w.same({"código": 2, "errores": "algo"}, refused(run), name)


@check("manners", "si no está la sesión, acaba con 2 y no hace la página", CODES, ANSWER)
def _(w):
    f = w.folder()
    f.session(ONE).person(0).reply(10)
    out = w.place("out")
    for order in (("show", "ffff"), ("compare", ONE, "ffff"), ("page", "ffff", "--out", out / "p.html")):
        w.same(REFUSED, refused(w.ask(f, *order)), order[0])
    w.same([], [path.name for path in out.iterdir()], "escrito")


@check("manners", "con --json, solo objetos y uno por línea", asks("Un objeto por línea."),
       lab("With `--json` the answer is JSON, one object for each line."))
def _(w):
    # Hay una línea rota: si se avisa, que no sea en medio de la respuesta.
    f = w.folder()
    f.session(ONE).person(0).reply(10).raw("rota\n").reply(20)
    f.session(TWO).person(0).reply(20)
    for order, count in ((("list",), 2), (("show", ONE), 1), (("cost", "--by", "model"), 1), (("compare", ONE, TWO), 1)):
        kinds = []
        for line in w.ask(f, *order, "--json").out.splitlines():
            try:
                kinds.append(type(json.loads(line)).__name__)
            except ValueError:
                kinds.append(short(line, 30) or "línea vacía")
        w.same(["dict"] * count, kinds, order[0])


@check("manners", "con Ctrl-C acaba con 130", CODES)
def _(w):
    # Los precios son una tubería en la que nadie escribe: el programa se queda esperando a leerla, y ahí llega
    # el Ctrl-C. Morir por la señal es lo mismo: es lo que una terminal enseña como 130. Hay quien solo lo apunta
    # y lo mira cuando sigue leyendo: si no acaba enseguida, se le dan los precios para que siga. Y si el programa
    # no quiere leer una tubería, y lo dice o contesta sin ella, esto no se puede probar. Antes tiene que contestar
    # sin Ctrl-C: quien está siempre colgado también acaba así.
    f = w.folder()
    f.session(ONE).person(0).reply(10)
    w.need(w.ask(f, "list").out.strip(), "que conteste sin Ctrl-C", "nada")
    pipe = w.tmp / "pipe.toml"
    os.mkfifo(pipe)
    process = subprocess.Popen(
        [*w.program, "list", "--from", str(f.root), "--prices", str(pipe)], stdin=subprocess.DEVNULL,
        stdout=subprocess.PIPE, stderr=subprocess.PIPE, cwd=w.cwd, start_new_session=True,
        env={**{key: os.environ[key] for key in KEPT if key in os.environ}, "HOME": str(w.home), "TZ": "UTC0"})
    try:
        said = b"".join(process.communicate(timeout=1.5)).decode("utf-8", "replace")
    except subprocess.TimeoutExpired:
        process.send_signal(signal.SIGINT)
    else:
        w.need(said.strip() and not crashed(process.returncode, said), "que lea los precios, o diga por qué no",
               f"código {process.returncode}: {short(said, 60) or 'nada'}")
        raise Skip("acabó sin leer la tubería")
    try:
        process.communicate(timeout=1)
    except subprocess.TimeoutExpired:
        with contextlib.suppress(OSError):  # si ya no hay nadie leyendo
            write = os.open(pipe, os.O_WRONLY | os.O_NONBLOCK)
            time.sleep(0.2)
            os.write(write, PRICES.encode())
            os.close(write)
    try:
        process.communicate(timeout=5)
    except subprocess.TimeoutExpired:
        os.killpg(process.pid, signal.SIGKILL)
        process.communicate()
        raise Fail("130", "seguía 5 s después") from None
    w.same(Either(130, -signal.SIGINT), process.returncode, "código")


@check("manners", "solo escribe donde se le dice",
       lab("**It writes only inside the lab**, or where somebody tells it to."))
def _(w):
    # Ni en la carpeta donde se ejecuta ni en la de la persona, que están vacías, queda nada.
    f = w.folder()
    f.session(ONE).person(0).reply(10)
    f.session(TWO).person(0).reply(10)
    out = w.place("out")
    answered = sum(bool(w.ask(f, *order).out.strip()) for order in every_order(ONE, TWO))
    w.ask(f, "page", ONE, "--out", out / "p.html")
    w.need(answered, "alguna respuesta", "nada")
    w.same([], sorted(str(path.relative_to(w.tmp)) for place in (w.home, w.cwd) for path in place.rglob("*")), "queda")


# ───────────────────────────── expected ─────────────────────────────


@check("expected", "--help dice las órdenes que hay", assumed("Quien no lo conoce empieza por `--help`."))
def _(w):
    run = w.run("--help")
    w.same({"código": 0, "faltan": []},
           {"código": run.code, "faltan": [name for name in ("list", "show", "cost", "compare", "page") if name not in run.out]})


@check("expected", "sin --json se lee, y sin colores por una tubería",
       assumed("Sin `--json` contesta algo para leer, con el nombre de lo que cuenta y su dinero; y los códigos de "
               "color de la terminal no se cuelan en un fichero ni en una tubería."))
def _(w):
    # La sesión de la página: proyecto shop, agentes Alfa y Beta, 12,5 $. Y otra que no cuesta nada.
    f = page_session(w)
    f.session(TWO).person(0).reply(10, (0, 0))
    for order, names in ((("list",), ["shop", "12[.,]5"]), (("show", ONE), [ALFA, BETA, "12[.,]5"]),
                         (("cost", "--by", "model"), ["opus", "12[.,]5"]), (("compare", ONE, TWO), ["12[.,]5"])):
        out = w.ask(f, *order).out
        w.same([], [name for name in names if not re.search(name, out)], f"{order[0]}, faltan")
        w.need("\x1b" not in out, "sin colores", f"{order[0]} trae códigos de color")


@check("expected", "un principio que vale para dos sesiones no elige una",
       assumed("Si lo que se escribe vale para dos sesiones, enseñar una sin decirlo sería enseñar la que no es."))
def _(w):
    f = w.folder()
    f.session(uid("5f3c1")).person(0).reply(10)
    f.session(uid("5f3c2")).person(0).reply(10)
    run = w.ask(f, "show", "5f3c", "--json")
    w.need(run.code in (1, 2) and not run.rows() and (run.out + run.err).strip() and not crashed(run.code, run.err),
           "que diga que hay dos", run)


@check("expected", "una descripción con HTML sale como texto",
       assumed("Una página para enseñar a otros no ejecuta lo que ponga en el nombre de un agente."))
def _(w):
    f = w.folder()
    m = f.session().person(0)
    m.launch(10, "a1", name="Alfa <zqtag onload=x> & </script><zqtag>").reply(20)
    m.result(20, "toolu_a1").reply(30)
    page, _run, _out = page_of(w, f)
    w.same([], [tag for tag, _attrs in page.tags if tag == "zqtag"], "etiquetas")
    w.need(re.search(ALFA, page.source), "el agente", "no está")


@check("expected", "un nombre largo y sin letras inglesas no lo rompe",
       assumed("Los nombres de verdad son largos y llevan eñes: ni se cambian ni, al recortarlos, se rompe nada."))
def _(w):
    # Cada letra ocupa tres bytes, y los tres nombres están corridos uno: quien recorte por bytes, corte por
    # donde corte, parte una letra por la mitad en dos de ellos.
    f = w.folder()
    names = {id: "ab"[:n] + "語" * 30 for n, id in enumerate((ONE, TWO, THREE))}
    for id, name in names.items():
        m = f.session(id, cwd=f"/home/ana/{name}").person(0)
        m.launch(10, "a1", name=name).reply(20)
        m.result(20, "toolu_a1").reply(30)
    for order in (("list",), ("show", ONE), ("show", TWO), ("show", THREE), ("cost", "--by", "project")):
        run = w.ask(f, *order)
        w.need(run.out.strip() and not crashed(run.code, run.err), "que conteste", f"{order[0]}: {run}")
    page, _run, _out = page_of(w, f)
    w.need("語" in page.source, "el nombre, en la página", "no está")
    found = {id: row.get("project") for id, row in by(w.rows(f, "list"), "session").items()}
    w.same(names, found, "project")


@check("expected", "las herramientas de los agentes también cuentan",
       assumed("«Qué herramientas se llevaron el tiempo» de una sesión son también las que usaron sus agentes."))
def _(w):
    # El principal usa Bash de 1 a 3 = 2 s; su agente, de 10 a 25 = 15 s: 2 veces y 17 s.
    f = w.folder()
    m = f.session().person(0).call(1, "Bash", "t1").result(3, "t1")
    m.launch(10, "a1").call(10, "Bash", "t2").result(25, "t2").reply(30)
    m.result(30, "toolu_a1").reply(40)
    tools = by(rows_of(w.row(f, "show", ONE), "by_tool"), "tool")
    w.same({"calls": 2, "total_ms": 17_000, "longest_ms": 15_000},
           pick(tools.get("Bash", {}), "calls", "total_ms", "longest_ms"))


@check("expected", "lo que gastan los agentes de una vuelta es de esa vuelta",
       assumed("Si las vueltas no llevan lo de sus agentes, su suma no da lo que costó la sesión."))
def _(w):
    # Primera vuelta: lanzar (1 000 000 de entrada = 4 $), el agente (500 000 = 2 $) y acabar (250 000 = 1 $):
    # 3 peticiones y 7 $. Segunda: 1 petición de 100 000 de salida = 2 $.
    f = w.folder()
    m = f.session().person(0)
    m.launch(10, "a1", tokens=(M, 0)).reply(20, (500_000, 0))
    m.result(20, "toolu_a1").reply(30, (250_000, 0)).person(100).reply(110, (0, 100_000))
    rounds = rows_of(w.row(f, "show", ONE), "by_round")
    w.same([{"requests": 3, "cost_usd": 7.0}, {"requests": 1, "cost_usd": 2.0}],
           [pick(r, "requests", "cost_usd") for r in rounds])


@check("expected", "la misma pregunta da la misma respuesta",
       assumed("Con los mismos ficheros sale lo mismo y en el mismo orden, o no se puede comparar una vez con otra."))
def _(w):
    # Seis agentes iguales de tipos distintos, seis herramientas y seis modelos sin precio: si algo sale en el
    # orden que toque, en cinco veces se nota.
    f = w.folder()
    m = f.session().person(0)
    for n in range(6):
        m.call(1, f"Tool{n}", f"t{n}").result(2, f"t{n}")
        m.agent(5, f"a{n}", kind=f"kind-{n}").reply(10, (100, 0), model=f"claude-nova-{n}")
    m.reply(20)
    for order in (("show", ONE), ("cost", "--by", "agent"), ("cost", "--by", "model")):
        found = {w.ask(f, *order, "--json").out for _time in range(5)}
        w.need(len(found) == 1 and found != {""}, "siempre lo mismo", f"{' '.join(order[:3:2])}: {len(found)} distintas")


@check("expected", "que se cierre la tubería no es un fallo",
       assumed("`cc-past list | head` no acaba con un mensaje de que el programa se ha roto."))
def _(w):
    # La salida es una tubería que ya no lee nadie: escribir en ella falla a la primera.
    f = w.folder()
    f.session().person(0).reply(10)
    for order in (("list",), ("list", "--json"), ("show", ONE)):
        w.need(w.ask(f, *order).out.strip(), "que conteste cuando hay quien lea", "nada")
        read, write = os.pipe()
        os.close(read)
        try:
            process = subprocess.run(
                [*w.program, *order, "--from", str(f.root), "--prices", str(w.prices())], stdin=subprocess.DEVNULL,
                stdout=write, stderr=subprocess.PIPE, cwd=w.cwd, timeout=LIMIT,
                env={**{key: os.environ[key] for key in KEPT if key in os.environ}, "HOME": str(w.home), "TZ": "UTC0"})
        finally:
            os.close(write)
        said = process.stderr.decode("utf-8", "replace")
        w.need(not crashed(process.returncode, said), "que no se rompa", f"código {process.returncode}: {short(said, 60)}")


# ───────────────────────────── speed ─────────────────────────────

SPEED = asks("200 MB en menos de 5 segundos y con menos de 200 MB de memoria, compilado con `--release` en una máquina de GitHub.")
SEEN = says("Un fichero de 200 MB, líneas de 5 MB y sesiones con 150 subagentes.")
AGENTS, EACH, MAIN = 150, 700_000, 100_000_000  # 150 agentes de 0,7 MB y un principal de 100 MB: 205 MB
PATIENCE = 60  # segundos que se deja a quien tiene que tardar menos de 5

# Un programa aparte que ejecuta el que se mide: así la memoria de este examen no cuenta en la suya. Mira la
# mayor que tuvo y, en Linux, también la que es solo suya, sin las páginas de un fichero puesto en memoria. Si
# no acaba en el tiempo que se le deja, lo para.
MEASURE = r"""
import json, os, subprocess, sys, time
begin = time.monotonic()
with open(sys.argv[1], "wb") as sink:
    child = subprocess.Popen(sys.argv[3:], stdin=subprocess.DEVNULL, stdout=sink, stderr=subprocess.DEVNULL)
own = 0
while True:
    pid, status, usage = os.wait4(child.pid, os.WNOHANG)
    if pid:
        break
    if time.monotonic() - begin > float(sys.argv[2]):
        os.kill(child.pid, 9)
    try:
        with open(f"/proc/{child.pid}/status") as facts:
            own = max([own, *(int(line.split()[1]) for line in facts if line.startswith("RssAnon"))])
    except OSError:
        pass
    time.sleep(0.005)
print(json.dumps({"seconds": time.monotonic() - begin, "code": os.waitstatus_to_exitcode(status),
                  "most": usage.ru_maxrss * (1 if sys.platform == "darwin" else 1024), "own": own * 1024}))
"""


class Big:
    """Una sesión de 205 MB con 150 agentes. Se escribe una vez y la usan las cuatro de `speed`."""

    folder = None
    measured = {}

    @classmethod
    def write(cls, place):
        cls.folder = folder = Folder(place)
        # Lo que devuelven las herramientas, de tamaños distintos y con saltos de línea y comillas, como de verdad.
        text = 'fn main() {\\n    println!(\\"línea\\");\\n}\\n// una línea de código como otra cualquiera\\n'
        blobs = [text * (size // len(text) + 1) for size in (300, 1_200, 4_000, 9_000, 20_000, 1_500, 700, 40_000)]
        cls.requests = cls.size = 0
        cls.fill(folder.session(ONE), MAIN, blobs, first=blobs[0] + text * (4_990_000 // len(text.encode())))
        main = folder.session(ONE)
        for n in range(AGENTS):
            cls.fill(main.agent(10 + n, f"a{n:03d}", name=f"Agente {n}"), EACH, blobs, 10 + n)
        assert cls.size > 200e6, f"solo son {cls.size} bytes"

    @classmethod
    def fill(cls, file, size, blobs, start=0, first=None):
        """Preguntas y respuestas hasta llegar a ese tamaño, una petición por segundo."""
        name = file.agent_id or "main"
        head = (f'"sessionId":"{ONE}","cwd":"/home/ana/shop","version":"2.1.358","isSidechain":'
                + (f'true,"agentId":"{name}"' if file.agent_id else "false"))
        written = n = 0
        with open(file.path, "ab") as out:
            while written < size:
                n += 1
                if not file.agent_id and n % 100 == 1:  # la persona escribe cada cien peticiones
                    out.write((f'{{"type":"user","uuid":"{name}-{n}p","timestamp":"{clock(start + n - 0.5)}",{head},'
                               '"promptSource":"typed","message":{"role":"user","content":"Sigue"}}\n').encode())
                asked, answered = clock(start + n), clock(start + n + 0.4)
                blob = first if first and n == 5 else blobs[n % len(blobs)]
                lines = (
                    f'{{"type":"assistant","uuid":"{name}-{n}a","timestamp":"{asked}",{head},"message":{{"id":"msg_{name}_{n}",'
                    f'"role":"assistant","model":"{OPUS}","content":[{{"type":"tool_use","id":"toolu_{name}_{n}","name":"Bash",'
                    f'"input":{{"command":"cat {n}"}}}}],"stop_reason":"tool_use","usage":{{"input_tokens":1,"output_tokens":2,'
                    f'"cache_read_input_tokens":3,"cache_creation_input_tokens":0}}}}}}\n'
                    f'{{"type":"user","uuid":"{name}-{n}u","timestamp":"{answered}",{head},"message":{{"role":"user","content":'
                    f'[{{"type":"tool_result","tool_use_id":"toolu_{name}_{n}","content":"{blob}"}}]}}}}\n').encode()
                out.write(lines)
                written += len(lines)
        cls.requests += n
        cls.size += written

    @classmethod
    def measure(cls, w, order):
        """Cuánto tarda y cuánta memoria usa una orden. Si pasa del tiempo por poco, se repite: puede ser del ordenador."""
        if cls.folder is None:
            cls.write(w.big)
        if order not in cls.measured:
            args = [order, *([ONE] if order == "show" else []), "--json", "--from", str(cls.folder.root), "--prices", str(w.prices())]
            env = {**{key: os.environ[key] for key in KEPT if key in os.environ}, "HOME": str(w.home), "TZ": "UTC0"}
            runs = []
            while not runs or (len(runs) < 2 and 5 <= runs[0]["seconds"] < 15):
                out = w.tmp / f"{order}.json"
                done = subprocess.run([sys.executable, "-c", MEASURE, str(out), str(PATIENCE), *w.program, *args],
                                      env=env, cwd=w.cwd, stdout=subprocess.PIPE)
                runs.append({**json.loads(done.stdout), "rows": Run(0, out.read_text("utf-8", "replace"), "").rows()})
            cls.measured[order] = min(runs, key=lambda run: run["seconds"])
        found = cls.measured[order]
        if found["seconds"] > PATIENCE:
            raise Fail("que acabe", f"seguía a los {PATIENCE} s")
        row = found["rows"][0] if found["rows"] else {}
        w.same({"agents": AGENTS, "requests": cls.requests}, pick(row, "agents", "requests"))
        return found


def speed_checks(order):
    @check("speed", f"{order}: 200 MB en menos de 5 segundos", SPEED, SEEN)
    def _(w):
        found = Big.measure(w, order)
        w.need(found["seconds"] < 5, f"menos de 5 s (tardó {found['seconds']:.2f})", f"{found['seconds']:.2f} s")

    @check("speed", f"{order}: con menos de 200 MB de memoria", SPEED, SEEN)
    def _(w):
        # Vale la mayor memoria que tuvo o, si se puede saber, la que es solo suya: quien pone un fichero en
        # memoria tiene ahí páginas que el sistema quita cuando quiere.
        found = Big.measure(w, order)
        most, own = found["most"] / 1e6, found["own"] / 1e6
        said = f"{most:.0f} MB" + (f", {own:.0f} solo suyos" if own else "")
        w.need(min(most, own or most) < 200, f"menos de 200 MB (usó {said})", said)


speed_checks("list")
speed_checks("show")


# ───────────────────────────── Examinar ─────────────────────────────


def examine(check, program, tmp):
    """Hace una comprobación. Pase lo que pase con ella, vuelve con su resultado."""
    begin = time.monotonic()
    place = Path(tempfile.mkdtemp(prefix="c-", dir=tmp))
    w = Work(program, place)
    try:
        check.function(w)
        ok, want, got = True, *("; ".join(dict.fromkeys(texts)) for texts in zip(*w.notes))
    except Fail as fail:
        ok, want, got = False, fail.want, fail.got
    except Skip as skip:
        ok, want, got = True, "aquí no se puede probar", str(skip)
    except Exception as error:  # la respuesta venía de una manera que no se esperaba, o se rompió la comprobación
        ok, want, got = False, "una respuesta que se entienda", f"{type(error).__name__}: {error}"
    for path in [place, *place.rglob("*")]:  # para poder borrar lo que se dejó sin permiso
        if not path.is_symlink() and not os.access(path, os.R_OK):
            path.chmod(0o700)
    shutil.rmtree(place, ignore_errors=True)
    return {"group": check.group, "name": check.name, "ok": ok, "expected": want, "got": got,
            "seconds": round(time.monotonic() - begin, 3)}


def command_of(program):
    """El programa como se ejecuta: uno del PATH, un fichero, o un `.py` con este mismo Python."""
    path = program if os.path.isfile(program) else shutil.which(program)
    if path is None:
        return None
    path = os.path.abspath(path)
    return [sys.executable, path] if path.endswith(".py") else [path]


def listed():
    """`lista.md`: cada comprobación y la frase de la que sale."""
    lines = ["# Las comprobaciones, y de dónde sale cada una", "",
             "La hace `python3 exam.py --lista > lista.md`. Entre paréntesis, dónde está escrita la frase: en la "
             "petición (`peticion.md`), en el formato (`formato.md`) o en la arquitectura del laboratorio "
             "(`docs/architecture.md`). Las de `expected` no están escritas en ningún sitio: es lo que se daría "
             "por supuesto.", ""]
    for group in GROUPS:
        found = [check for check in CHECKS if check.group == group]
        lines += [f"## {group} ({len(found)})", ""]
        for check in found:
            quotes = " · ".join(f"«{quote.text}» ({quote.source})" for quote in check.quotes)
            lines.append(f"- **{check.name}** — {quotes}")
        lines.append("")
    return "\n".join(lines)


def main():
    parser = argparse.ArgumentParser(description="El examen de cc-past.")
    parser.add_argument("--program", help="el programa que se examina: su nombre en el PATH o su ruta")
    parser.add_argument("--only", action="append", choices=GROUPS, metavar="GRUPO", help="solo este grupo: " + ", ".join(GROUPS))
    parser.add_argument("--speed", action="store_true", help="también con 200 MB y 150 agentes")
    parser.add_argument("--json", metavar="FICHERO", help="deja aquí los resultados")
    parser.add_argument("--jobs", type=int, default=min(8, os.cpu_count() or 2), help="cuántas a la vez")
    parser.add_argument("--lista", action="store_true", help="escribe la lista de comprobaciones y no examina nada")
    args = parser.parse_args()
    if args.lista:
        print(listed())
        return 0
    if not args.program:
        parser.error("falta --program")
    if "speed" in (args.only or ()) and not args.speed:
        parser.error("el grupo speed solo se hace con --speed")
    program = command_of(args.program)
    if program is None:
        parser.error(f"no está el programa {args.program}")
    # Quien lanza esto con `&` puede dejar el Ctrl-C ignorado, y lo heredaría el programa que se examina.
    signal.signal(signal.SIGINT, signal.default_int_handler)
    chosen = [check for check in CHECKS if check.group in (args.only or GROUPS) and (args.speed or check.group != "speed")]

    results = []
    with tempfile.TemporaryDirectory(prefix="cc-past-exam-", ignore_cleanup_errors=True) as tmp:
        # Las de `speed`, de una en una y cuando ya no hay nadie más: miden.
        for group, jobs in ((False, max(1, args.jobs)), (True, 1)):
            with concurrent.futures.ThreadPoolExecutor(jobs) as pool:
                now = [check for check in chosen if (check.group == "speed") == group]
                for result in pool.map(lambda check: examine(check, program, tmp), now):
                    results.append(result)
                    size = 60 if result["ok"] else 160
                    print(f"{'ok  ' if result['ok'] else 'FAIL'}  {result['group']:<8}  {result['name']}"
                          f" — esperado: {short(result['expected'], size)} — salió: {short(result['got'], size)}", flush=True)

    print()
    for group in GROUPS:
        found = [result["ok"] for result in results if result["group"] == group]
        if found:
            print(f"{group:<8}  {sum(found)}/{len(found)}")
    right = sum(result["ok"] for result in results)
    print(f"{'total':<8}  {right}/{len(results)}")
    if args.json:
        Path(args.json).write_text(json.dumps({"program": args.program, "right": right, "checks": results},
                                              ensure_ascii=False, indent=1) + "\n", "utf-8")
    return 0 if right == len(results) else 1


if __name__ == "__main__":
    sys.exit(main())
