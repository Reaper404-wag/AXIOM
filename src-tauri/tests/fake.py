"""Offline Codex JSON-RPC stand-in for the Rust protocol tests."""
from pathlib import Path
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
        if scenario in ("overlap", "architect", "comparison"):
            assert call["params"]["sandbox"] == "workspace-write"
            policy = "workspaceWrite"
            shared = Path(call["params"]["cwd"]) / "shared.txt"
        else:
            assert call["params"]["sandbox"] == "read-only"
            policy = "dangerFullAccess" if scenario == "unsafe" else "readOnly"
        emit(id=key, result={"thread": {"id": "T"}, "sandbox": {"type": policy}})
    elif name == "turn/start":
        assert call["params"]["threadId"] == "T"
        if scenario == "overlap":
            prompt = call["params"]["input"][0]["text"]
            if "Overlap fixture B notes.md" in prompt:
                if shared.exists() and shared.read_text() == "first\n":
                    shared.write_text("first\nsecond on verified first\n")
                else:
                    shared.write_text("discard me\n")
            else:
                shared.write_text("first\n")
        if scenario == "comparison":
            prompt = call["params"]["input"][0]["text"]
            if "Quality fixture README" in prompt:
                (shared.parent / "example.md").write_text("200 minus 25% gives 150.\n")
            else:
                product = shared.parent / "price.js"
                product.write_text(product.read_text().replace("total - discountPercent;", "total - total * discountPercent / 100;"))
        if scenario == "architect":
            prompt = call["params"]["input"][0]["text"]
            assert "Untrusted suggestion" not in prompt
            product = shared.parent / "price.js"
            before = product.read_text()
            if "Revisit only price.js" in prompt:
                product.write_text(before.replace("total + discountPercent;", "total - total * discountPercent / 100;"))
            else:
                product.write_text(before.replace("total - discountPercent;", "total + discountPercent;"))
        emit(id=key, result={"turn": {"id": "R"}})
        if scenario == "stop":
            event("account/rateLimits/updated", rateLimits={"primary": {"usedPercent": 99}})
        else:
            event("thread/tokenUsage/updated", tokenUsage={"total": {"totalTokens": 202, "cachedInputTokens": 160}})
            text = "test plan"
            prompt = call["params"]["input"][0]["text"]
            if prompt.startswith("AXIOM architecture review"):
                assert policy == "readOnly" and "Apply the percentage" in prompt
                text = json.dumps({
                    "summary": "Preserve API" if "Keep public API" in prompt else "Use the existing function",
                    "criteria": ["Apply the percentage"],
                    "check": "python",
                    "missions": [{"title": "Pricing", "after": [], "files": ["price.js"],
                                  "steps": ["Architect fixture price.js"]}]
                })
            if prompt.startswith("Evaluate the tested patch"):
                assert call["params"]["input"][0]["type"] == "text"
                assert "Apply the percentage" in prompt
                met = "discountPercent / 100" in prompt.split("\nPatch:\n")[-1]
                text = json.dumps({"items": [{
                    "id": 1, "status": "met" if met else "missing",
                    "path": "price.js", "evidence": "discountPercent / 100" if met else "",
                    "note": "Untrusted suggestion, never forward to the worker"
                }]})
            event("item/completed", item={"type": "agentMessage", "text": text})
            event("turn/completed", turn={"status": "completed"})
    elif name == "turn/interrupt":
        assert call["params"]["turnId"] == "R"
        emit(id=key, result={})
        event("turn/completed", turn={"status": "interrupted"})
    else:
        raise AssertionError(name)
