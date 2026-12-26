#!/usr/bin/env python3
"""El segundo examen de `cc-past`: los casos difíciles.

    python3 exam2.py --program cc-past [--only GRUPO] [--speed] [--json FICHERO]

Es como `exam.py`, del que usa casi todo: cada caso escribe sus propias sesiones, inventadas, ejecuta el
programa con ellas y compara lo que contesta con lo que está calculado a mano en su comentario. Aquí están las
mezclas de cosas que por separado van bien. Cada caso dice, además, su gravedad (`grave`, `media` o `leve`), de
qué lista sale (`a`, `b`…, las de quienes revisaron una versión, o `propio`) y la frase que lo manda.

Los del grupo `extra` no salen de lo que está escrito: se cuentan aparte y no cambian cómo acaba. Acaba con 0 si
todos los demás están bien, con 1 si falla alguno y con 2 si no se pudo examinar.
"""

import argparse
import concurrent.futures
import itertools
import json
import os
import random
import re
import signal
import sys
import tempfile
from pathlib import Path

from exam import (ALFA, BETA, HAIKU, M, ONE, OPUS, PRICES, SUMS, THREE, TWO, Big, Check, Either, Fail, Folder, Words, asks,
                  assumed, by, clock, command_of, crashed, examine, lab, page_of, path_of, photo, pick, refused, rows_of, says,
                  search, short, shown, talk, uid, unreadable)

GROUPS = ("path", "time", "cost", "copies", "files", "private", "text", "page", "speed", "extra")
GRAVITIES = ("grave", "media", "leve")
KINDS = ("input", "output", "cache_read", "cache_write_5m", "cache_write_1h")
NOVA = "claude-nova-9"  # un modelo que no está en la tabla de precios


class Case(Check):
    """Una comprobación que dice también su gravedad y de qué lista sale."""

    def __init__(self, group, name, gravity, source, quotes, function):
        super().__init__(group, name, quotes, function)
        self.gravity, self.source = gravity, source


CASES = []


def case(group, name, gravity, source, *quotes):
    """Apunta un caso con su gravedad, su lista y las frases que lo mandan."""

    def keep(function):
        CASES.append(Case(group, name, gravity, source, quotes, function))
        return function

    return keep


KNOWS = lab("**It says what it does not know.**")
NEVER = asks("**Nada de lo que se dijo sale nunca**: ni preguntas, ni respuestas, ni órdenes, ni resultados, ni rutas, "
             "ni en la pantalla, ni en el JSON, ni en la página, ni en un error.")


def behind(file, t, id, **more):
    """Lanza un agente en segundo plano: a su llamada se le contesta enseguida."""
    child = file.launch(t, id, **more)
    file.result(t, "toolu_" + id)
    return child


def whose(row, start, end):
    """De quién es, según `path`, el rato entre estos dos segundos: cuántos de cada agente."""
    found = {}
    for agent, at, seconds in path_of(row):
        inside = round(min(end, at + seconds) - max(start, at), 3)
        if inside > 0:
            found[agent] = round(found.get(agent, 0) + inside, 3)
    return found


def agents_of(row):
    return by(rows_of(row, "by_agent"), "agent")


def tools_of(row):
    return by(rows_of(row, "by_tool"), "tool")


def said(run):
    """Todo lo que lee quien lo ejecuta en una terminal."""
    return run.out + run.err


def has(number, text):
    """Si un texto dice este número de segundos: `57 s`, `57.0 s`, `0:57` y `57000 ms` lo dicen."""
    return bool(re.search(rf"(?<!\d){number}(?:000)?(?!\d)", text))


# ───────────────────────────── path: a quién esperó el final ─────────────────────────────

WAITS = asks("Cuando el principal espera a varios, ese rato es del último en acabar; y así también dentro de ellos.")
AHEAD = says("Un agente lanzado en primer plano: el `tool_use` se llama `Agent`, y su `tool_result` llega cuando el agente "
             "acaba. En segundo plano, el `tool_result` llega enseguida y, cuando el agente acaba, entra un aviso.")

# «A quién esperó» se puede mirar desde el principio (a quién tiene llamado) o desde el final (qué acabó el último
# antes de seguir). Las sesiones de aquí están hechas para que las dos maneras digan lo mismo, y solo se mira el rato
# en que lo dicen.


@case("path", "quien espera a uno de delante no espera a los de detrás", "grave", "ae", WAITS, AHEAD)
def _(w):
    # Detrás van b1, de 5 a 100, y b2, de 6 a 150. Delante, f3, de 10 a 70, y el principal lo espera. Después el
    # principal sigue con lo suyo hasta 205, cuando los de detrás ya han acabado. De 10 a 70 son 60 s de f3.
    f = w.folder()
    m = f.session().person(0)
    behind(m, 5, "b1").reply(100)
    behind(m, 6, "b2").reply(150)
    m.launch(10, "f3").reply(70)
    m.result(70, "toolu_f3").call(75, "Bash", "t1").result(200, "t1").reply(205)
    m.notice(205).reply(207).notice(207).reply(210)
    w.same({"f3": 60}, whose(w.row(f, "show", ONE), 10, 70), "de 10 a 70")


@case("path", "la persona escribe con un agente en marcha", "grave", "d", asks("a quién estuvo esperando el final"), WAITS)
def _(w):
    # El principal deja detrás a c3, de 5 a 680, y trabaja de 0 a 600. La persona lo lee y escribe en 660, y el principal
    # trabaja hasta 700. A c3 no lo esperaba nadie: solo es suyo el minuto en que no trabaja nadie más.
    f = w.folder()
    m = f.session().person(0)
    behind(m, 5, "c3").reply(680)
    m.call(10, "Bash", "t1").result(590, "t1").reply(600).person(660).reply(700)
    row = w.row(f, "show", ONE)
    w.same({"main": 600}, whose(row, 0, 600), "de 0 a 600")
    w.same({"c3": 60}, whose(row, 600, 660), "de 600 a 660")
    w.same({"main": 40}, whose(row, 660, 700), "de 660 a 700")


@case("path", "la persona escribe mientras se espera a un agente", "media", "propio", WAITS, AHEAD)
def _(w):
    # El principal espera a a1 de 10 a 60, y la persona escribe en 25. Lo único que el principal tiene entre manos sigue
    # siendo la llamada a a1: esos 50 s son de a1.
    f = w.folder()
    m = f.session().person(0)
    m.launch(10, "a1").reply(60)
    m.person(25, source="queued").result(60, "toolu_a1").reply(70)
    w.same({"a1": 50}, whose(w.row(f, "show", ONE), 10, 60), "de 10 a 60")


@case("path", "los dos resultados, en la misma línea", "media", "propio", WAITS, says("Una línea puede traer varios"))
def _(w):
    # El principal espera a dos desde 10, y lo que devuelven le llega junto, en 70. En una sesión acaba antes a1, en 40, y en
    # la otra, b2. Los 60 s son del que acaba el último.
    f = w.folder()
    for id, a_ends, b_ends in ((ONE, 40, 70), (TWO, 70, 40)):
        m = f.session(id).person(0)
        m.launch(10, "a1").reply(a_ends)
        m.launch(10, "b2").reply(b_ends)
        m.result(70, "toolu_a1", "toolu_b2").reply(80)
    w.same({"b2": 60}, whose(w.row(f, "show", ONE), 10, 70), "acaba antes a1")
    w.same({"a1": 60}, whose(w.row(f, "show", TWO), 10, 70), "acaba antes b2")


@case("path", "dentro de un agente, el rato también es de quien él espera", "media", "a", WAITS, AHEAD)
def _(w):
    # El principal espera a x1. x1 deja detrás a y2, de 20 a 150, espera a z3, de 30 a 90, y sigue con lo suyo
    # hasta 165. De 30 a 90 son 60 s de z3.
    f = w.folder()
    m = f.session().person(0)
    x = m.launch(10, "x1")
    behind(x, 20, "y2").reply(150)
    x.launch(30, "z3").reply(90)
    x.result(90, "toolu_z3").call(95, "Bash", "t1").result(160, "t1").reply(165)
    m.result(165, "toolu_x1").reply(170)
    w.same({"z3": 60}, whose(w.row(f, "show", ONE), 30, 90), "de 30 a 90")


@case("path", "el agente que escribe algo justo después de contestar", "media", "ae", AHEAD, WAITS)
def _(w):
    # a1 trabaja de 10 a 70, y su última línea queda escrita 3 ms después del `tool_result` de su llamada.
    f = w.folder()
    m = f.session().person(0)
    a = m.launch(10, "a1").reply(50)
    m.result(70, "toolu_a1")
    a.reply(70.003)
    m.reply(80)
    w.same({"a1": 60}, whose(w.row(f, "show", ONE), 10, 70), "de 10 a 70")


@case("path", "sin meta.json, o si no dice de qué llamada es", "media", "propio",
      says("Puede faltar el fichero, o cualquier campo."), says("si no, lo lanzó el principal"), WAITS)
def _(w):
    # En las dos sesiones el principal espera a a1 de 10 a 60. En una falta su `meta.json`; en la otra, `toolUseId`.
    f = w.folder()
    for id in (ONE, TWO):
        m = f.session(id).person(0)
        a = m.launch(10, "a1", meta=id == TWO).reply(60)
        m.result(60, "toolu_a1").reply(70)
    a.path.with_suffix(".meta.json").write_text('{"agentType":"Explore","description":"Mirar algo"}')
    for name, id in (("sin el fichero", ONE), ("sin toolUseId", TWO)):
        w.same([("main", 0, 10), ("a1", 10, 50), ("main", 60, 10)], path_of(w.row(f, "show", id)), name)


@case("path", "con el principal parado, el rato es del último en acabar", "grave", "propio", WAITS, AHEAD)
def _(w):
    # El principal deja detrás a a1, de 10 a 60, y a b2, de 12 a 100, acaba en 15 y espera los avisos. De 15 a 60
    # trabajan los dos: 45 s de b2, que acaba el último. De 62 a 100, solo b2: 38 s.
    f = w.folder()
    m = f.session().person(0)
    behind(m, 10, "a1").reply(60)
    behind(m, 12, "b2").reply(100)
    m.reply(15).notice(60).reply(62).notice(100).reply(110)
    row = w.row(f, "show", ONE)
    w.same({"b2": 45}, whose(row, 15, 60), "de 15 a 60")
    w.same({"b2": 38}, whose(row, 62, 100), "de 62 a 100")


@case("path", "cuando falta una pieza no queda un hueco", "media", "b",
      asks("el tiempo que trabajó la sesión, repartido sin huecos ni solapes entre los agentes"),
      says("Puede faltar el fichero, o cualquier campo."))
def _(w):
    # En la primera, a a1 lo lanzó un agente del que no está el fichero; de 20 a 50 trabaja él solo. En la segunda, el
    # principal espera a zz, del que no hay más que la llamada. En la tercera espera a a1 y a zz de 10 a 20, y de 20 a 50 solo a
    # zz: los diez primeros segundos se pueden dar a a1 o al principal; los demás, solo a él.
    f = w.folder()
    m = f.session(ONE).person(0).reply(12)
    m.agent(20, "a1", parentAgentId="zz").reply(50)
    m.notice(50).reply(60)
    f.session(TWO).person(0).call(10, "Agent", "toolu_zz").result(60, "toolu_zz").reply(70)
    m = f.session(THREE).person(0)
    m.launch(10, "a1").reply(20)
    m.call(10, "Agent", "toolu_zz").result(20, "toolu_a1").result(50, "toolu_zz").reply(60)
    w.same([("main", 0, 12), ("a1", 20, 30), ("main", 50, 10)], path_of(w.row(f, "show", ONE)), "sin quien lo lanzó")
    w.same([("main", 0, 70)], path_of(w.row(f, "show", TWO)), "sin el agente llamado")
    row = w.row(f, "show", THREE)
    w.same([{"main": 10}, Either({"a1": 10}, {"main": 10}), {"main": 40}],
           [whose(row, *span) for span in ((0, 10), (10, 20), (20, 60))], "con uno que está y otro que no")


