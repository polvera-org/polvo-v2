#!/usr/bin/env python3
"""An ACP agent without a model. The text of the prompt says what it does."""
import json
import sys

lines = iter(sys.stdin)
session = "sess_fake"
raw_messages = []


def send(obj):
    sys.stdout.write(json.dumps({"jsonrpc": "2.0", **obj}) + "\n")
    sys.stdout.flush()


def update(kind, /, **fields):
    params = {"sessionId": session, "update": {"sessionUpdate": kind, **fields}}
    send({"method": "session/update", "params": params})


def say(text, message_id="m1", kind="agent_message_chunk"):
    update(kind, messageId=message_id, content={"type": "text", "text": text})


def ask(method, params):
    """Sends a request to Polvo and returns its answer."""
    send({"id": method, "method": method, "params": params})
    answer = json.loads(next(lines))
    assert answer["id"] == method, answer
    return answer


def use_tools():
    say("Let me ")
    print("npm warn something", flush=True)
    print("[1, 2]", flush=True)
    print("x" * (17 * 1024 * 1024), flush=True)
    say("look.")
    update("agent_thought_chunk", content={"type": "text", "text": "a secret thought"})
    update("tool_call", toolCallId="t1", name="Bash", title="Terminal", kind="execute", rawInput={}, status="pending")
    update("tool_call_update", toolCallId="t1", title="`ls`", rawInput={"command": "ls", "description": "List"})
    options = [
        {"optionId": "no", "name": "No", "kind": "reject_once"},
        {"optionId": "always", "name": "Always", "kind": "allow_always"},
        {"optionId": "yes", "name": "Yes", "kind": "allow_once"},
    ]
    permission = ask("session/request_permission", {"sessionId": session, "options": options})
    assert permission["result"]["outcome"] == {"outcome": "selected", "optionId": "yes"}, permission
    assert ask("fs/read_text_file", {"path": "/x"})["error"]["code"] == -32601
    update("tool_call_update", toolCallId="t1", status="in_progress")
    update("tool_call_update", toolCallId="t1", status="completed", rawOutput="README.md\n")
    update("tool_call_update", toolCallId="t1", _meta={"claudeCode": {"toolResponse": {}}})
    update("tool_call", toolCallId="t2", kind="edit", title="Edit notes", status="pending")
    failure = [{"type": "content", "content": {"type": "text", "text": "File not found"}}]
    update("tool_call_update", toolCallId="t2", status="failed", content=failure)
    update("tool_call", toolCallId="t3", kind="read", rawInput={"file_path": "/tmp/a.png"}, status="pending")
    picture = [
        {"type": "content", "content": {"type": "text", "text": "Looked at it"}},
        {"type": "content", "content": {"type": "image", "mimeType": "image/png", "data": "aW1hZ2U="}},
    ]
    update("tool_call_update", toolCallId="t3", status="completed", content=picture)
    say("Done.", "m2")
    say("One more thing.", "m3")


def echo(*texts, plain=False):
    """What Claude Code repeats of the messages that the agent has now, when it is asked to."""
    if {"type": "user", "origin": "human"} in raw_messages:
        content = texts[0] if plain else [{"type": "text", "text": text} for text in texts]
        message = {"type": "user", "origin": {"kind": "human"}, "message": {"role": "user", "content": content}}
        send({"method": "_claude/sdkMessage", "params": {"sessionId": session, "message": message}})


def use_tool(tool_id):
    update("tool_call", toolCallId=tool_id, name="Bash", rawInput={"command": "ls"}, status="pending")
    update("tool_call_update", toolCallId=tool_id, status="completed", rawOutput="README.md")


def get_steered(how):
    """Uses a tool, gets a message in the middle of the turn, and answers it as `how` says."""
    echo("steered: " + how)
    use_tool("t1")
    if how == "after a stop":
        assert json.loads(next(lines))["method"] == "session/cancel"
        use_tool("t2")
        return {"stopReason": "cancelled"}
    steer = json.loads(next(lines))
    text = steer["params"]["prompt"][0]["text"]
    assert steer["method"] == "_session/steering", steer
    assert steer["params"] == {
        "sessionId": session,
        "prompt": [{"type": "text", "text": text}],
        "_meta": {"steering": {"idleBehavior": "promptRequired"}},
    }, steer
    if how == "unknown":
        send({"id": steer["id"], "error": {"code": -32601, "message": "Method not found: _session/steering"}})
    elif how == "no turn runs":
        send({"id": steer["id"], "result": {"outcome": "promptRequired", "reason": "noRunningTurn"}})
    else:
        send({"id": steer["id"], "result": {"outcome": "injected"}})
        use_tool("t2")
    # As Claude Code 2.1.356 does it.
    if how == "between tools":
        echo(text.strip())
    elif how == "after the answer":
        echo(text, plain=True)
    elif how == "after another":
        echo("Time to look at the build")
        echo(text.strip())
    elif how == "with another":
        echo("Time to look at the build\n", text)
    elif how == "only another":
        echo("Time to look at the build")
    elif how == "changed":
        echo("/polvo:x (MCP) " + text)
    elif how == "stopped":
        assert json.loads(next(lines))["method"] == "session/cancel"
        return {"stopReason": "cancelled"}
    elif how == "crash":
        sys.exit("boom: no space left")
    return {"stopReason": "end_turn"}


