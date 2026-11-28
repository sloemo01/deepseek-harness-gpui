# Exact browser session/prompt and cancel protocol evidence

## Browser request construction

`rust/crates/client/web/src/browser_app.rs:1104-1124` constructs the exact unary Typert envelope through `unary_call`:

```json
{
  "type": "client-request",
  "rpcId": "browser-<uuid-v4>",
  "method": "session/prompt",
  "payload": {
    "args": {
      "request": {
        "requestId": "<uuid-v4>",
        "sessionId": "<selected-session-id>",
        "mode": "queue",
        "content": [{ "type": "text", "text": "<trimmed composer draft>" }]
      }
    }
  }
}
```

`unary_call` (`browser_app.rs:126-156`) POSTs that body to `/api/session/prompt` with `content-type: application/json`. It treats only `result.ok == true` as success and otherwise exposes the structured remote error message in the visible notice as `Prompt failed: <message>`; it does not hide or restyle failure as success.

## Stop/cancel protocol

The interruptible stop control sends:

```json
{
  "type": "client-request",
  "rpcId": "browser-<uuid-v4>",
  "method": "session/cancel",
  "payload": { "args": { "request": { "sessionId": "<selected-session-id>" } } }
}
```

to `/api/session/cancel`. Failure is exposed as `Stop failed: <message>`.

## Live transcript protocol

`refresh_transcript` opens `/api/remote.mux` and sends this exact logical-stream open frame:

```json
{
  "type": "open",
  "streamId": "session-follow-<uuid-v4>",
  "endpoint": "session/follow",
  "payload": {
    "args": {
      "request": {
        "address": { "kind": "session", "sessionId": "<selected-session-id>" },
        "assistantStream": true
      }
    }
  }
}
```

Host `item` frames are decoded as `SessionFollowFrame`; malformed frames are visibly reported as `session/follow frame rejected: <serde error>` and stream errors as `session/follow: <message>`.

## Backend ownership boundary

This lane did not implement or duplicate NIM/agent-loop adapter composition. The currently checked-out `rust/apps/web/src/backend.rs:1240-1257` still contains the explicit `session/agent-unavailable` branch in `session_prompt` when no production agent runtime is composed. That is a backend-composition fact owned by the dedicated backend lane/central work, not a browser-client visual state. The browser client now uses the correct prompt/cancel/follow protocol surfaces and exposes errors verbatim.
