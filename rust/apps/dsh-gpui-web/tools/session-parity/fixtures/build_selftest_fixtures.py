#!/usr/bin/env python3
"""Build the checked-in self-test capture and durable-proof fixtures.

The generated oracle and native captures differ in concrete ids, timestamps,
and machine paths but not in logical wire meaning. They are intentionally small
and deterministic; they are harness fixtures, not recordings of a real host.
"""

import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent
PACKAGE_ROOT = ROOT.parent
if str(PACKAGE_ROOT) not in sys.path:
    sys.path.insert(0, str(PACKAGE_ROOT))

from session_parity import CAPTURE_FORMAT
from session_parity.jsonutil import write_json, write_jsonl


def side_context(side):
    oracle = side == "oracle"
    serial = 1 if oracle else 2
    home = "/Users/devin/dsh-test/session-parity/%s/home" % side
    return {
        "side": side,
        "serial": serial,
        "session": "session-%d1111111-1111-4111-8111-11111111111%d" % (serial, serial),
        "fork": "session-%d3333333-3333-4333-8333-33333333333%d" % (serial, serial),
        "home": home,
        "workspace": home + "/workspace",
        "sessions": home + "/sessions",
        "timeBase": 1700000000000 if oracle else 1700000004311,
    }


def uuid(ctx, slot):
    return "%d0000000-0000-4000-8000-%012x" % (ctx["serial"], slot)


def message_id(ctx, slot):
    return "message-" + uuid(ctx, slot)


def event_time(ctx, seq):
    return ctx["timeBase"] + seq * 1000


def user_event(ctx, seq, turn, text, slot):
    return {
        "type": "user/message",
        "seq": seq,
        "time": event_time(ctx, seq),
        "surfaceOp": "append",
        "data": {
            "id": message_id(ctx, slot),
            "role": "user",
            "content": [{"type": "text", "text": text}],
            "source": {"kind": "user", "rpcId": uuid(ctx, slot + 1000)},
        },
    }


def assistant_event(ctx, seq, turn, step, text, slot):
    when = event_time(ctx, seq)
    return {
        "type": "assistant/message",
        "seq": seq,
        "time": when,
        "surfaceOp": "append",
        "data": {
            "turn": turn,
            "step": step,
            "stream": [
                {"type": "chunk", "time": when, "chunk": {"type": "block-start", "index": 0, "blockType": "text"}},
                {"type": "text-chunks", "time0": when, "index": 0, "dt": [], "texts": [text]},
                {"type": "chunk", "time": when, "chunk": {"type": "block-end", "index": 0, "block": {"type": "text", "text": text}}},
                {"type": "chunk", "time": when, "chunk": {"type": "finish", "reason": {"kind": "stop"}}},
            ],
            "message": {
                "id": message_id(ctx, slot),
                "role": "assistant",
                "content": [{"type": "text", "text": text}],
                "source": {"kind": "model", "provider": "fixture", "model": "fixture-1"},
            },
        },
    }


def plain_turn(ctx, start, turn, ask, answer, slot):
    return [
        {"type": "turn/start", "seq": start, "time": event_time(ctx, start), "data": {"turn": turn}},
        user_event(ctx, start + 1, turn, ask, slot + 1),
        {"type": "step/start", "seq": start + 2, "time": event_time(ctx, start + 2), "data": {"turn": turn, "step": 1}},
        assistant_event(ctx, start + 3, turn, 1, answer, slot + 2),
        {"type": "step/end", "seq": start + 4, "time": event_time(ctx, start + 4), "data": {"turn": turn, "step": 1}},
        {"type": "turn/end", "seq": start + 5, "time": event_time(ctx, start + 5), "data": {"turn": turn, "outcome": {"kind": "complete"}}},
    ]


def base_events(ctx):
    return (
        plain_turn(ctx, 0, 1, "hello parity", "parity answer", 10)
        + plain_turn(ctx, 6, 2, "second probe", "second answer", 40)
    )