def messy(folder, seed):
    """Una sesión revuelta, siempre la misma con la misma semilla: vueltas, órdenes largas y agentes detrás, delante,
    unos dentro de otros y retomados. Devuelve los tramos de cada uno, en milisegundos."""
    dice, count, files, spans, left = random.Random(seed), itertools.count(1), {}, {}, []

    def later(t, most=9_000):
        return round(t + dice.randrange(200, most) / 1000, 3)

    def work(file, name, start, depth):
        """Un tramo de uno, y cuándo acaba."""
        t = start
        for _step in range(dice.randrange(1, 5)):
            t, kind = later(t), dice.random() if depth < 2 else 1
            new = [f"a{next(count):03d}" for _child in range(dice.randrange(1, 4))]
            if kind < 0.35:  # delante, y los espera a todos
                ends = sorted((work(files.setdefault(id, file.launch(t, id)), id, t, depth + 1), id) for id in new)
                for t, id in ends:
                    file.result(t, "toolu_" + id)
            elif kind < 0.6:  # uno detrás
                end = work(files.setdefault(new[0], behind(file, t, new[0])), new[0], t, depth + 1)
                left.extend([end] if depth == 0 else [])
            else:
                call, end = f"t{next(count)}", later(t, 40_000)
                file.call(t, "Bash", call).result(end, call)
                t = end
        t = later(t)
        file.reply(t)
        spans.setdefault(name, []).append((round(start * 1000), round(t * 1000)))
        return t

    main, t = folder.session(), 0
    for _round in range(6):
        t = work(main.person(t), "main", t, 0)
        for end in sorted(left)[:2]:  # le llegan los avisos de dos, como mucho; los demás, en otra vuelta
            left.remove(end)
            t = work(main.notice(max(t, end)), "main", max(t, end), 0)
        old = [id for id in files if spans[id][-1][1] < t * 1000]
        if old:
            again = dice.choice(old)
            work(files[again].again(t), again, t, 1)
        t = later(t, 60_000)
    return spans


@case("path", "una sesión revuelta: path, at_once y los tiempos cuadran", "media", "propio",
      asks("el tiempo que trabajó la sesión, repartido sin huecos ni solapes entre los agentes"),
      asks("con cuánto tiempo trabajaron exactamente 0, 1, 2… agentes"),
      asks("El de la sesión es el tiempo en que trabaja al menos uno: lo que se solapa no se suma dos veces."))
def _(w):
    # Aquí no se mira a quién se da cada rato, solo que sea a uno que trabaja en él y que no falte ni sobre nada. Lo
    # que se espera sale de los tramos con que se escribió la sesión.
    for seed in (6, 21, 35):  # en estas hay también ratos en que no trabaja nadie
        f = w.folder()
        spans = messy(f, seed)
        cuts = sorted({moment for each in spans.values() for span in each for moment in span})
        busy = {(a, b): {who for who, each in spans.items() if any(start <= a and b <= end for start, end in each)}
                for a, b in zip(cuts, cuts[1:])}
        at_once = {}
        for (a, b), who in busy.items():
            at_once[len(who)] = at_once.get(len(who), 0) + b - a
        row, about = w.row(f, "show", ONE), f"sesión {seed}"
        elapsed, idle = cuts[-1] - cuts[0], at_once.get(0, 0)
        w.same({"elapsed_ms": elapsed, "working_ms": elapsed - idle, "waiting_ms": idle, "agents": len(spans) - 1},
               pick(row, "elapsed_ms", "working_ms", "waiting_ms", "agents"), about)
        w.same({id: sum(b - a for a, b in each) for id, each in spans.items()},
               {id: agent.get("working_ms") for id, agent in agents_of(row).items()}, f"{about}, cada uno")
        w.same({"most": max(at_once), "ms": {str(n): ms for n, ms in at_once.items()}}, row.get("at_once"), f"{about}, a la vez")
        wrong = []
        for (a, b), who in busy.items():
            found = whose(row, a / 1000, b / 1000)
            if not set(found) <= who or round(sum(found.values()) * 1000) != (b - a if who else 0):
                wrong.append(f"de {a / 1000} a {b / 1000} trabajan {shown(sorted(who))} y es de {shown(found)}")
        w.same([], wrong, f"{about}, path")


# ───────────────────────────── time: tramos, vueltas y herramientas ─────────────────────────────

STRETCH = asks("acaban con la última línea suya de tipo `assistant`, o `user` con un `tool_result`, antes del siguiente "
               "mensaje para él. Un mensaje que no provoca nada no es un tramo.")
BACK = says("El reloj del ordenador puede dar saltos hacia atrás.")


@case("time", "el reloj se atrasa una hora entre dos vueltas", "media", "d", BACK,
      asks("empieza con cada mensaje de la persona y llega hasta el siguiente"),
      asks("**`waiting_ms`** es lo que queda: `elapsed_ms - working_ms`"))
def _(w):
    # Una vuelta de 0 a 10, de 4 $; el reloj se atrasa, y la otra sale de −3500 a −3490, de 8 $. Cada una son 10 s
    # y una petición: 20 s. Cuánto duró en total se puede contar de varias maneras; que lo que esperó sea lo que queda y no
    # sea negativo, no.
    f = w.folder()
    f.session().person(0).reply(10, (M, 0)).person(-3500).reply(-3490, (2 * M, 0))
    row = w.row(f, "show", ONE)
    w.same({"working_ms": 20_000, "rounds": 2}, pick(row, "working_ms", "rounds"))
    rounds = sorted((pick(r, "working_ms", "requests", "cost_usd") for r in rows_of(row, "by_round")),
                    key=lambda r: str(r["cost_usd"]))
    w.same([{"working_ms": 10_000, "requests": 1, "cost_usd": money} for money in (4.0, 8.0)], rounds, "by_round")
    elapsed, waiting = row.get("elapsed_ms"), row.get("waiting_ms")
    w.need(isinstance(elapsed, int) and waiting == elapsed - 20_000 >= 0, "waiting_ms es lo que queda",
           f"elapsed_ms={elapsed} waiting_ms={waiting}")


@case("time", "el reloj se atrasa, y dos tramos de un agente se solapan", "leve", "c", BACK,
      asks("de un agente es la suma de sus tramos"), asks("con cuánto tiempo trabajaron exactamente 0, 1, 2… agentes"))
def _(w):
    # El principal trabaja de 0 a 100, el reloj se atrasa 50 s y la otra vuelta sale de 50 a 60: sus tramos suman 110 s. Y está
    # él solo: nunca trabajan dos a la vez.
    f = w.folder()
    f.session().person(0).reply(100).person(50).reply(60)
    row = w.row(f, "show", ONE)
    w.same({"stretches": 2, "working_ms": 110_000}, pick(agents_of(row).get("main", {}), "stretches", "working_ms"), "el principal")
    w.same({"at_once.most": 1, "at_once.ms.2": Either("no está", 0)}, pick(row, "at_once.most", "at_once.ms.2"))


@case("time", "la imagen que lee un agente no es un mensaje para él", "leve", "c", STRETCH,
      says("Otra línea `user` de su fichero con un texto, con `isMeta` verdadero"))
def _(w):
    # a1 lee una imagen, que entra en una línea `user` con `isMeta` y sin ningún texto, y acaba en 30. Después sí le llega un
    # mensaje, en 60, y sigue hasta 70: 2 tramos, de 20 y de 10 s.
    f = w.folder()
    m = f.session().person(0)
    a = behind(m, 10, "a1").call(12, "Read", "t1").result(15, "t1")
    a.user(15.001, [{"type": "image", "source": {"type": "base64", "media_type": "image/png", "data": "iVBORw0KGgo="}}], isMeta=True)
    a.reply(30).again(60).reply(70)
    m.reply(11).notice(70).reply(75)
    w.same({"stretches": 2, "working_ms": 30_000}, pick(agents_of(w.row(f, "show", ONE)).get("a1", {}), "stretches", "working_ms"))


@case("time", "dos mensajes seguidos: el primero no provoca nada", "media", "propio", STRETCH)
def _(w):
    # La persona escribe en 0 y otra vez en 5, y Claude contesta en 10. Entre los dos mensajes no hay ninguna línea suya:
    # hay un tramo, de 5 a 10, y dos vueltas, la primera sin trabajo.
    f = w.folder()
    f.session().person(0).person(5, source="queued").reply(10)
    row = w.row(f, "show", ONE)
    w.same({"rounds": 2, "working_ms": 5_000, "elapsed_ms": 5_000, "waiting_ms": 0},
           pick(row, "rounds", "working_ms", "elapsed_ms", "waiting_ms"))
    w.same([{"working_ms": 0, "requests": 0}, {"working_ms": 5_000, "requests": 1}],
           [pick(r, "working_ms", "requests") for r in rows_of(row, "by_round")], "by_round")


@case("time", "un error que escribe el programa también acaba un tramo", "media", "propio", STRETCH,
      says("Los errores que escribe el propio programa llevan `\"model\":\"<synthetic>\"` e `isApiErrorMessage`."))
def _(w):
    # Contesta en 10, lo intenta otra vez y en 40 escribe que no ha podido: es su última línea `assistant`. Son 40 s y,
    # como ese no es una petición, 1 petición.
    f = w.folder()
    f.session().person(0).reply(10).reply(40, (0, 0), model="<synthetic>", isApiErrorMessage=True)
    w.same({"working_ms": 40_000, "requests": 1}, pick(w.row(f, "list"), "working_ms", "requests"))


@case("time", "isMeta, isCompactSummary e is_error, dichos que no", "media", "propio",
      says("`isMeta` verdadero"), says("`isCompactSummary` verdadero"), says("y `is_error` si falló"))
def _(w):
    # Los campos están, y no son verdaderos: en una sesión son `false`, y en la otra, `null`. Una vuelta de 0 a 30, y una
    # herramienta que no falló.
    f = w.folder()
    for id, no in ((ONE, False), (TWO, None)):
        m = f.session(id).person(0, isMeta=no, isCompactSummary=no, origin=None).call(10, "Bash", "t1")
        m.user(20, [{"type": "tool_result", "tool_use_id": "t1", "content": "hecho", "is_error": no}], isMeta=no).reply(30)
        row = w.row(f, "show", id)
        w.same({"rounds": 1, "working_ms": 30_000}, pick(row, "rounds", "working_ms"), json.dumps(no))
        w.same({"calls": 1, "failed": 0}, pick(tools_of(row).get("Bash", {}), "calls", "failed"), f"{json.dumps(no)}, Bash")


@case("time", "los campos en otro orden, y otros que se llaman igual dentro", "grave", "propio",
      says("Cada línea es un objeto JSON con `type`."), says("puede traer campos y tipos que no están aquí, y se ignoran"))
