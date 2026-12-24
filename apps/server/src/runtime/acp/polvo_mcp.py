#!/usr/bin/env python3
"""Run-scoped MCP stdio proxy for Polvo caller tools."""

import json
import os
import sys
import threading
import urllib.error
import urllib.request

# TOOL_CALL_LIMIT of runtime/action_tool.rs, where it is explained: longer than the longest
# tool, and shorter than the 180 seconds that Antigravity waits for a tool. When it is over,
# the closed connection tells Polvo to stop the call.
TIMEOUT_SECONDS = 170

WRITING = threading.Lock()

URL = os.environ.get("POLVO_TOOLS_URL", "").rstrip("/")
HANDLE = os.environ.get("POLVO_TOOLS_HANDLE", "")


def write_message(payload):
    with WRITING:
        sys.stdout.write(json.dumps(payload) + "\n")
        sys.stdout.flush()


def http_json(method, path, body=None):
    data = None if body is None else json.dumps(body).encode("utf-8")
    req = urllib.request.Request(
        f"{URL}/{HANDLE}{path}",
        data=data,
        method=method,
        headers={"Content-Type": "application/json"},
    )
    with urllib.request.urlopen(req, timeout=TIMEOUT_SECONDS) as resp:
        return json.loads(resp.read().decode("utf-8"))


def tools_list():
    payload = http_json("GET", "/tools")
    tools = []
    for item in payload.get("tools", []):
        tools.append(
            {
                "name": item.get("name"),
                "description": item.get("description", ""),
                "inputSchema": item.get("input_schema") or item.get("inputSchema") or {"type": "object"},
            }
        )
    return tools


def tools_call(name, arguments):
    payload = http_json("POST", "/call", {"name": name, "arguments": arguments or {}})
    text = json.dumps(payload.get("output", payload))
    return {
        "content": [{"type": "text", "text": text}],
        "isError": bool(payload.get("is_error")),
    }


def handle(msg):
    method = msg.get("method")
    msg_id = msg.get("id")
    if method == "initialize":
        return {
            "jsonrpc": "2.0",
            "id": msg_id,
            "result": {
                "protocolVersion": "2024-11-05",
                "capabilities": {"tools": {}},
                "serverInfo": {"name": "polvo", "version": "1"},
            },
        }
    if method == "notifications/initialized" or msg_id is None:
        return None
    if method == "tools/list":
        return {"jsonrpc": "2.0", "id": msg_id, "result": {"tools": tools_list()}}
    if method == "tools/call":
        params = msg.get("params") or {}
        try:
            result = tools_call(params.get("name"), params.get("arguments"))
        except (OSError, json.JSONDecodeError) as err:
            result = {
                "content": [{"type": "text", "text": str(err)}],
                "isError": True,
            }
        return {"jsonrpc": "2.0", "id": msg_id, "result": result}
    if method == "ping":
        return {"jsonrpc": "2.0", "id": msg_id, "result": {}}
    return {
        "jsonrpc": "2.0",
        "id": msg_id,
        "error": {"code": -32601, "message": f"unknown method {method}"},
    }


def main():
    if not URL or not HANDLE:
        sys.stderr.write("POLVO_TOOLS_URL and POLVO_TOOLS_HANDLE are required\n")
        sys.exit(1)
    # MCP over stdio is one JSON message per line.
    for line in sys.stdin:
        if not line.strip():
            continue
        msg = json.loads(line)
        if msg.get("method") == "tools/call":
            # Each call waits on a thread of its own: calls of one turn run side by side, and
            # a short one does not wait behind a long one.
            threading.Thread(target=answer, args=(msg,)).start()
        else:
            answer(msg)


def answer(msg):
    reply = handle(msg)
    if reply is not None:
        write_message(reply)


if __name__ == "__main__":
    main()
