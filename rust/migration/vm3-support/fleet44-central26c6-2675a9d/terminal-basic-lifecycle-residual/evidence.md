# terminal-basic-lifecycle-residual validation evidence
- Candidate: `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1`; source read via `git show` at that exact commit.
- Oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.
- Binary manifest: built `2026-11-29T05:19:43.209565+00:00`; sha256, size, and exact mtime epoch matched (`binary-verification.json`). Initial verification at `2026-11-29T05:20:35Z` preceded Host launch (`prelaunch-verification-note.txt`).

## Runtime timeline

- lock acquired: `2026-11-29T05:31:52Z`
- Host 1 launch requested: `2026-11-29T05:31:52Z`
- Host 1 ready: `2026-11-29T05:31:53Z`
- basic probe finished: `2026-11-29T05:31:56Z`
- attach-abort probe finished: `2026-11-29T05:32:02Z`
- lifecycle probe finished: `2026-11-29T05:32:08Z`
- Host 2 ready: `2026-11-29T05:32:09Z`
- post-restart probe finished: `2026-11-29T05:32:09Z`
- lock released: `2026-11-29T05:32:11Z`

## Runtime summary

```json
{
  "attach_abort_frame_count": 0,
  "attach_abort_state_broadcast": false,
  "attach_baseline_first": true,
  "attach_frame_type_prefix": [
    "snapshot",
    "ack",
    "output",
    "output",
    "output",
    "output",
    "output",
    "output"
  ],
  "attach_no_immediate_extra_state": true,
  "create_id": "lane-e2e-terminal",
  "create_idempotent_equal": true,
  "create_shell": {
    "args": [
      "-i"
    ],
    "name": "zsh",
    "path": "/bin/zsh"
  },
  "environment": {
    "cwd": "/private/tmp/dsh44-terminal-basic-lifecycle-host/workspace",
    "maxBufferedBytes": 2097152,
    "maxCols": 500,
    "maxInputBytes": 65536,
    "maxRows": 200,
    "scrollback": 1000
  },
  "exited_close_remaining": [
    "order-a",
    "order-c"
  ],
  "gap_error_seen": true,
  "input_ack_seen": true,
  "list_after_close_count": 0,
  "ordering_created": [
    "order-a",
    "order-b",
    "order-c"
  ],
  "ordering_list": [
    "order-a",
    "order-b",
    "order-c"
  ],
  "ordering_matches": true,
  "output_marker_seen": true,
  "postrestart_count": 0,
  "postrestart_terminals": [],
  "race_iterations": 16,
  "race_leak_count": 0,
  "race_leak_ids": [],
  "resize_ack_seen": true,
  "shell_order": [
    "zsh",
    "bash"
  ],
  "shell_order_matches_default_first": true,
  "shells": [
    {
      "args": [
        "-i"
      ],
      "name": "zsh",
      "path": "/bin/zsh"
    },
    {
      "args": [
        "-i"
      ],
      "name": "bash",
      "path": "/opt/homebrew/bin/bash"
    }
  ],
  "snapshot_seen": true
}
```

## Fixed fleet40 findings
- **shell discovery default-first ordering** — fixed: fleet40 D1. Candidate shells.rs:128-141 uses preferred-first Vec; runtime shell order: ["zsh", "bash"]
- **close waits pending user creation; close/create overlap cannot orphan** — fixed: fleet40 D2/TL-D1. controller.rs:344-399 tracks pending and 582-592 waits; runtime leaks=0
- **post-spawn cancellation failed-allocation cleanup** — fixed-static: fleet40 D3/TL-D2 main spawn-cancellation path. controller.rs:894-980 now creates TerminalRetention cleanup/allocation; user pending counted. Residual Agent capacity fragment is T44-3.
- **attach baseline frame ordering/no extra immediate state** — fixed: fleet40 D4. terminal.rs:235-257 broadcast_state before followers.insert; runtime prefix=["snapshot", "ack", "output", "output", "output", "output", "output", "output"]
- **session-owner disposal retains ownership after cleanup failure** — fixed-static: fleet40 TL-D3. controller.rs:726-801 now disposes first and removes owner only when errors are empty.
- **single scaled cursor presentation** — fixed-static: fleet40 TL-D8. candidate main.rs has one cursor_fill use at 15767-15833 and scaled terminal_cell_width/line_height; static grep found no inner second cursor.