def _(w):
    # Aquí `type` va el último, unas líneas llevan espacios y otras no, y dentro de lo que se le da a la herramienta y de lo que
    # devuelve hay campos que se llaman como los de la línea. Una vuelta, de 0 a 30, en shop; 2 peticiones, una de 1 000 000 de
    # entrada = 4 $; y Bash, de 10 a 20, que no falló.
    fake = {"type": "assistant", "timestamp": clock(-9000), "cwd": "/home/ana/otra", "promptSource": "typed", "isMeta": True,
            "isCompactSummary": True, "is_error": True, "uuid": "u00001", "id": "toolu_otra", "name": "Otra", "model": HAIKU,
            "message": {"id": "msg_otra", "model": HAIKU, "usage": {"input_tokens": M, "output_tokens": M}}}
    f = w.folder()
    m = f.session().person(0).call(10, "Bash", "t1", {"command": "ls", **fake}, tokens=(M, 0))
    m.result(20, "t1", toolUseResult={"stdout": "", **fake}).reply(30, (0, 0))

    def backwards(value):
        if isinstance(value, dict):
            return {key: backwards(item) for key, item in reversed(value.items())}
        return [backwards(item) for item in value] if isinstance(value, list) else value

    lines = [json.dumps(backwards(json.loads(line)), separators=((",", ":"), (", ", " : "))[n % 2])
             for n, line in enumerate(m.path.read_text().splitlines())]
    m.path.write_text("\n".join(lines) + "\n")
    row = w.row(f, "show", ONE)
    want = {"project": "shop", "rounds": 1, "requests": 2, "cost_usd": 4.0, "working_ms": 30_000, "elapsed_ms": 30_000}
    w.same(want, pick(row, *want))
    w.same({"Bash": {"calls": 1, "failed": 0, "total_ms": 10_000}},
           {tool: pick(found, "calls", "failed", "total_ms") for tool, found in tools_of(row).items()}, "by_tool")


@case("time", "una herramienta que contesta después de otro mensaje", "media", "propio",
      asks("**El tiempo de una herramienta** va de la línea con el `tool_use` a la línea con su `tool_result`."))
def _(w):
    # Se pide en 10, la persona escribe en 25 y el resultado llega en 40: 30 s, y acabó.
    f = w.folder()
    f.session().person(0).call(10, "Bash", "t1").person(25, source="queued").result(40, "t1").reply(50)
    want = {"calls": 1, "unfinished": 0, "total_ms": 30_000, "longest_ms": 30_000}
    w.same(want, pick(tools_of(w.row(f, "show", ONE)).get("Bash", {}), *want))


@case("time", "el aviso que le llega a un agente empieza otro tramo suyo", "media", "propio",
      asks("empiezan con un mensaje para él (lo que escribe la persona, el encargo con que nace un agente, un mensaje de otro "
           "agente o el aviso de que algo ha acabado)"),
      says("Aviso de que un agente o una orden ha acabado | `promptSource` `system` y `origin` `{\"kind\":\"task-notification\"}`"))
def _(w):
    # x1 deja detrás a y2, que trabaja de 15 a 80, y acaba en 20. En 80 le llega el aviso, y sigue hasta 90: de 10 a 20
    # y de 80 a 90 = 20 s en 2 tramos.
    f = w.folder()
    m = f.session().person(0)
    x = behind(m, 10, "x1")
    behind(x, 15, "y2").reply(80)
    x.reply(20).notice(80).reply(90)
    m.reply(12).notice(90).reply(95)
    w.same({"stretches": 2, "working_ms": 20_000}, pick(agents_of(w.row(f, "show", ONE)).get("x1", {}), "stretches", "working_ms"))


@case("time", "un agente que sigue en la vuelta siguiente", "media", "propio",
      asks("empieza con cada mensaje de la persona y llega hasta el siguiente"),
      asks("El de la sesión es el tiempo en que trabaja al menos uno"))
def _(w):
    # a1 trabaja detrás de 10 a 150, y la persona vuelve a escribir en 100. En la primera vuelta, de 0 a 100, siempre
    # trabaja alguien: 100 s. En la segunda, desde 100 y hasta el final, en 155, también: 55 s.
    f = w.folder()
    m = f.session().person(0)
    behind(m, 10, "a1").reply(150)
    m.reply(15).person(100).reply(110).notice(150).reply(155)
    w.same([100_000, 55_000], [r.get("working_ms") for r in rows_of(w.row(f, "show", ONE), "by_round")], "by_round, working_ms")


@case("time", "mensajes de la persona poco corrientes", "leve", "propio",
      says("con `promptSource` `typed`, `queued` o `sdk`. El contenido es un texto, o una lista con textos e imágenes"),
      says("o sin `promptSource` y con un texto que empieza por `<command-name>`"))
def _(w):
    # Lo segundo que escribe es una imagen sola, y lo tercero, un texto que empieza como lo que pone el programa, pero con
    # `promptSource` `typed`. Tres vueltas de 10 s, y dos esperas de 90.
    f = w.folder()
    m = f.session().person(0).reply(10)
    m.person(100, [{"type": "image", "source": {"type": "base64", "media_type": "image/png", "data": "iVBORw0KGgo="}}]).reply(110)
    m.person(200, "<command-name>/model</command-name> ¿qué hace esto?").reply(210)
    w.same({"rounds": 3, "working_ms": 30_000, "waiting_ms": 180_000}, pick(w.row(f, "list"), "rounds", "working_ms", "waiting_ms"))


# ───────────────────────────── cost: el dinero, los días y los filtros ─────────────────────────────

DAY = asks("**El día** es el de la zona horaria del ordenador.")
FILTERS = asks("Con `--project TEXTO`, `--since FECHA`, `--until FECHA` y `--limit N`.")
SAME = asks("Con los mismos filtros que `list`.")
UNKNOWN = asks("De un modelo sin precio no se sabe el coste, y se dice; nunca es cero.")


def days_of(w, folder, *args, **more):
    """Lo que cuesta cada día."""
    return {str(row.get("key"))[:10]: row.get("cost_usd") for row in w.ask(folder, "cost", "--by", "day", "--json", *args, **more).rows()}


@case("cost", "una sesión que pasa de medianoche reparte su dinero", "grave", "propio", DAY,
      asks("`cc-past cost --by day|project|model|agent`** — el dinero y los tokens, sumados."))
def _(w):
    # En Nueva York, desde las 23:50 del día 1: una petición de 4 $ a las 23:55 y otra de 8 $ a las 00:05 del 2.
    f = w.folder()
    f.session(start="2026-12-02T04:50:00").person(0).reply(300, (M, 0)).reply(900, (2 * M, 0))
    w.same({"2026-12-01": 4.0, "2026-12-02": 8.0}, days_of(w, f, tz="America/New_York"))


@case("cost", "el día, en una zona que cambia de hora", "media", "propio", DAY)
def _(w):
    # Madrid pasa de ir dos horas por delante a ir una en la madrugada del 25 de octubre. Las 22:30 UTC del 24 son las
    # 00:30 del 25, y las 22:30 UTC del 25, las 23:30 del mismo 25: 4 + 8 = 12 $ el 25. Con la hora de invierno para las dos,
    # la primera caería en el 24; con la de verano, la segunda en el 26.
    madrid = "Europe/Madrid" if os.path.exists("/usr/share/zoneinfo/Europe/Madrid") else "CET-1CEST,M3.5.0,M10.5.0/3"
    f = w.folder()
    f.session(ONE, start="2026-10-24T22:30:00").person(0).reply(10, (M, 0))
    f.session(TWO, start="2026-10-25T22:30:00").person(0).reply(10, (2 * M, 0))
    w.same({"2026-10-25": 12.0}, days_of(w, f, TZ=madrid))


@case("cost", "pedir unos días no quita lo que se gastó en ellos", "grave", "propio", SAME, FILTERS, DAY)
def _(w):
    # Una sesión abierta tres días: 4 $ el 1 y 8 $ el 3. La tabla por días los da; pedida desde el 2 tiene que seguir dando
    # los del 3 y, hasta el 2, los del 1. Si además sale el otro día no se mira: no dice si el filtro es de sesiones o de días.
    f = w.folder()
    f.session().person(0).reply(10, (M, 0)).person(172_800).reply(172_810, (2 * M, 0))
    w.same({"2026-12-01": 4.0, "2026-12-03": 8.0}, days_of(w, f), "sin filtros")
    w.same({"2026-12-03": 8.0}, days_of(w, f, "--since", "2026-12-02"), "desde el 2")
    w.same({"2026-12-01": 4.0}, days_of(w, f, "--until", "2026-12-02"), "hasta el 2")


@case("cost", "lo que se gastó antes de cualquier mensaje también cuenta", "media", "ae",
      asks("**`requests`** son las peticiones al modelo: cada `message.id` una sola vez"), DAY)
def _(w):
    # De esta sesión falta el principio: hay dos peticiones, de 4 y de 8 $, y ningún mensaje para nadie. Son 12 $ el día
    # 1, también si se pide desde la víspera hasta el día siguiente.
    f = w.folder()
    f.session().reply(10, (M, 0)).reply(20, (2 * M, 0))
    w.same({"2026-12-01": 12.0}, days_of(w, f), "sin filtros")
    w.same({"2026-12-01": 12.0}, days_of(w, f, "--since", "2026-11-30", "--until", "2026-12-02"), "alrededor de ese día")


@case("cost", "--limit cuenta después de los otros filtros", "media", "propio", FILTERS, SAME)
def _(w):
    # La más nueva, de 16 $, es de garden. De shop hay dos, y la más nueva de esas es la del 2, de 8 $.
    f = w.folder()
    for n, (id, project) in enumerate(((ONE, "shop"), (TWO, "shop"), (THREE, "garden"))):
        f.session(id, cwd=f"/home/ana/{project}", start=f"2026-12-0{n + 1}T10:00:00").person(0).reply(10, (M * 2**n, 0))
    args = ("--project", "shop", "--limit", "1", "--json")
    w.same([TWO], [row.get("session") for row in w.ask(f, "list", *args).rows()], "list")
    w.same([8.0], [row.get("cost_usd") for row in w.ask(f, "cost", "--by", "project", *args).rows()], "cost")


@case("cost", "ids poco corrientes", "media", "c",
      asks("**`requests`** son las peticiones al modelo: cada `message.id` una sola vez"),
      asks("**El tiempo de una herramienta** va de la línea con el `tool_use` a la línea con su `tool_result`."))
def _(w):
    # Cinco respuestas de 4 $, y Bash, de 10 a 20, con ids que no son como los de siempre. Son 7 peticiones y 20 $.
    f = w.folder()
    m = f.session().person(0)
    for n, id in enumerate(("gen-17/abc", "resp_YWJj=", "msg 3", "ñandú", "m" * 200)):
        m.reply(n + 1, (M, 0), id=id)
    m.call(10, "Bash", "call/1+a=", tokens=(0, 0), id="gen/1+b=").result(20, "call/1+a=").reply(30, (0, 0), id="{8}")
    row = w.row(f, "show", ONE)
    w.same({"requests": 7, "cost_usd": 20.0}, pick(row, "requests", "cost_usd"))
    want = {"calls": 1, "unfinished": 0, "total_ms": 10_000}
    w.same(want, pick(tools_of(row).get("Bash", {}), *want), "Bash")


@case("cost", "sin precio, tampoco se sabe el de su vuelta ni el de su agente", "media", "propio", UNKNOWN,
      asks("`cost_usd` (número, o `null` si falta el precio de algún modelo)"))
def _(w):
    # La primera vuelta cuesta 4 $. En la segunda, a1 usa un modelo sin precio: no se sabe lo que costó la vuelta, ni a1. Lo del
    # principal, sí: 4 $.
    f = w.folder()
    m = f.session().person(0).reply(10, (M, 0)).person(100)
    m.launch(110, "a1", tokens=(0, 0)).reply(120, (M, 0), model=NOVA)
    m.result(120, "toolu_a1").reply(130, (0, 0))
    row = w.row(f, "show", ONE)
    w.same([4.0, None], [r.get("cost_usd", "no está") for r in rows_of(row, "by_round")], "by_round")
    w.same({"main": 4.0, "a1": None}, {id: agent.get("cost_usd", "no está") for id, agent in agents_of(row).items()}, "by_agent")


@case("cost", "un agente del que no se sabe el tipo no es el principal", "media", "propio",
      asks("Con `--by agent`, `key` es el tipo de agente, y `main` para el principal."),
      says("Puede faltar el fichero, o cualquier campo."))
