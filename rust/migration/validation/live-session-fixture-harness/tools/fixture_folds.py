"""Mechanical Python ports of the projection folds under acceptance.

Each function cites its TypeScript oracle and Rust port sources. These ports
exist so the fixture harness runs keyless and cargo-independent on
disk-constrained shared VMs; the Rust harness binary (`src/main.rs`) executes
the real crates against the same fixture and must agree exactly.

Sources:
- sessionStats fold:
  TS  packages/session/session-stats/src/projection.ts
  RS  rust/crates/session/session-stats/src/units/u028c/mod.rs
- first-token time:
  TS  packages/llm/llm/src/assistant-stream.ts (assistantStreamFirstTokenTime,
      isTokenDelta, runFirstTokenTime, firstRunMemberTime)
  RS  rust/crates/llm/llm/src/units/u085a/assistant_stream.rs
- tokenUsage fold:
  RS  rust/crates/llm/token-meter/src/usage_projection.rs
"""


def is_token_delta(chunk):
    """Port of isTokenDelta: non-empty text/reasoning deltas, or tool-call
    deltas with argument text or a name."""
    ctype = chunk.get("type")
    if ctype in ("text-delta", "reasoning-delta"):
        return chunk.get("text", "") != ""
    if ctype == "tool-call-delta":
        return chunk.get("argumentsDelta", "") != "" or chunk.get("name") is not None
    return False


def first_run_member_time(run, predicate):
    """Port of firstRunMemberTime: fragment i lands at time0 + sum(dt[0..i-1]);
    dt[k] is the gap before fragment k+1."""
    fragments = run.get("args") if run.get("type") == "tool-call-chunks" else run.get("texts")
    if fragments is None:
        fragments = run.get("args") or run.get("texts") or []
    dt = run.get("dt") or []
    time = run.get("time0", 0)
    for index, fragment in enumerate(fragments):
        if index > 0:
            time += dt[index - 1] if index - 1 < len(dt) else 0
        if predicate(fragment):
            return time
    return None


def run_first_token_time(run):
    """Port of runFirstTokenTime: a name-bearing tool-call run starts at its
    first member; other runs start at their first non-empty fragment."""
    if run.get("type") == "tool-call-chunks" and run.get("name") is not None:
        return run.get("time0")
    return first_run_member_time(run, lambda fragment: fragment != "")


def stream_first_token_time(stream):
    """Port of assistantStreamFirstTokenTime over the compact record union."""
    if not isinstance(stream, list):
        return None
    for record in stream:
        if not isinstance(record, dict):
            continue
        if record.get("type") == "chunk":
            chunk = record.get("chunk") or {}
            if is_token_delta(chunk):
                return record.get("time")
        elif record.get("type") in ("text-chunks", "reasoning-chunks", "tool-call-chunks"):
            found = run_first_token_time(record)
            if found is not None:
                return found
    return None


def _nonneg(data, key):
    value = data.get(key)
    if isinstance(value, int) and not isinstance(value, bool) and value >= 0:
        return value
    return None


def _elapsed(later, earlier):
    return max(0, later - earlier)


def _usage_output_tokens(usage):
    if not isinstance(usage, dict):
        return None
    value = usage.get("outputTokens")
    if isinstance(value, (int, float)) and not isinstance(value, bool) and value >= 0:
        return int(value)
    return None


def session_stats_init():
    """Port of SessionStatsProjectionDefinition::init."""
    return {
        "turns": 0, "steps": 0, "llmMs": 0, "toolMs": 0,
        "ttftMs": 0, "ttftSteps": 0, "decodeMs": 0, "decodeTokens": 0,
        "lastTurn": None, "openStep": None, "pendingCalls": {},
    }


def session_stats_apply(state, kind, time, data):
    """Port of SessionStatsProjectionDefinition::apply (u028c), which itself
    ports packages/session/session-stats/src/projection.ts. Rust-semantic
    differences from the TS source are the defensive missing-field non-matches
    the durable/queued boundary requires; both are reproduced here."""
    nxt = dict(state)
    nxt["pendingCalls"] = dict(state["pendingCalls"])
    if kind == "step/start":
        turn, step = _nonneg(data, "turn"), _nonneg(data, "step")
        if turn is None or step is None:
            return nxt
        nxt["openStep"] = {"turn": turn, "step": step, "startTime": time, "firstTokenTime": None}
    elif kind == "assistant/attempt":
        turn, step = _nonneg(data, "turn"), _nonneg(data, "step")
        if turn is None or step is None:
            return nxt
        open_step = nxt["openStep"]
        if open_step is None or open_step["turn"] != turn or open_step["step"] != step:
            return nxt
        if open_step["firstTokenTime"] is not None:
            return nxt
        first = stream_first_token_time(data.get("stream"))
        if first is None:
            return nxt
        nxt["openStep"] = {**open_step, "firstTokenTime": first}
    elif kind == "assistant/message":
        turn, step = _nonneg(data, "turn"), _nonneg(data, "step")
        if turn is None or step is None:
            return nxt
        open_step = nxt["openStep"]
        if open_step is None or open_step["turn"] != turn or open_step["step"] != step:
            return nxt
        first_token = open_step["firstTokenTime"]
        if first_token is None:
            first_token = stream_first_token_time(data.get("stream"))
        nxt["llmMs"] += _elapsed(time, open_step["startTime"])
        nxt["openStep"] = None
        if first_token is not None:
            nxt["ttftMs"] += _elapsed(first_token, open_step["startTime"])
            nxt["ttftSteps"] += 1
            output_tokens = _usage_output_tokens(data.get("usage"))
            if output_tokens is not None:
                nxt["decodeMs"] += _elapsed(time, first_token)
                nxt["decodeTokens"] += output_tokens
    elif kind == "tool/call":
        call_id = data.get("callId")
        if not isinstance(call_id, str):
            return nxt
        nxt["pendingCalls"][call_id] = time
    elif kind == "tool/result":
        message = data.get("message") or {}
        source = message.get("source") or {}
        call_id = source.get("callId")
        if not isinstance(call_id, str):
            return nxt
        if call_id not in nxt["pendingCalls"]:
            return nxt
        dispatched = nxt["pendingCalls"].pop(call_id)
        nxt["toolMs"] += _elapsed(time, dispatched)
    elif kind == "step/end":
        turn = _nonneg(data, "turn")
        if turn is None:
            return nxt
        if nxt["lastTurn"] != turn:
            nxt["turns"] += 1
        nxt["steps"] += 1
        nxt["lastTurn"] = turn
        nxt["openStep"] = None
    elif kind == "turn/end":
        nxt["pendingCalls"] = {}
    return nxt