## Current defects

### T44-1 — Abrupt attachment drop still clears controller without broadcasting control release

- Fleet40 overlap: residual (terminal-basic D5; partially changed because explicit detach now broadcasts)
- Severity/status: minor / runtime-confirmed
- Rust: rust/crates/api/terminal-controller/src/units/u004b/terminal.rs:831-844 Drop removes follower/controller but never calls broadcast_state; normal detach at 783-820 does broadcast. rust/crates/api/gateway/src/units/u001/stream_server.rs:455-464 cancels then aborts the pump on socket close, so the backend post-loop detach at rust/apps/web/src/backend.rs:3735-3748 is not guaranteed to run.
- Oracle: packages/api/terminal-controller/src/terminal.ts:111-121 finally always removes the follower, clears controller, broadcastState(), returns uplink, and joins input.
- Reproduction: Attach follower A, attach follower B (B takes input control), then abruptly close B's websocket/TCP carrier without a logical cancel. The mux aborts B's pump; A should receive the oracle-mandated state release frame but does not when Drop is the only cleanup path.

### T44-2 — Host terminal list/watch order remains nondeterministic HashMap iteration

- Fleet40 overlap: residual (terminal-basic D6 / terminal-lifecycle TL-D9)
- Severity/status: minor / static-exact
- Rust: rust/crates/api/terminal-controller/src/units/u004b/controller.rs:175-177 stores terminals in HashMap; list_from_owners at 1282-1298 collects unordered values and allocations.
- Oracle: packages/api/terminal-controller/src/index.ts:178-183 reads insertion-ordered JavaScript Map values.
- Reproduction: Create terminals order-a, order-b, order-c in one Session and inspect terminal/list or terminal/watch order.

### T44-3 — In-flight Agent terminal creations are still omitted from total Session terminal capacity

- Fleet40 overlap: changed/residual fragment of terminal-lifecycle TL-D2 (user-create pending and failed allocation cleanup are now fixed)
- Severity/status: major / static-exact
- Rust: open_for_agent records only owner.agent_pending at controller.rs:461-465 and allocate() never enters owner.pending for Agent creations; require_capacity at 852-867 counts terminals + user pending + allocations but not agent_pending.
- Oracle: packages/api/terminal-controller/src/index.ts:222-243 sends every Agent creation through allocate(); allocate publishes owner.pending at 413-432, and requireCapacity at 409-410 counts pending plus terminals plus allocations.
- Reproduction: With seven retained terminals (default maxTerminals=8), start two concurrent Agent terminal opens. Both can pass the total-capacity check before either commits because agent_pending is excluded, yielding nine retained terminals.

### T44-4 — Retry after terminal-list failure reuses the cached failure

- Fleet40 overlap: residual (terminal-lifecycle TL-D4)
- Severity/status: major / static-exact
- Rust: rust/crates/api/terminal-controller/src/units/u004c/model.rs:221-239 always calls inventory.read(false); inventory.rs:75-80 returns cached failure when refresh is false.
- Oracle: packages/api/terminal-controller/src/client/model.ts:128-134 computes retry from a non-idle phase and passes it to inventory.read(retry).
- Reproduction: Open/restore an existing-terminal tab while discovery fails, restore connectivity, then click Retry; the cached failure is returned instead of a fresh list request.

### T44-5 — New terminal after exit/closure opens an additional tab instead of replacing the ended tab

- Fleet40 overlap: residual (terminal-lifecycle TL-D5)
- Severity/status: major / static-exact
- Rust: rust/apps/dsh-gpui/src/main.rs:15728-15744 wires terminal-new-ended to open_terminal(None); open_terminal at 13433-13482 always mints a fresh content id/open_content tab and only replaces a guide.
- Oracle: packages/client/ui-sidebar-terminal/src/client/terminal.tsx:31-34 creates the New terminal action with openTab('terminal', { replaceTab: true }) and lines 53-64 use it for ended terminals.
- Reproduction: Type exit in a terminal, wait for Process exited, click New terminal; the corpse remains and an additional terminal tab accumulates.

### T44-6 — Missing-terminal empty state and in-place replacement action are absent from the GPUI body

