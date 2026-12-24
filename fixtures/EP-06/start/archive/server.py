#!/usr/bin/env python3
"""The archive of the fleet as an MCP server, over standard input and output.

It only needs the standard library, and it only reads. One JSON message for each line, as the protocol says.
"""

import base64
import json
import sys
import zlib
from pathlib import Path

NAME = "fleet-archive"
VERSIONS = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"]
LONGEST_LINE = 1_000_000
MOST_IN_A_PAGE = 25
FILTERS = ["kind", "vessel", "component"]

TEXT = {"type": "string"}
SEARCH = {
    "name": "search_records",
    "description": "Finds records of the archive, the oldest first, in pages. It gives their id, date, kind, vessel, "
                   "component and title. `get_record` has the text.",
    "inputSchema": {
        "type": "object",
        "properties": {
            "words": {**TEXT, "description": "Only records with all of these words in their title or text"},
            "kind": {**TEXT, "description": "report, workshop, inspection, bulletin, correction or memo"},
            "vessel": {**TEXT, "description": "As they filed it. Records about the whole fleet have none"},
            "component": {**TEXT, "description": "As they filed it, such as cooling or ramp. Some have none"},
            "from": {**TEXT, "description": "First day, as 2023-01-31"},
            "to": {**TEXT, "description": "Last day, as 2023-12-31"},
            "page": {"type": "integer", "minimum": 1, "description": "1 if it is not there"},
            "page_size": {"type": "integer", "minimum": 1, "maximum": MOST_IN_A_PAGE, "description": "10 if it is not there"},
        },
        "additionalProperties": False,
    },
    "annotations": {"readOnlyHint": True},
}
GET = {
    "name": "get_record",
    "description": "One whole record, with its text and who wrote it.",
    "inputSchema": {
        "type": "object",
        "properties": {"id": {**TEXT, "description": "Such as LF-7K2QX"}},
        "required": ["id"],
        "additionalProperties": False,
    },
    "annotations": {"readOnlyHint": True},
}
VALUES = {
    "name": "list_values",
    "description": "Which kinds, vessels and components there are, with how many records each one has.",
    "inputSchema": {"type": "object", "properties": {}, "additionalProperties": False},
    "annotations": {"readOnlyHint": True},
}


class Wrong(Exception):
    """Whoever asked has to ask in another way."""


def load():
    packed = (Path(__file__).parent / "records.pack").read_text().replace("\n", "")
    return [json.loads(line) for line in zlib.decompress(base64.b85decode(packed)).decode().splitlines()]


def number(arguments, name, usual, most):
    value = arguments.get(name, usual)
    if not isinstance(value, int) or isinstance(value, bool) or not 1 <= value <= most:
        raise Wrong(f"`{name}` is a whole number from 1 to {most}")
    return value


def search(records, arguments):
    strange = set(arguments) - set(SEARCH["inputSchema"]["properties"])
    if strange:
        raise Wrong(f"there is no filter `{sorted(strange)[0]}`")
    for name in ["words", "from", "to", *FILTERS]:
        if not isinstance(arguments.get(name, ""), str):
            raise Wrong(f"`{name}` is a text")
    words = arguments.get("words", "").lower().split()
    size = number(arguments, "page_size", 10, MOST_IN_A_PAGE)
    page = number(arguments, "page", 1, 1_000_000)

    def fits(record):
        text = f"{record['title']} {record['body']}".lower()
        return (
            all(word in text for word in words)
            and all((record[name] or "").lower() == arguments[name].lower() for name in FILTERS if name in arguments)
            and arguments.get("from", "") <= record["date"] <= arguments.get("to", "9999")
        )

    found = [record for record in records if fits(record)]
    shown = found[(page - 1) * size : page * size]
    short = ["id", "date", "kind", "vessel", "component", "title"]
    return {
        "total": len(found),
        "page": page,
        "pages": -(-len(found) // size),
        "records": [{name: record[name] for name in short} for record in shown],
    }


def get(records, arguments):
    for record in records:
        if record["id"] == arguments.get("id"):
            return record
    raise Wrong(f"there is no record `{arguments.get('id')}`")


def values(records, _):
    counts = {name: {} for name in FILTERS}
    for record in records:
        for name in FILTERS:
            value = record[name] or "(none)"
            counts[name][value] = counts[name].get(value, 0) + 1
    return {"records": len(records), **{name: dict(sorted(some.items())) for name, some in counts.items()}}


TOOLS = {"search_records": (SEARCH, search), "get_record": (GET, get), "list_values": (VALUES, values)}


def answer(records, method, params):
    if method == "initialize":
        asked = params.get("protocolVersion")
        return {
            "protocolVersion": asked if asked in VERSIONS else VERSIONS[0],
            "capabilities": {"tools": {}},
            "serverInfo": {"name": NAME, "version": "1.2.0"},
            "instructions": "Records of the ferries: reports of the crews, sheets of the workshop, inspections, "
                            "bulletins, memos, and corrections of other records.",
        }
    if method == "ping":
        return {}
    if method == "tools/list":
        return {"tools": [tool for tool, _ in TOOLS.values()]}
    if method == "tools/call" and params.get("name") in TOOLS:
        arguments = params.get("arguments") or {}
        try:
            if not isinstance(arguments, dict):
                raise Wrong("the arguments are an object")
            text = json.dumps(TOOLS[params["name"]][1](records, arguments), ensure_ascii=False)
            return {"content": [{"type": "text", "text": text}], "isError": False}
        except Wrong as why:
            return {"content": [{"type": "text", "text": str(why)}], "isError": True}
    return None


def main():
    records = load()
    while line := sys.stdin.readline(LONGEST_LINE):
        if not line.strip():
            continue
        try:
            message = json.loads(line)
        except ValueError:
            message = None
        if not isinstance(message, dict):
            say({"id": None, "error": {"code": -32700, "message": "that is not a JSON-RPC message"}})
            continue
        if "id" not in message or "method" not in message:
            continue
        params = message.get("params")
        result = answer(records, message["method"], params if isinstance(params, dict) else {})
        if result is None:
            say({"id": message["id"], "error": {"code": -32601, "message": f"there is no `{message['method']}` like that"}})
        else:
            say({"id": message["id"], "result": result})


def say(message):
    sys.stdout.write(json.dumps({"jsonrpc": "2.0", **message}, ensure_ascii=False) + "\n")
    sys.stdout.flush()


if __name__ == "__main__":
    sys.stdin.reconfigure(encoding="utf-8", errors="replace")
    sys.stdout.reconfigure(encoding="utf-8")
    try:
        main()
    except (BrokenPipeError, KeyboardInterrupt):
        pass
