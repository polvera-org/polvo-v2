#!/usr/bin/env python3
"""Run-scoped MCP stdio proxy for Polvo caller tools."""

import json
import os
import sys
import urllib.error
import urllib.request

URL = os.environ.get("POLVO_TOOLS_URL", "").rstrip("/")
HANDLE = os.environ.get("POLVO_TOOLS_HANDLE", "")


def read_message():
    header = sys.stdin.buffer.readline()
    if not header:
        return None
    if header.lower().startswith(b"content-length:"):
        length = int(header.split(b":", 1)[1].strip() or b"0")
        while True:
            line = sys.stdin.buffer.readline()
            if line in (b"\r\n", b"\n", b""):
                break
        body = sys.stdin.buffer.read(length)
        return json.loads(body.decode("utf-8"))
    text = header.decode("utf-8").strip()
    if not text:
        return read_message()
    return json.loads(text)


def write_message(payload):
    raw = json.dumps(payload).encode("utf-8")
    sys.stdout.buffer.write(f"Content-Length: {len(raw)}\r\n\r\n".encode("ascii"))
    sys.stdout.buffer.write(raw)
    sys.stdout.buffer.flush()


def http_json(method, path, body=None):
    data = None if body is None else json.dumps(body).encode("utf-8")
    req = urllib.request.Request(
        f"{URL}/{HANDLE}{path}",
        data=data,
        method=method,
        headers={"Content-Type": "application/json"},
    )
    with urllib.request.urlopen(req, timeout=120) as resp:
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
        except (urllib.error.URLError, TimeoutError, json.JSONDecodeError) as err:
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
    while True:
        msg = read_message()
        if msg is None:
            return
        reply = handle(msg)
        if reply is not None:
            write_message(reply)


if __name__ == "__main__":
    main()