- Fleet40 overlap: residual (terminal-lifecycle TL-D6)
- Severity/status: major / static-exact
- Rust: candidate main.rs has no missingTerminal/terminal-new-missing match (static-grep-checks.txt); missingTerminal is rendered only through the generic bottom error path at main.rs:15845-15858. The generic u168c empty state at view.rs:263-302 is not wired into main.rs.
- Oracle: packages/client/ui-sidebar-terminal/src/client/terminal.tsx:36-45 returns a centered icon, missingTerminal message, and New terminal button before rendering the screen.
- Reproduction: Restore or bind a sidebar tab to a terminal the Host no longer retains; observe a blank/normal terminal body plus bottom error rather than the dedicated empty state.

### T44-7 — Agent-terminal roster removal bypasses close-handler cleanup and leaves client attachments mounted

- Fleet40 overlap: residual (terminal-lifecycle TL-D7)
- Severity/status: major / static-exact
- Rust: rust/apps/dsh-gpui/src/main.rs:14022-14029 directly closes layout rows and removes views/presentations/scrolls; it never invokes the terminal close service or TerminalPresentation::unmount (terminal.rs:251-267).
- Oracle: packages/client/ui-sidebar-terminal/src/client/index.ts:116-125 closes ended agent tabs through sidebarRight.closeIn; ui-sidebar-right service.ts:453-464 invokes the registered close handler, and ui-sidebar-terminal/index.ts:76-78 routes it to webTerminals.close.
- Reproduction: Let an Agent-controlled terminal leave the roster while its sidebar tab exists; the tab disappears but the mounted TerminalView attachment/detach ownership is dropped without being called.

## Pass/fail matrix

| Surface | Result | Evidence |
|---|---|---|
| binary freshness | pass | sha256 values in binary-sha256.txt match build-manifest-copy.json exactly; candidate_commit/validation_head are correct |
| terminal/environment limits | pass-runtime | {"cwd": "/private/tmp/dsh44-terminal-basic-lifecycle-host/workspace", "maxInputBytes": 65536, "maxBufferedBytes": 2097152, "maxCols": 500, "maxRows": 200, "scrollback": 1000} |
| shell discovery content and default-first order | pass-runtime | [{"path": "/bin/zsh", "args": ["-i"], "name": "zsh"}, {"path": "/opt/homebrew/bin/bash", "args": ["-i"], "name": "bash"}] |
| terminal/create and same-id idempotency | pass-runtime | {"create_id": "lane-e2e-terminal", "create_shell": {"path": "/bin/zsh", "args": ["-i"], "name": "zsh"}, "create_idempotent_equal": true} |
| attach baseline ordering | pass-runtime | ["snapshot", "ack", "output", "output", "output", "output", "output", "output"] |
| typed input ack and end-to-end output | pass-runtime | {"input_ack_seen": true, "output_marker_seen": true} |
| resize ack and sequence-gap rejection | pass-runtime | {"resize_ack_seen": true, "gap_error_seen": true} |
| explicit close/idempotent close/list cleanup | pass-runtime | list_after_close_count=0 |
| exited terminal close cleanup | pass-runtime | remaining_ids=["order-a", "order-c"]; exited-close-probe absent |
| host restart inventory cleanup | pass-runtime | postrestart_count=0 |
| close/create overlap cleanup | pass-runtime | leaks=0 ids=[] |
| deterministic insertion-ordered terminal list | fail-static | T44-2 created=["order-a", "order-b", "order-c"] listed=["order-a", "order-b", "order-c"]; this runtime sample coincidentally matched, but candidate still uses unordered HashMap values rather than insertion order |
| attachment drop release broadcast | fail-runtime | T44-1 state_broadcast=false |
| agent creation total-capacity accounting | fail-static | T44-3 |
| retry after terminal-list failure | fail-static | T44-4 |
| ended terminal replacement action | fail-static | T44-5 |
| missing terminal empty state | fail-static | T44-6 |
| agent roster removal cleanup | fail-static | T44-7 |
| sidebar English copy keys | pass-static | u168c/locales.rs EN entries match oracle locales.ts:32-52 for lifecycle/presentation strings |
| single scaled cursor presentation | pass-static | fixed; no residual defect |

## Commands and artifacts

Exact commands are in `commands.log`; exact source excerpts in `static-source-extracts.txt`; runtime scripts are `host_supervisor.py`, `probe_basic.py`, `probe_attach_abort.py`, and `probe_lifecycle.py`. Runtime JSONL files are machine-readable evidence. No product source was edited, no branch switched, no commit/push/PR performed.
