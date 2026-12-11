"""Offline Codex JSON-RPC stand-in for the Rust protocol tests."""
import json
import sys

scenario = sys.argv[1]


def emit(**fields):
    print(json.dumps(fields), flush=True)


def event(method, **params):
    emit(method=method, params=params)


for line in sys.stdin:
    call = json.loads(line)
    name = call.get("method")
    key = call.get("id")
    if name == "initialize":
        emit(id=key, result={})
    elif name == "initialized":
        continue
    elif name == "account/read":
        emit(id=key, result={"account": {"type": "apiKey" if scenario == "paid" else "chatgpt"}})
    elif name == "account/rateLimits/read":
        emit(id=key, result={"rateLimits": {"primary": {"usedPercent": 95 if scenario == "low" else 10}}})
    elif name == "thread/start":
        assert call["params"]["sandbox"] == "read-only"
        policy = "dangerFullAccess" if scenario == "unsafe" else "readOnly"
        emit(id=key, result={"thread": {"id": "T"}, "sandbox": {"type": policy}})
    elif name == "turn/start":
        assert call["params"]["threadId"] == "T"
        emit(id=key, result={"turn": {"id": "R"}})
        if scenario == "stop":
            event("account/rateLimits/updated", rateLimits={"primary": {"usedPercent": 99}})
        else:
            event("thread/tokenUsage/updated", tokenUsage={"total": {"totalTokens": 202, "cachedInputTokens": 160}})
            event("item/completed", item={"type": "agentMessage", "text": "test plan"})
            event("turn/completed", turn={"status": "completed"})
    elif name == "turn/interrupt":
        assert call["params"]["turnId"] == "R"
        emit(id=key, result={})
        event("turn/completed", turn={"status": "interrupted"})
    else:
        raise AssertionError(name)