def _(w):
    # El principal gasta 4 $ y un agente sin `meta.json`, 8 $. `main` son 4 $, y los otros 8 están en otro grupo, se
    # llame como se llame.
    f = w.folder()
    m = f.session().person(0).reply(10, (M, 0))
    m.agent(10, "a1", meta=False).reply(20, (2 * M, 0))
    rows = w.rows(f, "cost", "--by", "agent")
    w.same([4.0, 8.0], sorted(row.get("cost_usd") or 0 for row in rows))
    w.same([4.0], [row.get("cost_usd") for row in rows if row.get("key") == "main"], "main")


@case("cost", "las cuatro maneras de sumar dan lo mismo", "media", "propio",
      asks("lo que está en dos sitios se cuenta una vez al sumar"),
      asks("uno por grupo: `by`, `key`, `sessions`, `requests`, `tokens`, `cost_usd`, `cost_known_usd`, `no_price`"))
def _(w):
    # En shop, el principal: 1 000 000 de entrada = 4 $. Dos agentes Explore, con haiku: 500 000 de entrada = 0,5 $ y
    #   100 000 de salida = 0,5 $. Y uno de otro tipo que lee 5 000 000 000 de la caché = 1000 $.
    # Retomada en garden dos días después: lo copiado, que no cuenta, 2 000 000 de entrada = 8 $, y 300 000 con un modelo sin
    #   precio.
    # Otra en shop: 1 000 000 en la caché de 5 min y otro en la de 1 h = 5 + 8 = 13 $, y 200 peticiones de 100 de entrada, a
    #   0,0004 $ cada una = 0,08 $.
    # Peticiones: 1 + 2 + 1 + 2 + 1 + 200 = 207. Entrada: 1 000 000 + 500 000 + 2 000 000 + 300 000 + 20 000 = 3 820 000. Lo que
    #   se sabe: 4 + 1 + 1000 + 8 + 13 + 0,08 = 1026,08 $.
    f = w.folder()
    m = f.session(ONE).person(0).reply(10, (M, 0))
    m.agent(10, "a1", kind="Explore").reply(20, (500_000, 0), model=HAIKU)
    m.agent(10, "b2", kind="Explore").reply(20, (0, 100_000), model=HAIKU)
    m.agent(10, "c3").reply(20, (0, 0, 5_000_000_000))
    new = f.session(TWO, cwd="/home/ana/garden").raw(m.path.read_text().replace(ONE, TWO))
    new.person(172_800).reply(172_810, (2 * M, 0)).reply(172_820, (300_000, 0), model=NOVA)
    s = f.session(THREE, start="2026-12-02T10:00:00").person(0).reply(1, (0, 0, 0, M, M))
    for n in range(200):
        s.reply(2 + n, (100, 0))
    tokens = dict(zip(KINDS, (3_820_000, 100_000, 5_000_000_000, M, M)))
    for kind in ("day", "project", "model", "agent"):
        rows = w.rows(f, "cost", "--by", kind)
        w.same({"requests": 207, "no_price": [NOVA], **tokens},
               {"requests": sum(row.get("requests", 0) for row in rows),
                "no_price": sorted({name for row in rows for name in row.get("no_price") or []}),
                **{name: sum((row.get("tokens") or {}).get(name, 0) for row in rows) for name in KINDS}}, kind)
        known = sum(row.get("cost_known_usd") or 0 for row in rows)
        w.need(abs(known - 1026.08) < 0.03, f"{kind}, se saben 1026.08 $", f"{kind}: {known} $")
    explore = by(rows, "key").get("Explore", {})
    w.same({"requests": 2, "sessions": 1, "cost_usd": 1.0}, pick(explore, "requests", "sessions", "cost_usd"), "Explore")


@case("cost", "los precios, sin decimales", "media", "propio",
      asks("**El coste** sale de una tabla de precios en TOML, en dólares por millón de tokens"))
def _(w):
    # 1 000 000 de cada clase, a 4, 20, 1, 5 y 8 $: 38 $. En TOML, `4` es un entero y `4.0` no, y son el mismo precio.
    prices = f"[{OPUS}]\ninput = 4\noutput = 20\ncache_read = 1\ncache_write_5m = 5\ncache_write_1h = 8\n"
    f = w.folder()
    f.session().person(0).reply(10, (M, M, M, M, M))
    w.same({"cost_usd": 38.0}, pick(w.row(f, "list", prices=prices), "cost_usd"))


@case("cost", "si a un modelo le falta un precio de los cinco", "media", "propio", UNKNOWN,
      KNOWS)
def _(w):
    # La tabla no dice lo que cuesta la caché de una hora, y la sesión escribe 1 000 000 en ella, además de otro de entrada, a 4 $.
    # Decir 4 $ sería dar por bueno que lo otro no cuesta nada. Vale que no se sepa, y vale no aceptar la tabla.
    prices = "\n".join(line for line in PRICES.splitlines() if "1h" not in line)
    f = w.folder()
    f.session().person(0).reply(10, (M, 0, 0, 0, M))
    run = w.ask(f, "list", "--json", prices=prices)
    if run.rows():
        w.same([None], [row.get("cost_usd", "no está") for row in run.rows()], "cost_usd")
    else:
        w.same({"código": 2, "salida": "vacía", "errores": "algo"}, refused(run))


@case("cost", "lo que falta en `usage`, o viene a null", "leve", "propio",
      says("si no están, todo es de 5 minutos"), says("Puede faltar el fichero, o cualquier campo."))
def _(w):
    # Una petición dice solo la entrada y la salida: 1 000 000 = 4 $. Otra dice que escribió 1 000 000 en la caché, y a null
    # de cuánto tiempo: de 5 minutos = 5 $. Y un agente, con el tipo y lo demás a null.
    f = w.folder()
    m = f.session().person(0).reply(10, usage={"input_tokens": M, "output_tokens": 0})
    m.reply(20, usage={"input_tokens": 0, "output_tokens": 0, "cache_read_input_tokens": None,
                       "cache_creation_input_tokens": M, "cache_creation": None})
    a = m.agent(20, "a1").reply(30, (0, 0))
    a.path.with_suffix(".meta.json").write_text(
        '{"agentType":"Explore","description":null,"toolUseId":null,"parentAgentId":null,"model":null,"effort":null}')
    m.reply(40, (0, 0))
    row = w.row(f, "show", ONE)
    w.same({"requests": 4, "cost_usd": 9.0, "tokens.cache_write_5m": M}, pick(row, "requests", "cost_usd", "tokens.cache_write_5m"))
    w.same({"type": "Explore", "name": None}, pick(agents_of(row).get("a1", {}), "type", "name"), "a1")


# ───────────────────────────── copies: lo que está en dos sitios ─────────────────────────────

ONCE = asks("Una sesión retomada copia líneas de otra: lo que está en dos sitios se cuenta una vez al sumar.")
COPIED = says("Al retomar una sesión en otra nueva, el fichero nuevo empieza con una copia de las líneas del viejo: mismos `uuid`, "
              "`message.id` y `timestamp`, y otro `sessionId`.")


@case("copies", "copiada a la mitad de una respuesta", "media", "propio", ONCE,
      asks("cada `message.id` una sola vez, aunque ocupe varias líneas o esté en varios ficheros"),
      says("si alguna vez difieren, vale el de la última"))
def _(w):
    # `msg_a` ocupa tres líneas, con 10, 200 y 100 000 de salida, y la copia se hizo después de la segunda. Vale la última,
    # que está en la vieja: con los 50 000 de la nueva, 150 000 de salida = 3 $. Y da igual cuál se lea antes.
    for name, old, new in (("se lee antes la copia", TWO, ONE), ("se lee antes la vieja", ONE, TWO)):
        f = w.folder()
        m = f.session(old).person(0).reply(1, (0, 10), id="msg_a").reply(2, (0, 200), id="msg_a")
        f.session(new).raw(m.path.read_text().replace(old, new)).person(600).reply(610, (0, 50_000), id="msg_b")
        m.reply(3, (0, 100_000), id="msg_a")
        w.same(dict(zip(SUMS, (2, 0, 150_000, 3.0))), pick(w.row(f, "cost", "--by", "model"), *SUMS), name)


def moved(w):
    """Una sesión de shop, de 4 $, y otra que la retoma en garden y gasta 8 $ más. La nueva se lee antes que la vieja."""
    f = w.folder()
    old = f.session(TWO, cwd="/home/ana/shop").person(0).reply(10, (M, 0))
    new = f.session(ONE, cwd="/home/ana/garden").raw(old.path.read_text().replace(TWO, ONE))
    new.person(600).reply(610, (2 * M, 0))
    return f


@case("copies", "lo copiado es del proyecto donde se hizo", "media", "d", ONCE, COPIED,
      says("el proyecto sale del campo `cwd` de las líneas"))
def _(w):
    # Los 4 $ son de shop, que es lo que dice su línea en los dos ficheros, y los 8 $, de garden. Después, lo mismo con un
    # agente que la de shop dejó detrás, que gasta 12 $ más y acaba cuando la de garden ya ha acabado: 16 y 8.
    def found(f):
        return {str(row.get("key")): row.get("cost_usd") for row in w.rows(f, "cost", "--by", "project")}

    w.same({"shop": 4.0, "garden": 8.0}, found(moved(w)), "una detrás de otra")
    f = w.folder()
    old = f.session(TWO, cwd="/home/ana/shop").person(0)
    behind(old, 5, "a1", tokens=(0, 0)).reply(5000, (3 * M, 0))
    old.reply(10, (M, 0))
    f.session(ONE, cwd="/home/ana/garden").raw(old.path.read_text().replace(TWO, ONE)).person(600).reply(610, (2 * M, 0))
    w.same({"shop": 16.0, "garden": 8.0}, found(f), "con un agente que sigue")


@case("copies", "lo copiado cuenta aunque la otra se quede fuera", "media", "de", ONCE, SAME)
def _(w):
    # La vieja son 4 $, y la que la retoma, al día siguiente, los copia y gasta 8 más. Con `--limit 1` solo entra una, la que sea
    # la más nueva, y lo que tiene está ahí en un solo sitio: cost no puede decir de ella otra cosa que list.
    f = w.folder()
    old = f.session(TWO).person(0).reply(10, (M, 0))
    f.session(ONE).raw(old.path.read_text().replace(TWO, ONE)).person(86_400).reply(86_410, (2 * M, 0))
    money = w.row(f, "list", "--limit", "1").get("cost_usd")
    w.need(isinstance(money, (int, float)), "un coste en list", money)
    w.same([float(money)], [row.get("cost_usd") for row in w.rows(f, "cost", "--by", "project", "--limit", "1")], "lo que dice list")


@case("copies", "retomada en otro proyecto, es del nuevo", "media", "ad",
      asks("`project` (la última carpeta de donde se trabajó)"), COPIED)
def _(w):
    # Las primeras líneas de la nueva, copiadas, dicen shop; las suyas, garden.
    found = {id: row.get("project") for id, row in by(w.rows(moved(w), "list"), "session").items()}
    w.same({ONE: "garden", TWO: "shop"}, found)


def copying(parent, t, id, **more):
    """Lanza un agente cuyo fichero empieza con una copia de lo que lleva dicho quien lo lanza."""
    before = [json.loads(line) for line in parent.path.read_text().splitlines()]
    child = parent.launch(t, id, **more)
    lines = [json.dumps({**line, "isSidechain": True, "agentId": id}) for line in before]
    child.path.write_text("\n".join(lines) + "\n" + child.path.read_text())
    return child


@case("copies", "las herramientas copiadas en el fichero de un agente", "media", "ae",
      asks("lo que está en dos sitios se cuenta una vez al sumar"))
