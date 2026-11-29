# terminal-basic-lifecycle-residual validation evidence
- Candidate: `94dca89161d346718661593dcac0d0b06be36273`; source read via `git show` at that exact commit.
- Oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.
- Binary manifest: built `2026-11-29T06:01:22.763363+00:00`; sha256/size/mtime verification is `binary-verification.json`.
- Runtime: not launched; the mandated shared lock remained owned by other fleet lanes (`logs/runtime-lock-wait.jsonl`). Fail is established by exact static evidence, so no stale binary was used.

## Runtime timeline

- runtime script started: `2026-11-29T06:05:13Z`
- runtime wait abandoned: `2026-11-29T06:13:51Z`

## Runtime summary

```json
{}
```

## Fixed/unchanged-passing findings
- **shell discovery default-first ordering** — fixed-static; runtime unavailable/inconclusive: fleet44 D1 remained fixed. shells.rs:122-141 uses preferred-first Vec; runtime shell order: null
- **Host close waits pending user creation; direct close/create overlap cannot orphan** — fixed-static; runtime unavailable/inconclusive: controller.rs:344-399 tracks user pending creation and 582-592 waits; runtime leaks=null. Separate client-model close ordering remains T45-9.
- **post-spawn cancellation failed-allocation cleanup** — fixed-static: controller.rs:894-980 creates TerminalRetention cleanup/allocation; user pending counted. Residual Agent capacity fragment is T45-3.
- **attach baseline frame ordering/no extra immediate state** — fixed-static; runtime unavailable/inconclusive: terminal.rs:235-257 broadcasts existing-follower state before inserting the new follower; runtime prefix=null
- **session-owner disposal retains ownership after cleanup failure** — fixed-static: controller.rs disposal path remains unchanged from fleet44 and removes owner only after successful cleanup.
- **single scaled cursor presentation** — fixed-static: exact-candidate grep finds cursor_fill only at main.rs:15928 and 15993; no inner second cursor use.

## Current defects

### T45-1 — Abrupt attachment drop clears controller without broadcasting control release

- Fleet44 overlap: residual (T44-1; same behavior as STS-007)
- Severity/status: minor / static-exact
- Rust: rust/crates/api/terminal-controller/src/units/u004b/terminal.rs:831-844 Drop removes the follower and clears controller but never calls broadcast_state; explicit detach at 783-820 does broadcast. rust/crates/api/gateway/src/units/u001/stream_server.rs:455-464 cancels/fails streams and aborts done on socket close, so the post-loop detach in rust/apps/web/src/backend.rs:3735-3748 is not guaranteed to run.
- Oracle: packages/api/terminal-controller/src/terminal.ts:111-121 finally removes the follower, clears controller, calls broadcastState(), returns the uplink, and joins input.
- Reproduction: Attach follower A, attach follower B so B owns input, then abruptly close B's websocket/TCP carrier without a logical cancel. A must receive a state frame showing writable/control released; the Drop-only path publishes none.

### T45-2 — Host terminal list/watch order remains nondeterministic HashMap iteration

- Fleet44 overlap: residual (T44-2)
- Severity/status: minor / static-exact
- Rust: rust/crates/api/terminal-controller/src/units/u004b/controller.rs:175-177 stores terminals/pending/allocations in HashMap; list_from_owners at 1270-1298 collects unordered HashMap values.
- Oracle: packages/api/terminal-controller/src/index.ts:178-183 reads insertion-ordered JavaScript Map values.
- Reproduction: Create terminals order-a, order-b, order-c in one Session and inspect terminal/list or terminal/watch ordering across processes or hash seeds.

### T45-3 — In-flight Agent terminal creations are omitted from total Session terminal capacity

- Fleet44 overlap: residual (T44-3; user-create pending accounting remains fixed)
- Severity/status: major / static-exact
- Rust: open_for_agent records only owner.agent_pending at controller.rs:461-465; allocate() at 876-1044 never enters owner.pending, while require_capacity at 852-867 counts terminals + user pending + allocations but not agent_pending.
- Oracle: packages/api/terminal-controller/src/index.ts:222-243 sends Agent creation through allocate(); allocate publishes owner.pending at 413-432 and requireCapacity counts it at 409-410.
- Reproduction: With seven retained terminals at the default maxTerminals=8, start two concurrent Agent terminal opens. Both pass the total-capacity check before either commits because agent_pending is excluded, allowing nine retained terminals.

### T45-4 — Retry after terminal-list failure reuses the cached failure

- Fleet44 overlap: residual (T44-4)
- Severity/status: major / static-exact
- Rust: rust/crates/api/terminal-controller/src/units/u004c/model.rs:221-239 always calls inventory.read(false); inventory.rs:69-80 returns the cached failure when refresh is false.
- Oracle: packages/api/terminal-controller/src/client/model.ts:124-134 computes retry from a non-idle phase and passes it to inventory.read(retry).
- Reproduction: Open/restore an existing-terminal tab while discovery fails, restore connectivity, then click Retry; the cached failure is returned instead of a fresh list request.

