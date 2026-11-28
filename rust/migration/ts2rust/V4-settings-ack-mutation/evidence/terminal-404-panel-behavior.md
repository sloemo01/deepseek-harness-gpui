# Terminal/shell 404 panel behavior evidence

Lane: `vm5-visual4/V4-settings-ack-mutation`
Date: 2026-11-28

## Oracle behavior inspected read-only

Captured oracle sources:

- `evidence/oracle-extracts/oracle-terminal.tsx.txt`
- `evidence/oracle-extracts/oracle-TerminalGuide.tsx.txt`
- `evidence/oracle-extracts/oracle-terminal.module.css.txt`

Relevant oracle behavior:

- `TerminalBody` does not treat endpoint/model failure as a global application disconnection.
- It computes a panel-local error and renders `<p className={css.error} role="alert">{t('failed', { message: error })}</p>`.
- It keeps terminal creation/connection status in the terminal surface (`loading`, `creating`, `connecting`, `disconnected`, `unavailable`, `closed`) with retry/reconnect controls.
- `TerminalGuide` shell discovery failure is menu-local: the failed message is a disabled menu item and `retry` retries discovery.

## Native behavior evidence

Native terminal remote transport already uses exact generated Typert argument objects:

- `terminal/environment`: `{ "agentId": session }`
- `terminal/shells`: `{ "agentId": session }`
- `terminal/create`: `{ "agentId": session, "request": request }`
- `terminal/list`: `{ "sessionId": session }`

See `rust/apps/dsh-gpui/src/remote.rs:1191-1311` and the generated oracle declaration in `/packages/api/terminal-controller/lib/typert.remote-client.d.ts`.

The native shell already retains terminal failure in panel state rather than global connection state:

- controller absent: `main.rs:8372` stores `terminal_error` and opens the terminal sidebar;
- shell discovery failure: `main.rs:8427` stores the error string;
- active terminal error footer: `main.rs:9934-9943` renders localized `failed` copy inside the terminal panel;
- empty/guide state error: `main.rs:10005-10011` renders the same bounded error inside the guide surface.

A terminal endpoint HTTP 404 therefore has a visible panel-local error path. It does not mutate `connection_indicator`.

## Global connection-indicator correction in this lane

Before this lane `settings/describe` failure unconditionally assigned `ConnectionIndicatorState::Disconnected`, even when the backend process was Ready and the gateway merely lacked or rejected an endpoint. That made a settings/terminal composition failure look like global disconnection.

The lane now distinguishes transport failure from endpoint/business failure:

- `SettingsDescribeFailure` carries a `transport` bit (`main.rs:1214-1218`);
- only `transport/unavailable` sets the global disconnected pill (`main.rs:3964-3976`);
- any received HTTP response, including 404, is now `gateway/http` rather than `transport/unavailable` (`main.rs:2016-2024`), because receiving the response proves the host connection exists;
- settings business/endpoint failures remain in `settings_error` / `settings_document` bounded panel state.

This is the oracle-correct ownership boundary: terminal/shell 404 is a surface unavailable/error state, not misleading global red disconnection.

## Remaining limitation

No composed live backend run is claimed. Exact endpoint-mounting failure, if still present after the corrected client protocol, remains backend composition ownership and must be proved by capturing the HTTP status/envelope for `terminal/shells` or `settings/describe`.