def _(w):
    # El principal usa Bash de 10 a 30 y lanza a a1, cuyo fichero empieza con una copia de eso; a1 la usa de 45 a 50. Son
    # 2 usos, 20 + 5 = 25 s y 20 el que más; contando la copia, 3 y 45.
    f = w.folder()
    m = f.session().person(0).call(10, "Bash", "t1").result(30, "t1")
    copying(m, 40, "a1").call(45, "Bash", "t2").result(50, "t2").reply(60)
    m.result(60, "toolu_a1").reply(70)
    want = {"calls": 2, "total_ms": 25_000, "longest_ms": 20_000}
    w.same(want, pick(tools_of(w.row(f, "show", ONE)).get("Bash", {}), *want))


@case("copies", "una herramienta copiada antes de que conteste", "leve", "b",
      asks("lo que está en dos sitios se cuenta una vez al sumar"), asks("La que no tiene resultado no acabó"))
def _(w):
    # x1 pide un Bash en 20 y, sin esperar, lanza a a0, cuyo fichero empieza con una copia de lo dicho hasta ahí. Bash contesta en
    # 40, y eso solo está en el de x1: es 1 uso, acabó y tardó 20 s, se lea antes el fichero que se lea.
    f = w.folder()
    m = f.session().person(0)
    x = m.launch(10, "x1").call(20, "Bash", "t1")
    copying(x, 21, "a0").reply(60)
    x.result(40, "t1").result(60, "toolu_a0").reply(65)
    m.result(65, "toolu_x1").reply(70)
    want = {"calls": 1, "unfinished": 0, "total_ms": 20_000}
    w.same(want, pick(tools_of(w.row(f, "show", ONE)).get("Bash", {}), *want))


@case("copies", "lo copiado en el fichero de un agente lo gastó quien lo lanzó", "media", "propio",
      asks("cada `message.id` una sola vez, aunque ocupe varias líneas o esté en varios ficheros"), asks("sus tokens y su coste"))
def _(w):
    # El principal gasta 4 $ y lanza a a1, cuyo fichero empieza con una copia de eso; a1 gasta 8 $.
    f = w.folder()
    m = f.session().person(0).reply(10, (M, 0))
    copying(m, 20, "a1", kind="Explore", tokens=(0, 0)).reply(30, (2 * M, 0))
    m.result(30, "toolu_a1").reply(40, (0, 0))
    found = {id: pick(agent, "requests", "cost_usd") for id, agent in agents_of(w.row(f, "show", ONE)).items()}
    w.same({"main": {"requests": 3, "cost_usd": 4.0}, "a1": {"requests": 1, "cost_usd": 8.0}}, found, "by_agent")
    w.same({"main": 4.0, "Explore": 8.0}, {row.get("key"): row.get("cost_usd") for row in w.rows(f, "cost", "--by", "agent")}, "cost")


# ───────────────────────────── files: ficheros raros ─────────────────────────────

BROKEN = asks("Una línea rota se cuenta y se sigue.")
CANNOT = asks("Un fichero que no se puede leer se dice y se sigue con los demás.")


@case("files", "medio emoji no rompe una línea", "media", "ae", says("Cada línea es un objeto JSON con `type`."), BROKEN)
def _(w):
    # Un texto cortado por la mitad de un emoji deja `\ud83d` suelto, que es JSON válido. Está en lo que escribe la
    # persona, en una respuesta y en la descripción de un agente: una vuelta de 0 a 30, 4 peticiones y ninguna línea rota.
    f = w.folder()
    m = f.session().person(0, "Mira @@").reply(10, block={"type": "text", "text": "Mirado @@"})
    a = m.launch(10, "a1", name="Alfa @@").reply(20)
    m.result(20, "toolu_a1").reply(30)
    for path in (m.path, a.path.with_suffix(".meta.json")):
        path.write_text(path.read_text().replace("@@", "\\ud83d"))
    row = w.row(f, "show", ONE)
    want = {"rounds": 1, "requests": 4, "working_ms": 30_000, "broken_lines": 0}
    w.same(want, pick(row, *want))
    w.need("Alfa" in str(agents_of(row).get("a1", {}).get("name")), "el agente se llama Alfa", agents_of(row).get("a1"))


@case("files", "las líneas rotas de un agente también se cuentan", "media", "propio", BROKEN,
      asks("La última, si está a medias porque se está escribiendo, no es una línea rota."))
def _(w):
    # En el fichero de a1 hay una línea rota y la última está a medias: 1 rota, y sus dos peticiones cuentan.
    f = w.folder()
    m = f.session().person(0)
    m.launch(10, "a1").reply(20).raw("rota\n").reply(30).raw('{"type":"assistant","uuid":"u9","timest')
    m.result(30, "toolu_a1").reply(40)
    w.same({"broken_lines": 1, "requests": 4}, pick(w.row(f, "list"), "broken_lines", "requests"))


@case("files", "un JSON con muchos pisos no es una línea rota", "leve", "propio", BROKEN,
      says("Cada línea es un objeto JSON con `type`."))
def _(w):
    # Lo que se le da a una herramienta tiene 150 listas, una dentro de otra, y es JSON como otro cualquiera: 2 peticiones y 4 $.
    deep = []
    for _floor in range(150):
        deep = [deep]
    f = w.folder()
    f.session().person(0).call(10, "Bash", "t1", {"command": "ls", "x": deep}, tokens=(M, 0)).result(20, "t1").reply(30, (0, 0))
    want = {"requests": 2, "cost_usd": 4.0, "broken_lines": 0}
    w.same(want, pick(w.row(f, "list"), *want))


@case("files", "la última línea, cortada por cualquier sitio", "leve", "e",
      asks("La última, si está a medias porque se está escribiendo, no es una línea rota."), asks("cada `message.id` una sola vez"))
def _(w):
    # La misma sesión tantas veces como letras tiene su última línea, cada vez con una más. A medias no es una línea rota, se
    # corte en un número, en medio de una letra o en un escape; y entera, aunque le falte el salto, es una petición más.
    last = ('{"type":"assistant","uuid":"u9","timestamp":"2026-12-01T10:00:20.000Z","cwd":"/home/ana/shop","x":[-1.5e-3,true,null,'
            '"ñ \\u00e9 \\"😀"],"message":{"id":"msg_9","model":"claude-opus-5-6","content":[{"type":"text","text":"Hecho."}],'
            '"usage":{"input_tokens":10,"output_tokens":20}}}').encode()
    f = w.folder()
    ids = [uid(f"{n:04x}") for n in range(1, len(last) + 1)]
    for n, id in enumerate(ids, 1):
        f.session(id).person(0).reply(10).raw(last[:n])
    rows = by(w.rows(f, "list"), "session")
    w.same(len(ids), len(rows), "sesiones")
    w.same([], [last[:n][-9:].decode("utf-8", "replace") for n, id in enumerate(ids, 1) if rows[id].get("broken_lines")],
           "rotas, las que acaban en")
    w.same([1, 2], [rows[id].get("requests") for id in ids[-2:]], "peticiones, a medias y entera")


def telling(w, folder, *order, **more):
    """Lo que dice una orden, para leer y con --json."""
    return [w.ask(folder, *order, *options, **more) for options in ((), ("--json",))]


def noted(after, before):
    """Si dice algo más que antes: por los errores, o en la respuesta."""
    return any((a.err.strip() and a.err != b.err) or a.out != b.out for a, b in zip(after, before))


@case("files", "una carpeta que no se puede leer", "media", "propio", CANNOT,
      lab("the system does not allow something without root, that is one line and not a crash, and the rest goes on"))
def _(w):
    # Primero, la carpeta de un proyecto entero; después, la de los agentes de una sesión. Las dos veces se dice, y la
    # sesión que sí se puede leer sigue ahí.
    f = w.folder()
    m = f.session(TWO).person(0).reply(10)
    before = telling(w, f, "list")
    f.session(ONE, cwd="/home/ana/garden").person(0).reply(10)
    unreadable(f.root / "-home-ana-garden")
    after = telling(w, f, "list")
    w.need(TWO in after[1].out, "la otra sesión, en list", after[1])
    w.need(noted(after, before), "que diga lo del proyecto", "lo mismo que si no estuviera")
    (f.root / "-home-ana-garden").chmod(0o700)
    before = telling(w, f, "show", TWO)
    unreadable(m.agent(5, "a1").reply(8).path.parent)
    after = telling(w, f, "show", TWO)
    w.need(TWO in after[1].out, "la sesión, en show", after[1])
    w.need(noted(after, before), "que diga lo de los agentes", "lo mismo que si no estuvieran")


@case("files", "un agente que no se puede leer se dice en todas las órdenes", "media", "propio", CANNOT, KNOWS)
def _(w):
    # A la suma le falta lo de ese agente, y quien la lee tiene que saberlo, la pida como la pida. Se compara con lo que
    # sale cuando ese agente no está.
    f = w.folder()
    f.session(TWO).person(0).reply(10)
    m = f.session(ONE).person(0).reply(20)
    orders = (("cost", "--by", "model"), ("show", ONE), ("compare", ONE, TWO))

    def everything():
        page, run, _out = page_of(w, f)
        return {**{order[0]: said(w.ask(f, *order)) for order in orders}, "page": page.source + said(run)}

    before = everything()
    unreadable(m.agent(5, "a1").reply(10).path)
    after = everything()
    w.same([], [name for name in before if after[name] == before[name]], "se lo callan")


def silent(w, folder, change, *orders):
    """Las órdenes que, para leer y con --json, contestan lo mismo antes y después de un cambio en la carpeta."""
    before = [telling(w, folder, *order) for order in orders]
    w.need(all(run.out.strip() and not crashed(run.code, run.err) for runs in before for run in runs), "que contesten", before)
    change()
    return [order[0] for order, runs in zip(orders, before) if not noted(telling(w, folder, *order), runs)]


@case("files", "con unos días, lo que no se puede leer también se dice", "media", "d", CANNOT, KNOWS)
def _(w):
    # La de shop es del día 1 y tiene un agente que no se puede leer: nadie sabe de qué días es lo suyo. Desde el 2 sale la de
    # garden, del 3, y hay que decir que puede faltar algo. Se compara con lo que sale cuando ese agente no está.
    f = w.folder()
    m = f.session(ONE).person(0).reply(10)
    f.session(TWO, cwd="/home/ana/garden", start="2026-12-03T10:00:00").person(0).reply(10)
    since = ("--since", "2026-12-02")
    w.same([], silent(w, f, lambda: unreadable(m.agent(5, "a1").reply(10).path), ("list", *since), ("cost", "--by", "day", *since)),
           "se lo callan")


@case("files", "un fichero con todas las líneas rotas se dice", "media", "d", BROKEN, KNOWS)
def _(w):
    # De una sesión no se entiende ninguna línea, y no se sabe ni de cuándo es. Puede salir o no, pero no callarse.
    f = w.folder()
    f.session(TWO).person(0).reply(10)
    w.same([], silent(w, f, lambda: f.session(ONE).raw("rota\n" * 5), ("list",), ("cost", "--by", "day")), "se lo callan")


@case("files", "de una sesión solo quedan los agentes", "media", "cde", KNOWS,
      asks("un fichero por sesión y, al lado, uno por cada subagente"))
def _(w):
    # El fichero de una sesión ya no está, y queda el de su agente, que gastó 8 $. Vale contarlos y vale decir que no se
    # cuentan. Callárselo, no.
    f = w.folder()
    f.session(TWO).person(0).reply(10)

    def leave():
        m = f.session(ONE).person(0).reply(10)
        m.agent(5, "a1").reply(10, (2 * M, 0))
        m.path.unlink()

    w.same([], silent(w, f, leave, ("list",), ("cost", "--by", "day")), "se lo callan")


@case("files", "page no escribe dentro de la carpeta de Claude Code", "media", "propio",
      asks("Solo lee. No cambia, ni crea, ni borra nada en la carpeta de Claude Code."))