def entries(events):
    return [{"type": "event", "event": event} for event in events]


def wire_header(ctx):
    return {
        "version": 4,
        "id": ctx["session"],
        "createdAt": ctx["timeBase"] - 1000,
        "cwd": ctx["workspace"],
        "isSeeded": False,
    }


def baseline(ctx, seq=11, title="hello parity"):
    return {
        "kind": "sequenced",
        "asOfSeq": seq,
        "values": {
            "title": title,
            "conversationContinuation": None,
            "modelSelection": {"lastUsed": None, "next": None},
        },
    }


def projection_baseline(ctx, seq=11, title="hello parity"):
    return {"asOfSeq": seq, "values": baseline(ctx, seq, title)["values"]}


def address(ctx):
    return {"kind": "session", "sessionId": ctx["session"]}


def unary(seq, operation, endpoint, request, value):
    return {
        "type": "unary",
        "captureFormat": CAPTURE_FORMAT,
        "captureSeq": seq,
        "operation": operation,
        "endpoint": endpoint,
        "request": request,
        "outcome": {"status": "ok", "value": value},
    }


def stream(seq, operation, endpoint, request, values, after_items):
    return {
        "type": "stream",
        "captureFormat": CAPTURE_FORMAT,
        "captureSeq": seq,
        "operation": operation,
        "endpoint": endpoint,
        "request": request,
        "frames": [
            {"index": index, "direction": "down", "type": "item", "value": value}
            for index, value in enumerate(values)
        ],
        "terminal": {"type": "capture-ended", "reason": "fixture-frame-limit", "afterItems": after_items},
    }


def capture_header(ctx, scenario, forked=False):
    bindings = {"session.alpha": ctx["session"]}
    if forked:
        bindings["session.forked"] = ctx["fork"]
    return {
        "type": "capture",
        "captureFormat": CAPTURE_FORMAT,
        "side": ctx["side"],
        "scenarioId": scenario,
        "runId": "fixture-%s" % ctx["side"],
        "capturedAt": "2026-12-09T00:00:00Z",
        "captureComplete": True,
        "implementation": {"name": "selftest-fixture", "version": "1"},
        "environment": {
            "homeDir": ctx["home"],
            "workspaceRoot": ctx["workspace"],
            "sessionsRoot": ctx["sessions"],
        },
        "identityBindings": bindings,
        "pathMap": {
            "$HOME": ctx["home"],
            "$WORKSPACE": ctx["workspace"],
            "$SESSIONS_ROOT": ctx["sessions"],
        },
    }


def write_capture(ctx, scenario, operations, forked=False):
    path = ROOT / "captures" / scenario / ("%s.capture.jsonl" % ctx["side"])
    write_jsonl(path, [capture_header(ctx, scenario, forked)] + operations)


def snapshot(ctx):
    return {
        "type": "snapshot",
        "header": wire_header(ctx),
        "cursor": 11,
        "records": entries(base_events(ctx)),
        "hasMore": False,
        "projections": projection_baseline(ctx),
    }


def list_empty(ctx):
    write_capture(ctx, "sessions.list.empty", [
        unary(1, "list", "session/list", {}, {"items": []})
    ])


def open_cold(ctx):
    events = base_events(ctx)
    write_capture(ctx, "sessions.open.cold", [
        unary(1, "read-events", "session/events", {"address": address(ctx), "throughSeq": 11, "maxMessages": 50}, {
            "cursor": 11,
            "records": entries(events),
            "hasMore": False,
        }),
        unary(2, "read-projections", "session/projections", {"sessionId": ctx["session"]}, baseline(ctx)),
        stream(3, "follow-open", "session/follow", {"address": address(ctx), "maxMessages": 50, "compactDurableStreams": True}, [snapshot(ctx)], 1),
    ])


