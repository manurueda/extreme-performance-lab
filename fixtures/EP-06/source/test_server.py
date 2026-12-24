#!/usr/bin/env python3
"""Talks to the server of the task as a client would, and compares all that it says with records.jsonl.

    python3 -I fixtures/EP-06/source/test_server.py
"""

import json
import subprocess
import sys
from pathlib import Path

TASK = Path(__file__).resolve().parent.parent
RECORDS = [json.loads(line) for line in (TASK / "source" / "records.jsonl").read_text().splitlines()]


class Client:
    def __init__(self):
        command = [sys.executable, "-I", str(TASK / "start" / "archive" / "server.py")]
        self.server = subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE, encoding="utf-8")
        self.last = 0

    def send(self, line):
        self.server.stdin.write(line + "\n")
        self.server.stdin.flush()

    def ask(self, method, **params):
        self.last += 1
        self.send(json.dumps({"jsonrpc": "2.0", "id": self.last, "method": method, "params": params}))
        said = json.loads(self.server.stdout.readline())
        assert said["jsonrpc"] == "2.0" and said["id"] == self.last, said
        return said

    def call(self, tool, **arguments):
        result = self.ask("tools/call", name=tool, arguments=arguments)["result"]
        text = result["content"][0]["text"]
        return text if result["isError"] else json.loads(text)

    def pages(self, **filters):
        found, page = [], 1
        while True:
            said = self.call("search_records", page=page, **filters)
            found += said["records"]
            if page >= said["pages"]:
                assert len(found) == said["total"], said
                return found
            page += 1


client = Client()
# A client that knows newer versions asks for something else first.
assert client.ask("server/discover")["error"]["code"] == -32601
hello = client.ask("initialize", protocolVersion="2025-06-18", capabilities={}, clientInfo={"name": "test", "version": "0"})
assert hello["result"]["protocolVersion"] == "2025-06-18"
client.send('{"jsonrpc": "2.0", "method": "notifications/initialized"}')
assert [tool["name"] for tool in client.ask("tools/list")["result"]["tools"]] == ["search_records", "get_record", "list_values"]

for size in (7, 25):
    everything = client.pages(page_size=size)
    assert [one["id"] for one in everything] == [one["id"] for one in RECORDS]
for record in RECORDS:
    assert client.call("get_record", id=record["id"]) == record
pumps = client.pages(component="Cooling", **{"from": "2022-01-01", "to": "2024-12-31"})
expected = [one["id"] for one in RECORDS if one["component"] == "cooling" and "2022" <= one["date"] < "2025"]
assert [one["id"] for one in pumps] == expected and len(expected) > 60
assert {one["kind"] for one in client.pages(words="PUMP failure", kind="correction")} == {"correction"}
assert client.call("list_values")["records"] == len(RECORDS)

for tool, arguments in [("search_records", {"page_size": 26}), ("search_records", {"page": "1"}), ("search_records", {"boat": "Teal"}), ("get_record", {"id": "LF-00000"}), ("get_record", {})]:
    assert isinstance(client.call(tool, **arguments), str), (tool, arguments)
assert client.ask("tools/call", name="delete_record", arguments={})["error"]["code"] == -32601
client.send("this is not JSON")
assert json.loads(client.server.stdout.readline())["error"]["code"] == -32700
assert client.ask("ping")["result"] == {}
client.server.stdin.close()
assert client.server.wait(timeout=20) == 0
print("the server gives", len(RECORDS), "records as they were written")