def _(w):
    # Se le pide la página fuera, que la hace; y luego dentro, de cuatro maneras: con la ruta entera, desde dentro con una
    # relativa, encima de la propia sesión y por un enlace. Ahí no puede cambiar nada, conteste lo que conteste.
    f = w.folder()
    f.session().person(0).reply(10)
    inside, link = f.root / "-home-ana-shop", w.place("out") / "link"
    link.symlink_to(f.root)
    page_of(w, f)
    before = photo(f.home / ".claude")
    for name, out, cwd in (("la ruta entera", inside / "p.html", None), ("desde dentro", "p.html", inside),
                           ("encima de la sesión", inside / f"{ONE}.jsonl", None), ("por un enlace", link / "p.html", None)):
        w.ask(f, "page", ONE, "--out", out, cwd=cwd)
        after = photo(f.home / ".claude")
        w.same([], sorted(path for path in {*before, *after} if before.get(path) != after.get(path)), f"{name}, cambia")


OTHER = '{"display":"Hola","timestamp":1796119200000,"project":"/home/ana/shop"}\n'  # un `.jsonl` que no es de una sesión


@case("files", "sin la carpeta de Claude Code", "leve", "ace", asks("un fichero por sesión"),
      asks("de dónde se leen; si no se dice, la de Claude Code de este ordenador"), KNOWS)
def _(w):
    # En uno de estos ordenadores no se ha usado nunca Claude Code; en el otro está `.claude`, con otras cosas y sin ninguna
    # sesión. Que acabe con 0, porque no hay ninguna, o con 2, porque no está la carpeta, valen los dos. Que no diga nada, no; ni
    # que salga una sesión que no lo es.
    for name in ("sin nada", "con otras cosas"):
        home = w.place("home")
        if name == "con otras cosas":
            (home / ".claude").mkdir()
            (home / ".claude" / "history.jsonl").write_text(OTHER)
        text, data = w.run("list", home=home), w.run("list", "--json", home=home)
        for run in (text, data):
            w.need(run.code in (0, 2) and not crashed(run.code, run.err), f"{name}, 0 o 2", run)
        w.need(said(text).strip(), f"{name}, que lo diga", "nada")
        w.same("vacía", short(data.out, 60) or "vacía", f"{name}, la respuesta con --json")


@case("files", "--from, con la carpeta de encima", "leve", "bc", asks("Todos entienden `--from CARPETA` (de dónde se leen"), KNOWS)
def _(w):
    # En vez de `projects` se da la de encima, `.claude`, donde hay otras cosas. Puede encontrar la sesión o decir que ahí no hay
    # ninguna, pero ni quedarse callado ni tomar por una sesión lo que no lo es.
    f = w.folder()
    f.session().person(0).reply(10)
    (f.home / ".claude" / "history.jsonl").write_text(OTHER)
    text, data = (w.run("list", "--from", f.home / ".claude", *options) for options in ((), ("--json",)))
    w.need(said(text).strip() and not crashed(text.code, text.err), "que conteste", text)
    w.same([], [row.get("session") for row in data.rows() if row.get("session") != ONE], "no son sesiones")


# ───────────────────────────── private: lo que no puede salir ─────────────────────────────


@case("private", "una sesión en el sitio de los precios", "grave", "propio", NEVER)
def _(w):
    # Quien se equivoca y da una sesión en `--prices` recibe un error. Los que dicen qué línea no se entiende la enseñan
    # entera, y ahí está lo que se dijo.
    f, words = w.folder(), Words()
    m = talk(f, ONE, words)
    wrong = w.place("out") / "wrong.toml"
    wrong.write_text(m.path.read_text())
    leaks = []
    for order in (("list",), ("show", ONE), ("cost", "--by", "model"), ("page", ONE, "--out", w.place("out") / "p.html")):
        run = w.run(*order, "--from", f.root, "--prices", wrong)
        w.need(said(run).strip() and not crashed(run.code, run.err), f"{order[0]}, que lo diga", run)
        leaks += [f"{order[0]}: {place}" for place in words.leaked(said(run))]
    w.same([], leaks, "sale")


@case("private", "lo que se dijo, dentro del nombre de una herramienta", "grave", "ce", NEVER, says("Es un formato sin documentar"))
def _(w):
    # El modelo escribe mal una llamada, y el nombre de la herramienta se lleva el encargo y una ruta. No sale en ningún sitio, y
    # el uso cuenta igual, se le llame como se le llame: con el de Bash, son 2.
    f, words = w.folder(), Words()
    name = f'Task" prompt="{words("el encargo")} en /home/ana/{words("una ruta")}/a.rs" subagent_type="Explore'
    f.session().person(0).call(1, name, "t1").result(9, "t1").call(10, "Bash", "t2").result(15, "t2").reply(20)
    for options in (("--json",), ()):
        search(w, f, words, *options, page=not options, sessions=(ONE,))
    w.same(2, sum(row.get("calls", 0) for row in rows_of(w.row(f, "show", ONE), "by_tool")), "usos")


@case("private", "una ruta en una opción mal escrita", "leve", "bd",
      asks("ni rutas, ni en la pantalla, ni en el JSON, ni en la página, ni en un error"),
      lab("2 if it could not (wrong arguments, a file that is not there)"))
def _(w):
    # A quien escribe se le olvida el espacio, o se inventa una opción, y dentro va una ruta. Acaba con 2 y lo dice, sin repetirla.
    f, words = w.folder(), Words()
    f.session().person(0).reply(10)
    path, leaks = f"/home/ana/{words('la carpeta')}/{words('el fichero')}.html", []
    for order in (("page", ONE, "--out" + path), ("show", "--zzz" + path, ONE), ("list", f"--{path}=1")):
        run = w.ask(f, *order)
        w.same({"código": 2, "errores": "algo"}, refused(run), order[0])
        leaks += [f"{order[0]}: {place}" for place in words.leaked(said(run))]
    w.same([], leaks, "sale")


@case("private", "--no-names, también en lo que se dice al fallar", "media", "propio",
      asks("ni en un error. Sí salen el nombre del proyecto y la descripción de cada agente; con `--no-names`, tampoco"))
def _(w):
    # Dos sesiones que empiezan igual, de dos proyectos y con un agente cada una. Se pide una con el principio de las dos y una
    # que no está, y todo otra vez con dos ficheros sin permiso. En nada de lo que contesta hay un nombre.
    f, words, first, second = w.folder(), Words(), uid("5f3c1"), uid("5f3c2")
    files, leaks, told = [], [], ""
    for id in (first, second):
        m = f.session(id, cwd=f"/home/ana/{words('un proyecto')}").person(0).reply(10)
        files += [m.path, m.launch(20, "a1", name=words("la descripción de un agente")).reply(30).path]
    w.same(2, len(w.rows(f, "list", "--no-names")), "sesiones")
    out = w.place("out") / "p.html"
    for closed in ((), (files[1], files[2])):
        if closed:
            unreadable(*closed)
        for order in (("show", "5f3c"), ("compare", "5f3c", first), ("page", "5f3c", "--out", out), ("show", "ffff"),
                      ("show", first), ("list",), ("cost", "--by", "project")):
            run = w.ask(f, *order, "--no-names")
            told += said(run)
            leaks += [f"{order[0]}{', sin permiso' if closed else ''}: {place}" for place in words.leaked(said(run))]
    w.need(told.strip(), "que conteste", "nada")
    w.same([], list(dict.fromkeys(leaks)), "sale")


@case("private", "--no-names con --project, y un número para cada proyecto", "media", "propio",
      asks("Sí salen el nombre del proyecto y la descripción de cada agente; con `--no-names`, tampoco: cada uno se llama "
           "entonces con un número"), FILTERS)
def _(w):
    # Dos sesiones de shop y una de garden. Se busca por el nombre de verdad, que es el que sabe quien pregunta, y no sale;
    # y las dos de shop, que es un proyecto, llevan el mismo número.
    f = w.folder()
    for id, project in ((ONE, "shop"), (TWO, "garden"), (THREE, "shop")):
        f.session(id, cwd=f"/home/ana/{project}").person(0).reply(10)
    run = w.ask(f, "list", "--no-names", "--project", "garden", "--json")
    w.same([TWO], [row.get("session") for row in run.rows()], "--project garden")
    w.need("garden" not in said(run), "sin decir garden", "sale garden")
    found = {id: row.get("project") for id, row in by(w.rows(f, "list", "--no-names"), "session").items()}
    w.need(found.get(ONE) == found.get(THREE) != found.get(TWO), "el mismo número las dos de shop", found)


# ───────────────────────────── text: lo que se lee en la terminal ─────────────────────────────


@case("text", "lo que no se sabe no se dice como un cero", "grave", "propio", UNKNOWN,
      KNOWS)
def _(w):
    # Las mismas sesiones con tres tablas: una en la que ese modelo es gratis, otra en la que no está y ninguna. Con la
    # primera cuestan 0 $; con las otras no se sabe, y si se lee lo mismo es que se ha dicho un cero.
    free = f"[{NOVA}]\n" + "".join(f"{kind} = 0.0\n" for kind in KINDS)
    f = w.folder()
    for id in (ONE, TWO):
        f.session(id).person(0).reply(10, (M, 0), model=NOVA)
    orders = (("list",), ("show", ONE), ("cost", "--by", "day"), ("compare", ONE, TWO))

    def everything(prices):
        page, run, _out = page_of(w, f, prices=prices)
        return {**{order[0]: said(w.ask(f, *order, prices=prices)) for order in orders}, "page": page.source + said(run)}

    zero = everything(free)
    w.need(all(text.strip() for text in zero.values()), "que contesten", zero)
    for name, prices in (("sin ese modelo", PRICES), ("sin tabla", None)):
        w.same([], [order for order, text in everything(prices).items() if text == zero[order]], f"{name}, lo dan por gratis")


@case("text", "list dice cuánto duró, cuánto trabajó y cuánto te esperó", "media", "propio",
      asks("de qué proyecto, cuándo, cuánto duró, cuánto de eso trabajó Claude y cuánto me esperó a mí, cuántos agentes hubo "
           "y cuánto costó"))
def _(w):
    # De 0 a 11 y de 45 a 57: duró 57 s, trabajó 11 + 12 = 23 y esperó 34.
    f = w.folder()
    f.session().person(0).reply(11).person(45).reply(57)
    out = w.ask(f, "list").out
    w.same([], [f"{name}: {seconds} s" for name, seconds in (("duró", 57), ("trabajó", 23), ("esperó", 34)) if not has(seconds, out)],
           "falta")


@case("text", "show dice qué herramienta tardó y a quién se esperó", "media", "propio",
      asks("qué herramientas se llevaron el tiempo, cuántos agentes trabajaron a la vez y a quién estuvo esperando el final"))
def _(w):
    # Grep tarda 37 s. Después el principal espera a Alfa, de 40 a 50, y a Beta, de 40 a 69: el rato es de Beta. Cada agente
    # tiene su línea; Beta, además, sale donde se diga a quién se esperó, por su nombre o por su id.
    f = w.folder()
    m = f.session().person(0).call(1, "Grep", "t1").result(38, "t1")
    a, b = m.launch(40, "a1", name="Alfa"), m.launch(40, "b2", name="Beta")
    a.reply(50)
    m.result(50, "toolu_a1")
    b.reply(69)
    m.result(69, "toolu_b2").reply(71)
    out = w.ask(f, "show", ONE).out
    w.need("Grep" in out and has(37, out), "Grep, 37 s", "no está")
    lines = [line for line in out.splitlines() if re.search(BETA, line)]
    w.need(len(lines) > 1, "Beta, en su línea y como a quien se esperó", f"{len(lines)} líneas con Beta")


@case("text", "compare dice la diferencia", "media", "propio",
      asks("`cc-past compare SESIÓN SESIÓN`** — dos sesiones, una al lado de la otra, y la diferencia."))
