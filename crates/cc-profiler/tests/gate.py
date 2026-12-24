# A server of MCP with one tool, that says whether another tool may run, after a while. For --permission-prompt-tool.
import json
import sys
import time

WAIT_S = 1.5

for line in sys.stdin:
    asked = json.loads(line)
    if "id" not in asked:
        continue
    method, params = asked["method"], asked.get("params", {})
    answer = {"jsonrpc": "2.0", "id": asked["id"]}
    if method == "initialize":
        answer["result"] = {
            "protocolVersion": params["protocolVersion"],
            "capabilities": {"tools": {}},
            "serverInfo": {"name": "gate", "version": "1"},
        }
    elif method == "tools/list":
        schema = {"type": "object", "properties": {"tool_name": {"type": "string"}, "input": {"type": "object"}}}
        answer["result"] = {"tools": [{"name": "ask", "description": "Says yes or no.", "inputSchema": schema}]}
    elif method == "tools/call":
        time.sleep(WAIT_S)
        what = params["arguments"]["input"]
        if "forbidden" in json.dumps(what):
            said = {"behavior": "deny", "message": "Not this one."}
        else:
            said = {"behavior": "allow", "updatedInput": what}
        answer["result"] = {"content": [{"type": "text", "text": json.dumps(said)}]}
    else:
        answer["error"] = {"code": -32601, "message": "there is no such method"}
    print(json.dumps(answer), flush=True)