def session_stats_view(state):
    """Port of SessionStatsProjectionDefinition::view: exactly the totals."""
    return {key: state[key] for key in (
        "turns", "steps", "llmMs", "toolMs", "ttftMs", "ttftSteps", "decodeMs", "decodeTokens")}


def _buckets_from_usage(usage):
    """Port of buckets_from_usage (usage_projection.rs)."""
    if not isinstance(usage, dict):
        return None
    input_tokens = usage.get("inputTokens")
    output_tokens = usage.get("outputTokens")
    if not (isinstance(input_tokens, int) and input_tokens >= 0):
        return None
    if not (isinstance(output_tokens, int) and output_tokens >= 0):
        return None
    cache_read = usage.get("cacheReadTokens") or 0
    cache_write = usage.get("cacheWriteTokens") or 0
    if not (isinstance(cache_read, int) and cache_read >= 0):
        return None
    if not (isinstance(cache_write, int) and cache_write >= 0):
        return None
    return {
        "uncachedInputTokens": input_tokens,
        "outputTokens": output_tokens,
        "cacheReadTokens": cache_read,
        "cacheWriteTokens": cache_write,
    }


def _last_usage_chunk(stream):
    """Port of last_usage_chunk: scan backwards; only `chunk` records match."""
    if not isinstance(stream, list):
        return None
    for record in reversed(stream):
        if not isinstance(record, dict) or record.get("type") != "chunk":
            continue
        chunk = record.get("chunk")
        if isinstance(chunk, dict) and chunk.get("type") == "usage":
            return chunk.get("usage")
    return None


def _usage_of(kind, data):
    """Port of usage_of (usage_projection.rs)."""
    if kind == "assistant/message" and isinstance(data.get("usage"), dict):
        return _buckets_from_usage(data["usage"])
    if kind not in ("assistant/message", "assistant/attempt"):
        return None
    usage = _last_usage_chunk(data.get("stream"))
    if usage is None:
        return None
    return _buckets_from_usage(usage)


def _add_replacing(totals, previous, buckets):
    """Port of TokenUsageBuckets::add_replacing_totals: replace the in-step
    sample inside the running totals."""
    out = {}
    for key in ("uncachedInputTokens", "outputTokens", "cacheReadTokens", "cacheWriteTokens"):
        value = totals[key] + buckets[key]
        if previous is not None:
            value -= previous[key]
        out[key] = max(0, value)
    return out


def token_usage_init():
    """Port of the tokenUsage projection init: zero totals, no open sample."""
    return {
        "totals": {
            "uncachedInputTokens": 0, "outputTokens": 0,
            "cacheReadTokens": 0, "cacheWriteTokens": 0,
        },
        "last": None,
    }


def token_usage_apply(state, kind, data):
    """Port of the tokenUsage projection apply (usage_projection.rs), including
    the llm/retry-started replacement-slot close."""
    nxt = {"totals": dict(state["totals"]), "last": state["last"]}
    if kind == "llm/retry-started":
        turn, step = data.get("turn"), data.get("step")
        last = nxt["last"]
        cleared = (
            last is not None
            and isinstance(turn, int) and isinstance(step, int)
            and last["turn"] == turn and last["step"] == step
        )
        if not cleared:
            return nxt
        nxt["last"] = None
        return nxt
    if kind not in ("assistant/message", "assistant/attempt"):
        return nxt
    buckets = _usage_of(kind, data)
    if buckets is None:
        return nxt
    turn, step = data.get("turn"), data.get("step")
    if not isinstance(turn, int) or not isinstance(step, int):
        return nxt
    last = nxt["last"]
    previous = None
    if last is not None and last["turn"] == turn and last["step"] == step:
        previous = last["buckets"]
    if previous == buckets:
        return nxt
    nxt["totals"] = _add_replacing(nxt["totals"], previous, buckets)
    nxt["last"] = {"turn": turn, "step": step, "buckets": buckets}
    return nxt


def token_usage_view(state):
    """The wire view is exactly the totals buckets."""
    return dict(state["totals"])