def rename(ctx):
    write_capture(ctx, "sessions.rename.title", [
        unary(1, "rename", "session/rename", {"sessionId": ctx["session"], "title": "  Renamed   parity  "}, {
            "title": "Renamed parity",
            "seq": 12,
        }),
        unary(2, "projections-after-rename", "session/projections", {"sessionId": ctx["session"]}, baseline(ctx, 12, "Renamed parity")),
    ])


def fork(ctx):
    write_capture(ctx, "sessions.fork.at-seq", [
        unary(1, "fork", "session/fork", {"sessionId": ctx["session"], "atSeq": 11, "allowMigration": False}, {
            "sessionId": ctx["fork"],
        })
    ], forked=True)


def history(ctx):
    events = base_events(ctx)
    write_capture(ctx, "sessions.history.pages", [
        unary(1, "page-newest", "session/events", {"address": address(ctx), "throughSeq": 11, "maxMessages": 2}, {
            "cursor": 11,
            "records": entries(events[6:]),
            "hasMore": True,
        }),
        unary(2, "page-older", "session/events", {"address": address(ctx), "throughSeq": 11, "beforeSeq": 6, "maxMessages": 2}, {
            "cursor": 11,
            "records": entries(events[:6]),
            "hasMore": False,
        }),
    ])


def follow(ctx):
    title_event = {
        "type": "session/title",
        "seq": 12,
        "time": event_time(ctx, 12),
        "data": {"title": "Renamed parity", "messageSeqs": [], "source": {"kind": "user"}},
    }
    write_capture(ctx, "sessions.follow.live-append", [
        stream(1, "follow", "session/follow", {"address": address(ctx), "maxMessages": 50, "compactDurableStreams": True}, [
            snapshot(ctx),
            {"type": "event", "event": title_event},
        ], 2)
    ])


def search(ctx):
    write_capture(ctx, "sessions.search.content", [
        unary(1, "search", "session/search", {"query": "parity answer"}, {
            "items": [{"sessionId": ctx["session"], "snippet": "parity answer"}],
            "hasMore": False,
        })
    ])


def projections(ctx):
    write_capture(ctx, "sessions.projections.cold", [
        unary(1, "projections", "session/projections", {"sessionId": ctx["session"]}, baseline(ctx))
    ])


def delete_native(ctx):
    write_capture(ctx, "sessions.delete.native-only", [
        unary(1, "delete", "session/delete", {"sessionId": ctx["session"]}, {
            "trashedSessionIds": [ctx["session"]],
        }),
        unary(2, "list-after-delete", "session/list", {}, {"items": []}),
    ])


def durable(ctx):
    path = ROOT / "durable" / ctx["side"] / "session.v4.jsonl"
    write_jsonl(path, [wire_header(ctx)] + base_events(ctx))
    proof_plan = {
        "proofPlanFormat": "dsh.session-proof-plan/v1",
        "scenarioId": "sessions.open.cold",
        "side": ctx["side"],
        "roots": {"DURABLE": str(Path("durable") / ctx["side"])},
        "artifacts": [{
            "id": "alpha-store",
            "hook": "session-jsonl",
            "path": "$DURABLE",
            "required": True,
            "identityBindings": {"session.alpha": ctx["session"]},
            "pathMap": {"$HOME": ctx["home"], "$WORKSPACE": ctx["workspace"], "$SESSIONS_ROOT": ctx["sessions"]},
        }],
    }
    write_json(ROOT / ("proof-plan.%s.json" % ctx["side"]), proof_plan)


def build_side(side):
    ctx = side_context(side)
    list_empty(ctx)
    open_cold(ctx)
    rename(ctx)
    fork(ctx)
    history(ctx)
    follow(ctx)
    search(ctx)
    projections(ctx)
    durable(ctx)
    if side == "native":
        delete_native(ctx)


def main():
    build_side("oracle")
    build_side("native")
    print("self-test fixtures built under %s" % ROOT)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