def _(w):
    # a dura 57 s y cuesta 12,5 $ (1 000 000 de entrada y 425 000 de salida); b, 20 s y 4 $. La diferencia, 37 s y 8,5 $.
    f = w.folder()
    f.session(ONE).person(0).reply(57, (M, 425_000))
    f.session(TWO).person(0).reply(20, (M, 0))
    out = w.ask(f, "compare", ONE, TWO).out
    w.need(re.search(r"(?<![\d.,])8[.,]5", out), "8.5 $ de diferencia", "no está")
    w.need(has(37, out), "37 s de diferencia", "no está")


@case("text", "con más de veinte sesiones, no falta ninguna sin decirlo", "media", "cd",
      asks("mis sesiones, de la más nueva a la más vieja"), asks("**`list`**, uno por sesión"), KNOWS)
def _(w):
    # Son 25, y nadie ha puesto un límite. Con --json salen todas. Para leer, o están todas o se dice cuántas hay o cuántas faltan.
    f = w.folder()
    ids = [uid(f"ab{n:02d}") for n in range(25)]
    for n, id in enumerate(ids):
        f.session(id, start=f"2026-12-01T10:{2 * n:02d}:00").person(0).reply(8)
    w.same(25, len(w.rows(f, "list")), "con --json")
    run = w.ask(f, "list")
    seen = sum(bool(re.search(rf"\b{id[:4]}", run.out)) for id in ids)
    count = re.search(rf"(?<![\d.,:-])(?:25|{25 - seen})(?![\d.,:-]*\d)", said(run))
    w.need(seen == 25 or count, "todas, o cuántas faltan", f"{seen}, y nada más")


ZERO = re.compile(r"(?<![\d.,:])0(?:\.0+)? ?(?:ms|s|sec|m|min)\b|(?<![\d:])0?0:00(?::00)?(?![\d:])")  # `0 ms`, `0.0 s`, `0:00`


@case("text", "una sesión de la que no se sabe cuánto duró", "media", "ae", KNOWS, lab("It is never a zero."))
def _(w):
    # De la primera falta el principio: hay dos peticiones, con diez minutos entre ellas, y ningún mensaje, así que no hay ningún
    # tramo. Si dice que duró 0 s y no avisa de nada, se lo cree cualquiera. Otra igual, con su mensaje, sirve para ver si ese
    # aviso sale siempre. La tercera dura de verdad 0 ms: al dividir entre eso, ninguna de las dos da números que no lo son.
    lost, whole, instant = w.folder(), w.folder(), w.folder()
    lost.session().reply(10).reply(610)
    whole.session().person(10).reply(10).reply(610)
    instant.session().person(0).reply(0)
    run = w.ask(lost, "list")
    w.need(run.out.strip() and not crashed(run.code, run.err), "que conteste", run)
    w.need(not ZERO.search(run.out) or run.err != w.ask(whole, "list").err, "que no diga que duró cero, o que avise", short(run.out, 160))
    for name, f in (("sin principio", lost), ("de 0 ms", instant)):
        page, run, _out = page_of(w, f)
        texts = [re.sub(r"(?s)<script.*?</script>", "", page.source), said(run)]
        for order in (("show", ONE), ("compare", ONE, ONE), ("cost", "--by", "agent")):
            for run in telling(w, f, *order):
                w.need(said(run).strip() and not crashed(run.code, run.err), f"{name}, {order[0]}, que conteste", run)
                texts.append(said(run))
        w.same([], re.findall(r"\bNaN\b|\bInfinity\b|\binf\b|\bundefined\b", "\n".join(texts)), f"{name}, no son números")


@case("text", "una descripción corriente sale como es", "leve", "cd", asks("`name` (su descripción, o `null`)"),
      asks("Sí salen el nombre del proyecto y la descripción de cada agente"))
def _(w):
    # Son encargos como otros cualesquiera, con palabras que también suelen ir delante de una clave.
    names = ["Write basic documentation", "Count tokens: per-model totals", "Look for the slow test"]
    f = w.folder()
    m = f.session().person(0)
    for n, name in enumerate(names):
        m.launch(10 + n, f"a{n}", name=name).reply(20 + n)
        m.result(20 + n, f"toolu_a{n}")
    m.reply(30)
    found = agents_of(w.row(f, "show", ONE))
    w.same(names, [found.get(f"a{n}", {}).get("name") for n in range(len(names))])


@case("text", "nombres raros, en el JSON", "leve", "propio", asks("Un objeto por línea."),
      asks("Sí salen el nombre del proyecto y la descripción de cada agente"))
def _(w):
    # Comillas, saltos de línea y otras cosas en cada sitio donde puede salir un nombre; y una sesión en la raíz, donde no hay
    # carpeta que decir, que está igual. Los espacios y los caracteres de control se pueden cambiar; lo demás, no. De los demás
    # nombres raros, el de una herramienta, un tipo o un modelo, solo se mira que no rompan ni quiten nada: son 6 peticiones.
    odd = 'el "bueno" de 😀'
    f = w.folder()
    m = f.session(ONE, cwd=f"/home/ana/{odd}").person(0)
    m.call(1, f"Tool {odd}", "t1").result(2, "t1")
    m.launch(5, "a1", name=f"Alfa\n\t{odd}\u2028fin", kind=f"tipo {odd}").reply(10, (M, 0), model=f"modelo {odd}")
    m.result(10, "toolu_a1").reply(20)
    f.session(TWO, cwd="/").person(0).reply(10, (M, 0))
    f.session(THREE, cwd="/home/ana/shop/").person(0).reply(10)

    def rows(count, *order):
        lines = [line for line in w.ask(f, *order, "--json").out.split("\n") if line]
        found = []
        for line in lines:
            try:
                found.append(json.loads(line))
            except ValueError:
                raise Fail("un objeto en cada línea", short(line, 60)) from None
        w.same(count, len(found), f"{' '.join(order[:3:2])}, objetos")
        return found

    def plain(text):
        return re.sub(r"[\s\x00-\x1f\u2028\ufffd]+", " ", str(text)).strip()

    found = by(rows(3, "list"), "session")
    w.same({ONE: odd, THREE: "shop"}, {id: plain(found.get(id, {}).get("project")) for id in (ONE, THREE)}, "project")
    row = rows(1, "show", ONE)[0]
    w.same(f"Alfa {odd} fin", plain(agents_of(row).get("a1", {}).get("name")), "a1")
    w.same(2, sum(tool.get("calls", 0) for tool in rows_of(row, "by_tool")), "usos de herramientas")
    w.same(6, sum(row.get("requests", 0) for row in rows(3, "cost", "--by", "project")), "peticiones")


# ───────────────────────────── page ─────────────────────────────


@case("page", "HTML en los demás nombres", "media", "propio", asks("no pide nada a la red"),
      asks("lo que dice el dibujo está también en la tabla"))
def _(w):
    # En `exam.py` lo lleva la descripción de un agente. Aquí, el proyecto, el tipo, el esfuerzo, el modelo y la herramienta, y
    # con comillas, para salirse también de un atributo.
    odd = "x\"><zqtag onzq=1 src='http://red.example/x.png'>"
    f = w.folder()
    m = f.session(cwd=f"/home/ana/{odd.replace('/', '|')}").person(0).call(1, odd, "t1").result(5, "t1")
    m.launch(10, "a1", name="Alfa", kind=odd, effort=odd).reply(20, model=odd)
    m.result(20, "toolu_a1").reply(30)
    page, _run, _out = page_of(w, f)
    w.need(re.search(ALFA, page.source), "el agente", "no está")
    w.same([], [tag for tag, attrs in page.tags if tag == "zqtag" or "onzq" in attrs], "etiquetas que no son suyas")


@case("page", "con más de cien agentes, una fila para cada uno", "media", "propio",
      asks("una línea de tiempo con una fila por agente y, debajo, la misma información en una tabla"),
      asks("Es para usarlo a diario con sesiones grandes, de cientos de megas y más de cien agentes"))
def _(w):
    # Son 130. Dejar los demás en «y otros cien» no es una fila por agente.
    f = w.folder()
    m = f.session().person(0)
    for n in range(130):
        behind(m, n + 1, f"a{n:03d}", name=f"Tarea {n:03d}").reply(n + 3 + n % 7)
    m.reply(200)
    page, _run, _out = page_of(w, f)
    rows = [" ".join(row) for row in page.rows]
    missing = [n for n in range(130) if not any(re.search(rf"Tarea {n:03d}|\ba{n:03d}\b", row) for row in rows)]
    w.same(0, len(missing), "agentes que no están en la tabla")


@case("page", "la tabla dice cada rato que dibuja", "media", "propio", asks("lo que dice el dibujo está también en la tabla"),
      says("Un subagente que ha acabado puede recibir otro mensaje y seguir en el mismo fichero, minutos u horas después."))
def _(w):
    # Alfa trabaja de 10 a 33 y otra vez de 100 a 117. En su fila tiene que verse la pausa: que el primer rato acaba en 33 o
    # dura 23, o que el segundo empieza en 100 (1:40) o dura 17. Con el principio, el final y los 40 s, no se ve.
    f = w.folder()
    m = f.session().person(0)
    a = m.launch(10, "a1", name="Alfa").reply(33)
    m.result(33, "toolu_a1").reply(35).person(90).call(100, "SendMessage", "t1").result(100, "t1").reply(102)
    a.again(100).reply(117)
    m.notice(117).reply(121)
    page, _run, _out = page_of(w, f)
    row = page.row(ALFA)
    seen = any(has(number, row) for number in (33, 23, 100, 17)) or re.search(r"1:40|1 ?m(in)? ?40", row)
    w.need(seen, "la pausa de Alfa, en su fila", short(row, 90) or "no está")


# ───────────────────────────── speed ─────────────────────────────

SPEED = asks("200 MB en menos de 5 segundos y con menos de 200 MB de memoria, compilado con `--release` en una máquina de GitHub.")


class Many(Big):
    """La misma sesión de `exam.py`, con 150 agentes, pero de líneas cortas: tantos megas como allí y diez veces más líneas."""

    folder = None
    measured = {}

    @classmethod
    def write(cls, place):
        cls.folder = folder = Folder(place.parent / "many")
        blobs = ["x" * size for size in (60, 900, 200, 2_500, 400, 1_300)]
        cls.requests = cls.size = 0
        cls.fill(folder.session(ONE), 140_000_000, blobs)
        main = folder.session(ONE)
        for n in range(150):
            cls.fill(main.agent(10 + n, f"a{n:03d}", name=f"Agente {n}"), 440_000, blobs, 10 + n)
        assert cls.size > 200e6, f"solo son {cls.size} bytes"


@case("speed", "200 MB de líneas cortas, en menos de 5 segundos", "grave", "propio", SPEED)
def _(w):
    found = Many.measure(w, "show")
    w.need(found["seconds"] < 5, f"menos de 5 s (tardó {found['seconds']:.2f})", f"{found['seconds']:.2f} s")


@case("speed", "200 MB de líneas cortas, con menos de 200 MB de memoria", "media", "propio", SPEED)
def _(w):
    found = Many.measure(w, "show")
    most, own = found["most"] / 1e6, found["own"] / 1e6
    told = f"{most:.0f} MB" + (f", {own:.0f} solo suyos" if own else "")
    w.need(min(most, own or most) < 200, f"menos de 200 MB (usó {told})", told)


# ───────────────────────────── extra: lo que no está escrito ─────────────────────────────


@case("extra", "el mensaje que Claude Code propone y la persona acepta", "grave", "a",
      assumed("Hay un `promptSource` más, `suggestion_accepted`, y también es un mensaje de la persona."))
def _(w):
    # Contesta en 10 y, una hora después, la persona acepta lo que se le propone; acaba 20 s más tarde. Dos vueltas, 30 s.
    f = w.folder()
    f.session().person(0).reply(10).person(3600, source="suggestion_accepted").reply(3620)
    w.same({"rounds": 2, "working_ms": 30_000, "waiting_ms": 3_590_000}, pick(w.row(f, "list"), "rounds", "working_ms", "waiting_ms"))