def wait_for_cancel():
    say("Working")
    assert json.loads(next(lines))["method"] == "session/cancel"


def stream_replies():
    """What Claude Code passes on of two replies when it is asked to: one whole, and one that is cut."""
    if {"type": "stream_event"} not in raw_messages:
        return
    whole = {"input_tokens": 5, "cache_read_input_tokens": 20, "cache_creation_input_tokens": 3, "output_tokens": 1}
    for event in (
        {"type": "message_start", "message": {"id": "r1", "model": "big", "usage": whole}},
        {"type": "content_block_delta", "index": 0, "delta": {"type": "text_delta", "text": "Hi"}},
        {"type": "message_delta", "delta": {}, "usage": {"input_tokens": None, "output_tokens": 4}},
        {"type": "message_delta", "delta": {}, "usage": {"input_tokens": None, "output_tokens": 7}},
        {"type": "message_stop"},
        {"type": "message_start", "message": {"id": "r2", "model": "small", "usage": {"input_tokens": 2, "output_tokens": 1}}},
    ):
        message = {"type": "stream_event", "parent_tool_use_id": None, "event": event}
        send({"method": "_claude/sdkMessage", "params": {"sessionId": session, "message": message}})


def tokens(sent, cached, written, received, cache_name):
    return {"inputTokens": sent, cache_name: cached, "cachedWriteTokens": written, "outputTokens": received}


for line in lines:
    msg = json.loads(line)
    method, params = msg["method"], msg["params"]
    result = {}
    if method in ("session/new", "session/load"):
        prompt = params["systemPrompt"]["content"][0]["text"]
        assert prompt and params["_meta"]["antigravity"]["systemPrompt"] == {"append": prompt}, params
        raw_messages = params["_meta"].get("claudeCode", {}).get("emitRawSDKMessages", [])
    if method == "initialize":
        result = {"protocolVersion": 1, "agentCapabilities": {}}
    elif method == "session/new":
        result = {"sessionId": session}
    elif method == "session/load":
        if params["sessionId"] == "sess_lost":
            send({"id": msg["id"], "error": {"code": -32002, "message": "Resource not found"}})
            continue
        session = params["sessionId"]
        say("old question", kind="user_message_chunk")
        say("old answer")
        update("tool_call", toolCallId="old", name="Bash", rawInput={"command": "old"}, status="completed")
    elif method == "session/set_mode":
        assert params["modeId"] == "bypassPermissions"
    elif method == "session/prompt":
        # Claude Code runs a command such as /compact only when it is the last block, alone.
        context, message = params["prompt"]
        assert context["text"].startswith("<context>"), params
        text = message["text"]
        stream_replies()
        result = {"stopReason": "end_turn", "usage": tokens(5, 20, 3, 7, "cachedReadTokens")}
        if text == "use tools":
            use_tools()
            models = [
                {"model": "big", "token_count": tokens(10, 100, 5, 20, "cachedInputTokens")},
                {"model": "small", "token_count": tokens(1, 0, 0, 2, "cachedInputTokens")},
            ]
            result["_meta"] = {"quota": {"model_usage": models}}
        elif text.startswith("steered: "):
            result = get_steered(text.removeprefix("steered: "))
        elif text == "wait":
            wait_for_cancel()
            result["stopReason"] = "cancelled"
        elif text == "ignore the cancel":
            wait_for_cancel()
            continue
        elif text == "stop reading":
            say("Working")
            while True:
                send({"id": "x" * 1000, "method": "fs/read_text_file", "params": {}})
        elif text.endswith("say the limits"):
            week = {"utilization": 0.29, "resetsAt": 4070908800, "status": "allowed"}
            limits = {"status": "allowed", "unifiedWindows": {"seven_day": week}}
            update("usage_update", used=10, size=200, _meta={"_claude/rateLimit": limits})
            update("usage_update", used=20, size=200)
        elif text.startswith("end the sign-in"):
            use_tool("t1")
            sys.stderr.write(text.removeprefix("end the sign-in"))
            sys.stderr.flush()
            send({"id": msg["id"], "error": {"code": -32000, "message": "Authentication required"}})
            continue
        elif text == "refuse":
            result["stopReason"] = "refusal"
        elif text == "crash":
            say("Half an ans")
            sys.exit("boom: no space left")
        elif text.startswith("crash: "):
            sys.exit(text.removeprefix("crash: "))
        elif session == "sess_silent":
            use_tool("t2")
        elif text == "fail":
            data = {"poolId": "plan", "errorKind": "rate_limit", "rateLimit": {"status": "rejected"}}
            send({"id": msg["id"], "error": {"code": -32603, "message": "You hit your limit", "data": data}})
            continue
        else:
            say("ACP: " + text)
    send({"id": msg["id"], "result": result})