### T45-5 — New terminal after exit/closure opens an additional tab instead of replacing the ended tab

- Fleet44 overlap: residual (T44-5)
- Severity/status: major / static-exact
- Rust: rust/apps/dsh-gpui/src/main.rs:15889-15905 wires terminal-new-ended to open_terminal(None); open_terminal at 13594-13643 always mints a fresh content id/open_content tab and only replaces a guide.
- Oracle: packages/client/ui-sidebar-terminal/src/client/terminal.tsx:31-34 creates New terminal with openTab('terminal', { replaceTab: true }); lines 53-64 use it for ended terminals.
- Reproduction: Type exit in a terminal, wait for Process exited, click New terminal; the corpse remains and an additional terminal tab accumulates.

### T45-6 — Missing-terminal empty state and in-place replacement action are absent from the integrated GPUI body

- Fleet44 overlap: residual (T44-6; same behavior as RSP-003)
- Severity/status: major / static-exact
- Rust: Exact-candidate grep finds no missingTerminal, terminal-new-missing, or TerminalBodyView use in rust/apps/dsh-gpui/src/main.rs. The integrated body renders the issue only through the generic bottom error path at main.rs:16006-16019; the oracle-like unused state exists in u168c/view.rs:295-338.
- Oracle: packages/client/ui-sidebar-terminal/src/client/terminal.tsx:31-45 returns centered artwork, missingTerminal copy, and a primary New terminal button before rendering the screen.
- Reproduction: Restore or bind a sidebar tab to a terminal the Host no longer retains; the integrated body falls through to normal/blank screen plus footer error rather than the dedicated recovery empty state.

### T45-7 — Agent-terminal roster removal bypasses close-handler cleanup and leaves client attachments mounted

- Fleet44 overlap: residual (T44-7)
- Severity/status: major / static-exact
- Rust: rust/apps/dsh-gpui/src/main.rs:14183-14190 directly closes layout rows and removes views/presentations/scrolls; it never invokes the terminal close service or TerminalPresentation::unmount (rust/apps/dsh-gpui/src/terminal.rs:251-267).
- Oracle: packages/client/ui-sidebar-terminal/src/client/index.ts:116-125 closes ended Agent tabs through sidebarRight.closeIn; ui-sidebar-right service.ts:453-464 invokes the registered close handler, and ui-sidebar-terminal/index.ts:76-78 routes it to webTerminals.close.
- Reproduction: Let an Agent-controlled terminal leave the roster while its sidebar tab exists; the tab disappears but the mounted TerminalView attachment/detach ownership is dropped without being called.

### T45-8 — Fresh terminal creation can mount read-only because refresh/connect work is not coalesced like the oracle

- Fleet44 overlap: residual (fleet44 right-sidebar TERM-001 cross-lane overlap)
- Severity/status: major / static-exact; fleet44 runtime symptom still applicable
- Rust: rust/crates/api/terminal-controller/src/units/u004c/client.rs:152-155 starts refresh when the model is created and model.rs:164-180 can start it again at mount. model.rs:189-264 has no creation/loading promise join; adopt/connect at 303-370 can therefore run duplicate attachment generations.
- Oracle: packages/api/terminal-controller/src/client/model.ts:124-134 returns the existing creation/loading promise before starting refresh, so factory-driven and mount-driven startup share one operation; terminal.ts:96-101 gives each new attachment input control.
- Reproduction: Open a fresh terminal from the shell menu or shortcut in the integrated native shell. Fleet44 runtime observed “This view is read-only. Take control” before typing; the implicated startup code is byte-for-byte behaviorally unchanged at this candidate.

### T45-9 — Client close does not await in-flight creation before remote.close

- Fleet44 overlap: residual (fleet44 sync-terminal-settings STS-005 cross-lane overlap)
- Severity/status: major / static-exact
- Rust: rust/crates/api/terminal-controller/src/units/u004c/model.rs:692-721 closes after only close_lock, detach, and remote.close; it never awaits the in-flight refresh/create operation.
- Oracle: packages/api/terminal-controller/src/client/model.ts:308-320 explicitly awaits this.creation before remote.close because even a refused or lost creation response may leave an allocation to close.
- Reproduction: Start terminal creation on a slow Host/shell and close the tab before creation settles. The close can become a missing/no-op close, after which create commits and leaves an orphaned terminal.

### T45-10 — Client dispose returns without attachment/stream/input cleanup quiescence

- Fleet44 overlap: residual (fleet44 sync-terminal-settings STS-006 cross-lane overlap)
- Severity/status: major / static-exact
- Rust: rust/crates/api/terminal-controller/src/units/u004c/model.rs:723-762 aborts lifetime/attachments and returns; no detached-cleanup collection is tracked or awaited.
- Oracle: packages/api/terminal-controller/src/client/model.ts:327-343 tracks each detached stream cleanup in detaching and dispose() awaits Promise.all(this.detaching).
- Reproduction: Mount a terminal with slow input/render or detach during output, then dispose the view/plugin. Dispose returns after cancellation signals rather than after active and previously detached stream iterators close.