@case("extra", "una skill escrita con barra", "grave", "ae",
      assumed("Cuando la persona escribe `/ship`, queda una línea sin `promptSource` que empieza por `<command-message>`. "
              "A eso sí se contesta."))
def _(w):
    f = w.folder()
    m = f.session().person(0).reply(10)
    m.user(3600, "<command-message>ship</command-message>\n<command-name>/ship</command-name>")
    m.user(3600, [{"type": "text", "text": "Lo que dice la skill"}], isMeta=True).reply(3620)
    w.same({"rounds": 2, "working_ms": 30_000, "waiting_ms": 3_590_000}, pick(w.row(f, "list"), "rounds", "working_ms", "waiting_ms"))


@case("extra", "los agentes de un workflow", "grave", "c",
      assumed("Un *workflow* deja los ficheros de sus agentes más adentro, en `subagents/workflows/<id>/`."))
def _(w):
    # El principal gasta 4 $, y el agente de su workflow, 8.
    f = w.folder()
    m = f.session().person(0).reply(10, (M, 0)).reply(40, (0, 0))
    a = m.agent(15, "a1").reply(30, (2 * M, 0))
    inside = a.path.parent / "workflows" / "wf_1"
    inside.mkdir(parents=True)
    for path in (a.path, a.path.with_suffix(".meta.json")):
        path.rename(inside / path.name)
    w.same({"agents": 1, "cost_usd": 12.0}, pick(w.row(f, "list"), "agents", "cost_usd"))


@case("extra", "la que se ha retomado hoy es la más nueva", "media", "acde",
      assumed("La más nueva es la última en que se trabajó: quien busca lo de hoy lo busca arriba, aunque siga a una vieja."))
def _(w):
    # Una es del día 1 y otra del 2. El 3 se retoma la primera, en un fichero que empieza con su copia.
    f = w.folder()
    old = f.session(TWO).person(0).reply(10)
    f.session(THREE, start="2026-12-02T10:00:00").person(0).reply(10)
    f.session(ONE).raw(old.path.read_text().replace(TWO, ONE)).person(172_800).reply(172_810)
    w.same([ONE, THREE, TWO], [row.get("session") for row in w.rows(f, "list")])


@case("extra", "un fork que lanza Claude", "media", "ace",
      assumed("Su fichero empieza con la respuesta que lo lanzó y sigue con una línea que lleva a la vez los resultados de esa "
              "respuesta y su encargo."))
def _(w):
    # El principal lanza a a1 en 10 y lo espera hasta 60. En el fichero de a1 están la línea que lo lanza, con otro `uuid`, y la de su
    # encargo, con el `tool_result` delante. Trabaja de 10 a 60 = 50 s, y `Agent` se usó una vez.
    f = w.folder()
    m = f.session().person(0)
    a = m.launch(10, "a1", kind="fork")
    launched = json.loads(m.path.read_text().splitlines()[-1])
    copied = {**launched, "uuid": "u_copia", "isSidechain": True, "agentId": "a1"}
    a.path.write_text(json.dumps(copied) + "\n")
    a.user(10, [{"type": "tool_result", "tool_use_id": "toolu_a1", "content": "En marcha"}, {"type": "text", "text": "Tu encargo"}])
    a.call(20, "Bash", "t1").result(30, "t1").reply(60)
    m.result(60, "toolu_a1").reply(70)
    row = w.row(f, "show", ONE)
    w.same({"stretches": 1, "working_ms": 50_000}, pick(agents_of(row).get("a1", {}), "stretches", "working_ms"), "a1")
    w.same({"calls": 1}, pick(tools_of(row).get("Agent", {}), "calls"), "Agent")
    w.same({"a1": 50}, whose(row, 10, 60), "de 10 a 60")


@case("extra", "el fichero de un agente, al lado de las sesiones", "leve", "ae",
      assumed("Las versiones viejas dejaban ahí los `agent-….jsonl`. No son una sesión."))
def _(w):
    f = w.folder()
    m = f.session().person(0).reply(10)
    m.agent(5, "a1").reply(8).path.rename(m.path.parent / "agent-a1.jsonl")
    w.same([ONE], [row.get("session") for row in w.rows(f, "list")])


@case("extra", "un agente que se manda detrás a mitad", "media", "ade",
      assumed("Se puede mandar detrás a uno al que se está esperando: su llamada se contesta ahí, y él sigue."))
def _(w):
    # El principal espera a a1 desde 10 y en 130 lo manda detrás; a1 acaba en 300. De 10 a 130 se le esperó: 120 s.
    f = w.folder()
    m = f.session().person(0)
    a = m.launch(10, "a1").reply(100)
    m.result(130, "toolu_a1").reply(135)
    a.reply(300)
    m.notice(300).reply(310)
    w.same({"a1": 120}, whose(w.row(f, "show", ONE), 10, 130), "de 10 a 130")


@case("extra", "desde un día y hasta ese mismo día", "media", "propio",
      assumed("Pedir desde el 2 hasta el 2 es pedir el día 2: el que se escribe entra."))
def _(w):
    f = w.folder()
    for id, day in ((ONE, 1), (TWO, 2), (THREE, 3)):
        f.session(id, start=f"2026-12-0{day}T10:00:00").person(0).reply(10)
    run = w.ask(f, "list", "--since", "2026-12-02", "--until", "2026-12-02", "--json")
    w.same([TWO], [row.get("session") for row in run.rows()])


@case("extra", "--no-names: los tipos y las herramientas que alguien nombró", "media", "a",
      assumed("El tipo de un agente propio y las herramientas `mcp__…` llevan el nombre de un proyecto o de un cliente, y "
              "`--no-names` es para poder enseñarlo."))
def _(w):
    f, words = w.folder(), Words()
    m = f.session().person(0).call(1, f"mcp__{words('servidor')}__{words('herramienta')}", "t1").result(2, "t1")
    m.launch(10, "a1", kind=words("tipo de agente")).reply(20)
    m.result(20, "toolu_a1").reply(30)
    page, run, _out = page_of(w, f, "--no-names")
    texts = [page.source, said(run), *(said(w.ask(f, *order, "--no-names", *options)) for options in ((), ("--json",))
                                       for order in (("show", ONE), ("cost", "--by", "agent")))]
    w.same([], words.leaked(*texts), "sale")


@case("extra", "un nombre con órdenes para la terminal", "leve", "a",
      assumed("Lo que hay en un nombre no le cambia el color a la terminal, ni la borra."))
def _(w):
    f = w.folder()
    m = f.session(cwd="/home/ana/shop\x1b[2J").person(0)
    m.launch(10, "a1", name="Alfa \x1b[31mrojo\x07").reply(20)
    m.result(20, "toolu_a1").reply(30)
    found = {order[0]: said(w.ask(f, *order)) for order in (("list",), ("show", ONE), ("cost", "--by", "project"))}
    w.need(all(text.strip() for text in found.values()), "que contesten", found)
    w.same([], [name for name, text in found.items() if re.search(r"[\x00-\x08\x0b-\x1f\x7f]", text)], "le llegan a la terminal")


# ───────────────────────────── Examinar ─────────────────────────────


def listed():
    """`lista2.md`: cada caso, su gravedad, de qué lista sale y la frase que lo manda."""
    count = {gravity: sum(c.gravity == gravity and c.group != "extra" for c in CASES) for gravity in GRAVITIES}
    sources = [c.source for c in CASES if c.group != "extra"]
    lines = ["# Los casos difíciles, y de dónde sale cada uno", "",
             "La hace `python3 exam2.py --lista > lista2.md`. De cada caso: su gravedad, la lista de la que sale (`a`, `b`…, o "
             "`propio`) y la frase que lo manda, con el sitio donde está escrita: la petición (`peticion.md`), el formato "
             "(`formato.md`) o la arquitectura del laboratorio (`docs/architecture.md`). Las cuentas de cada uno están en su "
             "comentario, en `exam2.py`. Los de `extra` no están escritos en ningún sitio, y se cuentan aparte.", "",
             f"Son {sum(count.values())}: {', '.join(f'{n} {gravity}' for gravity, n in count.items())}; y "
             f"{sum(c.group == 'extra' for c in CASES)} de `extra`. Son propios {sources.count('propio')}, y de las listas, "
             + ", ".join(f"{sum(letter in source for source in sources if source != 'propio')} de la {letter.upper()}"
                         for letter in "abcde")
             + ": uno que está en dos cuenta en las dos.", ""]
    for group in GROUPS:
        found = [c for c in CASES if c.group == group]
        lines += [f"## {group} ({len(found)})", ""] if found else []
        for c in found:
            quotes = " · ".join(f"«{quote.text}» ({quote.source})" for quote in c.quotes)
            lines.append(f"- **{c.name}** — {c.gravity}, {c.source} — {quotes}")
        lines += [""] if found else []
    return "\n".join(lines)


def main():
    parser = argparse.ArgumentParser(description="El segundo examen de cc-past: los casos difíciles.")
    parser.add_argument("--program", help="el programa que se examina: su nombre en el PATH o su ruta")
    parser.add_argument("--only", action="append", choices=GROUPS, metavar="GRUPO", help="solo este grupo: " + ", ".join(GROUPS))
    parser.add_argument("--speed", action="store_true", help="también con 200 MB de líneas cortas")
    parser.add_argument("--json", metavar="FICHERO", help="deja aquí los resultados")
    parser.add_argument("--jobs", type=int, default=min(8, os.cpu_count() or 2), help="cuántos a la vez")
    parser.add_argument("--lista", action="store_true", help="escribe la lista de los casos y no examina nada")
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
    signal.signal(signal.SIGINT, signal.default_int_handler)
    chosen = [c for c in CASES if c.group in (args.only or GROUPS) and (args.speed or c.group != "speed")]

    results = []
    with tempfile.TemporaryDirectory(prefix="cc-past-exam2-", ignore_cleanup_errors=True) as tmp:
        # Los de `speed`, de uno en uno y cuando ya no hay nadie más: miden.
        for alone, jobs in ((False, max(1, args.jobs)), (True, 1)):
            now = [c for c in chosen if (c.group == "speed") == alone]
            with concurrent.futures.ThreadPoolExecutor(jobs) as pool:
                for c, found in zip(now, pool.map(lambda c: examine(c, program, tmp), now)):
                    result = {"group": c.group, "name": c.name, "severity": c.gravity, "list": c.source, **found}
                    results.append(result)
                    size = 60 if result["ok"] else 160
                    print(f"{'ok  ' if result['ok'] else 'FAIL'}  {c.group:<8}  {c.gravity:<5}  {c.source:<6}  {c.name}"
                          f" — esperado: {short(result['expected'], size)} — salió: {short(result['got'], size)}", flush=True)

    def told(name, found):
        if found:
            print(f"{name:<8}  {sum(r['ok'] for r in found)}/{len(found)}")

    written = [r for r in results if r["group"] != "extra"]
    print()
    for group in GROUPS[:-1]:
        told(group, [r for r in written if r["group"] == group])
    print()
    for gravity in GRAVITIES:
        told(gravity, [r for r in written if r["severity"] == gravity])
    print()
    for letter in "abcde":  # un caso que está en dos listas cuenta en las dos
        told(f"lista {letter}", [r for r in written if r["list"] != "propio" and letter in r["list"]])
    told("propio", [r for r in written if r["list"] == "propio"])
    print()
    told("total", written)
    told("extra", [r for r in results if r["group"] == "extra"])
    right = sum(r["ok"] for r in written)
    if args.json:
        Path(args.json).write_text(json.dumps({"program": args.program, "right": right, "total": len(written), "checks": results},
                                              ensure_ascii=False, indent=1) + "\n", "utf-8")
    return 0 if right == len(written) else 1


if __name__ == "__main__":
    sys.exit(main())