### T45-11 — Integrated terminal keyboard/paste encoding remains simplified and does not use the xterm parity implementation

- Fleet44 overlap: new (not a fleet44 defect row; underlying input gap predates fleet44 and central028 parity helper is still unwired)
- Severity/status: major / static-exact
- Rust: rust/apps/dsh-gpui/src/main.rs:14058-14105 hard-codes a small key table: Shift+Tab still sends TAB and modified arrows/function keys are not xterm sequences; paste sends raw clipboard text. Exact-candidate grep finds no evaluate_terminal_key/terminal_paste_data use in main.rs even though u168c/input.rs:184-235 and 340-370 now implement those semantics.
- Oracle: packages/client/ui-sidebar-terminal/src/client/terminal.tsx:102-108 constructs xterm.js and lines 119-121 forward xterm-encoded onData to model.write, so xterm owns standard modified-key and paste encoding.
- Reproduction: Focus a terminal and press Shift+Tab or a modified arrow in an application that reads key input. Oracle xterm emits the modified escape sequence; integrated GPUI sends the unmodified key. Paste into a bracketed-paste application likewise lacks the bracketed-paste wrapper.

### T45-12 — Terminal output remains non-selectable/non-copyable in the integrated sidebar despite the selection implementation

- Fleet44 overlap: new (not a fleet44 defect row; central028 selection parity helper landed but is still unwired)
- Severity/status: major / static-exact
- Rust: rust/apps/dsh-gpui/src/main.rs:15930-16004 renders rows as static styled text and installs only key-down plus mouse-down focus handlers; exact-candidate grep finds no terminal_selection_text/terminal_cell_in_selection/terminal_word_selection use outside u168c tests. u168c/selection.rs:130-175 implements extraction but nothing consumes it.
- Oracle: packages/client/ui-sidebar-terminal/src/client/terminal.tsx:102-108 embeds xterm.js in the terminal surface; xterm provides pointer selection/copy behavior on the rendered terminal.
- Reproduction: Drag across terminal output in the native sidebar and attempt to copy a range. There is no integrated selection model or mouse-drag lifecycle; oracle xterm selects the range.

## Pass/fail matrix

| Surface | Result | Evidence |
|---|---|---|
| binary freshness | pass | sha256, size, and mtime epoch in binary-verification.json match /Users/devin/dsh-fleet45-runtime/build-manifest.json; candidate_commit/validation_head are exact |
| terminal/environment limits | not-run | null |
| shell discovery content and default-first order | pass-static/not-runtime | null |
| terminal/create and same-id idempotency | not-run/inconclusive | {"create_id": null, "create_shell": null, "create_idempotent_equal": null} |
| attach baseline ordering | not-run/inconclusive | null |
| typed input ack and end-to-end output | not-run/inconclusive | {"input_ack_seen": null, "output_marker_seen": null} |
| resize ack and sequence-gap rejection | not-run/inconclusive | {"resize_ack_seen": null, "gap_error_seen": null} |
| explicit close/idempotent close/list cleanup | not-run/inconclusive | list_after_close_count=null |
| exited terminal close cleanup | not-run/inconclusive | remaining_ids=null |
| host restart inventory cleanup | not-run/inconclusive | postrestart_count=null |
| direct Host close/create overlap cleanup | not-run/inconclusive | leaks=null ids=null |
| deterministic insertion-ordered terminal list | fail-static | T45-2 created=null listed=null; implementation remains unordered HashMap values |
| attachment drop release broadcast | fail-static | T45-1 state_broadcast=null |
| agent creation total-capacity accounting | fail-static | T45-3 |
| retry after terminal-list failure | fail-static | T45-4 |
| ended terminal replacement action | fail-static | T45-5 |
| missing terminal empty state | fail-static | T45-6 |
| agent roster removal cleanup | fail-static | T45-7 |
| fresh terminal initial writability | fail-static | T45-8 |
| client close/create ordering | fail-static | T45-9 |
| dispose cleanup quiescence | fail-static | T45-10 |
| keyboard/paste xterm encoding | fail-static | T45-11 |
| terminal output selection/copy | fail-static | T45-12 |
| sidebar English copy keys | pass-static | u168c/locales.rs EN entries match oracle locales.ts for lifecycle/presentation strings inspected |
| single scaled cursor presentation | pass-static | fixed; no residual defect |

## Commands and artifacts

Exact commands are in `commands.log`; exact source excerpts are in `static-source-extracts.txt`, `static-carrier-and-empty-state-extracts.txt`, `oracle-source-extracts.txt`, and grep/diff evidence files. Runtime scripts are `host_supervisor.py`, `probe_basic.py`, `probe_attach_abort.py`, and `probe_lifecycle.py`. Runtime JSONL files are machine-readable evidence when present. No product source was edited, no branch switched, no commit/push/PR performed.
