# terminal-basic-lifecycle-residual — fleet60 exact-candidate validation

- Candidate: `d6e23593aa48c69ef4e823a842eaddb61d2ad200`
- Prior complete baseline: fleet58 `725e33f29b3c3e336fa9aade145c7de68d95701b` (used only as prior evidence/metadata; all current conclusions were rechecked)
- Oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`
- Generated: `2026-11-29T15:44:23.299828Z`
- Verdict: **fail** — 12 residual defects; one fleet58 shell-ordering defect is fixed.

## Runtime freshness and serialization

- Binary built at: `2026-11-29T15:20:18.665153+00:00`; manifest exact candidate: `True`; sha256 all match: `True`; verified at `2026-11-29T15:28:44.997271Z`.
- Host launch requested/ready: `2026-11-29T15:43:31Z` / `2026-11-29T15:43:34Z`; restart host: `2026-11-29T15:43:48Z` / `2026-11-29T15:43:50Z`.
- Runtime lock: acquired `2026-11-29T15:43:30Z`, released `2026-11-29T15:43:53Z`; probe exits `{'basic': 0, 'attach_abort': 0, 'lifecycle_main': 0, 'postrestart': 0}`.
- Screenshot time: `None`; disposition: not-run: native sidebar defects are exact static integration absences; lifecycle/input/output runtime used the verified dsh Host wire binary.

## Exact candidate delta relevant to this lane

- `rust/crates/api/terminal-controller/src/units/u004b/shells.rs` changed from fleet58: `BTreeMap` sorting removed; discovery now preserves preferred/default first and candidate order (`terminal-diff-fleet58-to-candidate.txt`).
- `rust/apps/web/src/terminal.rs` changed from fleet58: nonempty `SHELL` remains preferred and missing/empty `SHELL` now falls back to the account login shell, matching oracle `packages/subprocess/subprocess-local/src/index.ts:294-298` (`login-shell-oracle-comparison.txt`).
- `rust/apps/dsh-gpui/src/main.rs` and `rust/apps/web/src/backend.rs` changed for other fleet60 surfaces, but all six integrated terminal functions and all nine backend terminal RPC functions are byte-identical after line shifts (`gpui-terminal-function-stability.json`, `backend-terminal-function-stability.json`).
- All other terminal controller client/host files, `rust/apps/dsh-gpui/src/terminal.rs`, and sidebar terminal locales are byte-identical to fleet58 (`terminal-file-stability.json`).

## Runtime observations

- Shells: `['zsh', 'bash']` / `['/bin/zsh', '/opt/homebrew/bin/bash']`; created shell `zsh` at `/bin/zsh`.
- Create idempotency: `True`; attach writable snapshot: `True`.
- Typed input ack sequence `1`; end-to-end output marker seen `True` at sequence `9`.
- Resize ack sequence `2`; sequence-gap error frames `1`.
- List count after explicit close `0`; exited-close remaining ids `['order-a', 'order-c']`.
- Ordering probe created `['order-a', 'order-b', 'order-c']` and listed `['order-a', 'order-c', 'order-b']` (matches `False`).
- Abrupt attachment carrier close broadcast: state_broadcast `False`, frame_count `0`.
- Close/create overlap: `16` iterations, leak_count `0`, close-before-create responses `3`.
- SIGTERM/restart: host alive after wait `False`, direct child survivors `0`, postrestart inventory count `0`.

## Fixed since fleet58

### T53-1 — Shell discovery default-first/candidate ordering

- Classification: **fixed**.
- Rust exact-candidate evidence: rust/crates/api/terminal-controller/src/units/u004b/shells.rs:128-141 now starts shells with vec![preferred], uses HashSet only for duplicate detection, pushes candidates in input order, and no longer contains BTreeMap/into_values().
- Oracle evidence: packages/api/terminal-controller/src/shells.ts:48-76 documents default first and returns insertion-ordered JavaScript Map values.
- Runtime evidence: terminal/shells order ['zsh', 'bash']; terminal/create selected zsh at /bin/zsh

## Residual defects at exact candidate

### T45-1 — Abrupt attachment drop clears controller without broadcasting control release

- fleet45 overlap classification: **residual**; fleet58 status: **residual**; fleet60 status: **residual**; severity `minor`; evidence `static-exact+runtime-correlated`.
- Rust exact-candidate evidence: rust/crates/api/terminal-controller/src/units/u004b/terminal.rs:835-848 Drop removes the follower and clears controller without broadcast_state; explicit detach at 787-823 broadcasts. rust/apps/web/src/backend.rs:3725-3739 places detach after the stream loop, while rust/crates/api/gateway/src/units/u001/stream_server.rs:455-464 cancels/fails streams and aborts done on socket close.
- Oracle evidence: packages/api/terminal-controller/src/terminal.ts:108-120 finally removes the follower, clears controller, broadcasts state, returns uplink, and joins input.
- Reproduction: Attach follower A then follower B; abruptly close B TCP/WebSocket carrier without logical cancel. A must receive state showing control released, but the Drop-only path publishes none.
- Current-candidate verification: Exact candidate d6e23593aa48c69ef4e823a842eaddb61d2ad200 was inspected with git show, not the mutable checkout. controller/terminal/model/client/inventory, rust/apps/dsh-gpui/src/terminal.rs, and ui-sidebar-terminal locales are byte-identical to fleet58; the six integrated GPUI terminal lifecycle/input/roster functions and all nine backend terminal RPC functions are byte-identical after line shifts. Mechanical check drop_release_broadcast_absent defect_present=True at the exact candidate; oracle mechanical checks all pass at 4b399c39a6d1479cd84ca591b4d7c88e24d38a96.
- Runtime correlation: Fresh runtime abruptly closed the controlling attachment carrier; follower observed state_broadcast=False with frame_count=0 on the verified d6e2359 binary.

### T45-2 — Host terminal list/watch order remains nondeterministic HashMap iteration

- fleet45 overlap classification: **residual**; fleet58 status: **residual**; fleet60 status: **residual**; severity `minor`; evidence `static-exact+runtime-correlated`.
- Rust exact-candidate evidence: rust/crates/api/terminal-controller/src/units/u004b/controller.rs:137-143 stores terminals/pending/allocations in HashMap; list_from_owners at 1330-1357 collects unordered HashMap values.
- Oracle evidence: packages/api/terminal-controller/src/index.ts:178-183 reads insertion-ordered JavaScript Map values.
- Reproduction: Create terminals order-a, order-b, order-c and compare terminal/list or terminal/watch order across processes or hash seeds.
- Current-candidate verification: Exact candidate d6e23593aa48c69ef4e823a842eaddb61d2ad200 was inspected with git show, not the mutable checkout. controller/terminal/model/client/inventory, rust/apps/dsh-gpui/src/terminal.rs, and ui-sidebar-terminal locales are byte-identical to fleet58; the six integrated GPUI terminal lifecycle/input/roster functions and all nine backend terminal RPC functions are byte-identical after line shifts. Mechanical check host_hashmap_order defect_present=True at the exact candidate; oracle mechanical checks all pass at 4b399c39a6d1479cd84ca591b4d7c88e24d38a96.
- Runtime correlation: Fresh runtime created ['order-a', 'order-b', 'order-c'] but terminal/list returned ['order-a', 'order-c', 'order-b'] (matches=False) on the verified d6e2359 binary.

### T45-3 — Agent terminal capacity check remains non-atomic across concurrent opens

- fleet45 overlap classification: **residual**; fleet58 status: **residual**; fleet60 status: **residual**; severity `major`; evidence `static-exact`.
- Rust exact-candidate evidence: rust/crates/api/terminal-controller/src/units/u004b/controller.rs:428-478 calls require_capacity, scans Agent control, inserts agent_pending at 470-474, and only then calls begin_pending at 478 (pending insertion at 1010-1017). The user-create allocation_lock at 379 is not taken in open_for_agent, so no single mutex covers the composite check-plus-reservation. Rust tasks run on a multi-threaded runtime, so two Agent opens (or Agent/user overlap) can both pass capacity before either reservation. require_capacity at 869-895 counts already published pending rows, but that does not close the race.
- Oracle evidence: packages/api/terminal-controller/src/index.ts:222-243 performs the capacity/control scan and agentPending.add without interleaving in the single-threaded JavaScript runtime; allocate at 409-432 publishes owner.pending before the first allocation await.
- Reproduction: With seven retained terminals at maxTerminals=8, start two concurrent Agent terminal opens before either publishes pending. Both can pass the capacity check and commit nine terminals.
- Current-candidate verification: Exact candidate d6e23593aa48c69ef4e823a842eaddb61d2ad200 was inspected with git show, not the mutable checkout. controller/terminal/model/client/inventory, rust/apps/dsh-gpui/src/terminal.rs, and ui-sidebar-terminal locales are byte-identical to fleet58; the six integrated GPUI terminal lifecycle/input/roster functions and all nine backend terminal RPC functions are byte-identical after line shifts. Mechanical check capacity_atomicity defect_present=True at the exact candidate; oracle mechanical checks all pass at 4b399c39a6d1479cd84ca591b4d7c88e24d38a96.

### T52-13 — Host terminal/watch listeners are never removed after cancellation

- fleet45 overlap classification: **residual**; fleet58 status: **residual**; fleet60 status: **residual**; severity `minor`; evidence `static-exact`.
- Rust exact-candidate evidence: rust/crates/api/terminal-controller/src/units/u004b/controller.rs:649-687 pushes every watch listener into owner rosters and the spawned task exits on cancellation, but no finally/removal path deletes the listener or empty roster entry.
- Oracle evidence: packages/api/terminal-controller/src/index.ts:278-301 uses try/finally to remove the abort listener, delete the roster listener, and delete the empty roster set.
- Reproduction: Open and cancel terminal/watch repeatedly, then create or update terminals. The Host owner roster vector retains every cancelled listener and keeps notifying stale Arc<Notify> entries, growing memory/work with watch count.
- Current-candidate verification: Exact candidate d6e23593aa48c69ef4e823a842eaddb61d2ad200 was inspected with git show, not the mutable checkout. controller/terminal/model/client/inventory, rust/apps/dsh-gpui/src/terminal.rs, and ui-sidebar-terminal locales are byte-identical to fleet58; the six integrated GPUI terminal lifecycle/input/roster functions and all nine backend terminal RPC functions are byte-identical after line shifts. Mechanical check watch_listener_cleanup_absent defect_present=True at the exact candidate; oracle mechanical checks all pass at 4b399c39a6d1479cd84ca591b4d7c88e24d38a96.

### T45-4 — Retry after terminal-list failure reuses the cached failure

- fleet45 overlap classification: **residual**; fleet58 status: **residual**; fleet60 status: **residual**; severity `major`; evidence `static-exact`.
- Rust exact-candidate evidence: rust/crates/api/terminal-controller/src/units/u004c/model.rs:188-239 has no retry computation and always calls inventory.read(false); inventory.rs:68-80 returns cached failure when refresh is false.
- Oracle evidence: packages/api/terminal-controller/src/client/model.ts:124-134 computes retry from a non-idle phase and passes it to inventory.read(retry).
- Reproduction: Restore an existing terminal while discovery fails, restore connectivity, then click Retry; the cached failure is returned instead of a fresh list request.
- Current-candidate verification: Exact candidate d6e23593aa48c69ef4e823a842eaddb61d2ad200 was inspected with git show, not the mutable checkout. controller/terminal/model/client/inventory, rust/apps/dsh-gpui/src/terminal.rs, and ui-sidebar-terminal locales are byte-identical to fleet58; the six integrated GPUI terminal lifecycle/input/roster functions and all nine backend terminal RPC functions are byte-identical after line shifts. Mechanical check client_retry_cached_failure defect_present=True at the exact candidate; oracle mechanical checks all pass at 4b399c39a6d1479cd84ca591b4d7c88e24d38a96.

### T45-5 — New terminal after exit/closure opens an additional tab instead of replacing the ended tab

- fleet45 overlap classification: **residual**; fleet58 status: **residual**; fleet60 status: **residual**; severity `major`; evidence `static-exact`.
- Rust exact-candidate evidence: rust/apps/dsh-gpui/src/main.rs:16066-16080 wires terminal-new-ended to open_terminal(None); open_terminal at 13662-13711 always mints a fresh content id/open_content tab and only replaces a guide.
- Oracle evidence: packages/client/ui-sidebar-terminal/src/client/terminal.tsx:31-34 creates New terminal with openTab(..., replaceTab: true); lines 53-64 use it for ended terminals.
- Reproduction: Type exit in a terminal, wait for Process exited, click New terminal; the corpse remains and another terminal tab opens.
- Current-candidate verification: Exact candidate d6e23593aa48c69ef4e823a842eaddb61d2ad200 was inspected with git show, not the mutable checkout. controller/terminal/model/client/inventory, rust/apps/dsh-gpui/src/terminal.rs, and ui-sidebar-terminal locales are byte-identical to fleet58; the six integrated GPUI terminal lifecycle/input/roster functions and all nine backend terminal RPC functions are byte-identical after line shifts. Mechanical check new_terminal_does_not_replace_ended defect_present=True at the exact candidate; oracle mechanical checks all pass at 4b399c39a6d1479cd84ca591b4d7c88e24d38a96.

### T45-6 — Missing-terminal empty state and in-place replacement action are absent from the integrated GPUI body

- fleet45 overlap classification: **residual**; fleet58 status: **residual**; fleet60 status: **residual**; severity `major`; evidence `static-exact`.
- Rust exact-candidate evidence: Exact-candidate grep finds no missingTerminal, terminal-new-missing, or TerminalBodyView use in rust/apps/dsh-gpui/src/main.rs. The integrated body renders issue only through the generic bottom error path at main.rs:16183-16193.
- Oracle evidence: packages/client/ui-sidebar-terminal/src/client/terminal.tsx:31-45 returns centered artwork, missingTerminal copy, and a primary New terminal button before rendering the screen.
- Reproduction: Bind/restore a sidebar tab to a terminal the Host no longer retains; the integrated body falls through to blank/normal screen plus footer error instead of the dedicated recovery empty state.
- Current-candidate verification: Exact candidate d6e23593aa48c69ef4e823a842eaddb61d2ad200 was inspected with git show, not the mutable checkout. controller/terminal/model/client/inventory, rust/apps/dsh-gpui/src/terminal.rs, and ui-sidebar-terminal locales are byte-identical to fleet58; the six integrated GPUI terminal lifecycle/input/roster functions and all nine backend terminal RPC functions are byte-identical after line shifts. Mechanical check missing_terminal_empty_state_absent defect_present=True at the exact candidate; oracle mechanical checks all pass at 4b399c39a6d1479cd84ca591b4d7c88e24d38a96.

### T45-7 — Agent-terminal roster removal bypasses close-handler cleanup and leaves client attachments mounted

- fleet45 overlap classification: **residual**; fleet58 status: **residual**; fleet60 status: **residual**; severity `major`; evidence `static-exact`.
- Rust exact-candidate evidence: rust/apps/dsh-gpui/src/main.rs:14323-14354 directly closes layout rows and removes views/presentations/scrolls; it never invokes the terminal close service or TerminalPresentation::unmount (rust/apps/dsh-gpui/src/terminal.rs:262-266).
- Oracle evidence: packages/client/ui-sidebar-terminal/src/client/index.ts:113-125 closes ended Agent tabs through sidebarRight.closeIn; ui-sidebar-right service.ts:453-464 invokes the registered close handler, and ui-sidebar-terminal/index.ts:76-78 routes it to webTerminals.close.
- Reproduction: Let an Agent-controlled terminal leave the roster while its sidebar tab exists; the tab disappears but the mounted TerminalView attachment/detach ownership is dropped without being called.
- Current-candidate verification: Exact candidate d6e23593aa48c69ef4e823a842eaddb61d2ad200 was inspected with git show, not the mutable checkout. controller/terminal/model/client/inventory, rust/apps/dsh-gpui/src/terminal.rs, and ui-sidebar-terminal locales are byte-identical to fleet58; the six integrated GPUI terminal lifecycle/input/roster functions and all nine backend terminal RPC functions are byte-identical after line shifts. Mechanical check agent_roster_removal_bypasses_close_handler defect_present=True at the exact candidate; oracle mechanical checks all pass at 4b399c39a6d1479cd84ca591b4d7c88e24d38a96.

### T45-8 — Fresh terminal startup work is serialized rather than coalesced, so duplicate adopt/connect generations remain possible

- fleet45 overlap classification: **residual**; fleet58 status: **residual**; fleet60 status: **residual**; severity `major`; evidence `static-exact`.
- Rust exact-candidate evidence: rust/crates/api/terminal-controller/src/units/u004c/client.rs:157-160 starts refresh when the model is created and model.rs:164-180 can start it again at mount. TerminalView has no creation/loading future fields (model.rs:105-126); refresh only takes operation_lock at 188-265, so the second call reruns after the first and adopt at 303-335 can spawn duplicate retain/connect generations.
- Oracle evidence: packages/api/terminal-controller/src/client/index.ts:112-117 also starts refresh at creation, but model.ts:124-134 returns an existing creation/loading promise before starting another operation, making factory and mount startup share one operation.
- Reproduction: Open a fresh terminal from the shell menu or shortcut. Factory-driven and mount-driven refresh overlap; after the serialized second refresh, duplicate retain/connect generations can interleave and leave the visible attachment read-only.
- Current-candidate verification: Exact candidate d6e23593aa48c69ef4e823a842eaddb61d2ad200 was inspected with git show, not the mutable checkout. controller/terminal/model/client/inventory, rust/apps/dsh-gpui/src/terminal.rs, and ui-sidebar-terminal locales are byte-identical to fleet58; the six integrated GPUI terminal lifecycle/input/roster functions and all nine backend terminal RPC functions are byte-identical after line shifts. Mechanical check fresh_startup_coalescing_absent defect_present=True at the exact candidate; oracle mechanical checks all pass at 4b399c39a6d1479cd84ca591b4d7c88e24d38a96.

### T45-10 — Client dispose returns without attachment/stream/input cleanup quiescence

- fleet45 overlap classification: **residual**; fleet58 status: **residual**; fleet60 status: **residual**; severity `major`; evidence `static-exact`.
- Rust exact-candidate evidence: rust/crates/api/terminal-controller/src/units/u004c/model.rs:727-766 aborts lifetime/attachments/tasks and returns; no detached-cleanup collection is tracked or awaited.
- Oracle evidence: packages/api/terminal-controller/src/client/model.ts:327-343 tracks each detached stream cleanup in detaching and dispose() awaits Promise.all(this.detaching).
- Reproduction: Mount a terminal with slow input/render or detach during output, then dispose the view/plugin. Dispose returns after cancellation signals rather than after active and detached stream iterators close.
- Current-candidate verification: Exact candidate d6e23593aa48c69ef4e823a842eaddb61d2ad200 was inspected with git show, not the mutable checkout. model.rs is byte-identical to fleet58; lines 727-766 abort lifetime/connections/attachments/tasks and return without tracking or awaiting detached stream cleanup. Oracle mechanical checks all pass at 4b399c39a6d1479cd84ca591b4d7c88e24d38a96.

### T45-11 — Integrated terminal keyboard/paste encoding remains simplified and does not use the xterm parity implementation

- fleet45 overlap classification: **residual**; fleet58 status: **residual**; fleet60 status: **residual**; severity `major`; evidence `static-exact`.
- Rust exact-candidate evidence: rust/apps/dsh-gpui/src/main.rs:14221-14268 hard-codes a small key table: Shift+Tab still sends TAB, modified arrows/function keys are absent, and paste writes raw clipboard text. Exact-candidate grep finds no evaluate_terminal_key or terminal_paste_data use in main.rs even though u168c exports them.
- Oracle evidence: packages/client/ui-sidebar-terminal/src/client/terminal.tsx:100-121 constructs xterm.js and forwards xterm-encoded onData to model.write; xterm owns standard modified-key and paste encoding.
- Reproduction: Focus a terminal and press Shift+Tab or a modified arrow in an application reading key input. Oracle xterm emits the modified sequence; integrated GPUI sends the unmodified key. Bracketed-paste applications also do not receive the paste wrapper.
- Current-candidate verification: Exact candidate d6e23593aa48c69ef4e823a842eaddb61d2ad200 was inspected with git show, not the mutable checkout. controller/terminal/model/client/inventory, rust/apps/dsh-gpui/src/terminal.rs, and ui-sidebar-terminal locales are byte-identical to fleet58; the six integrated GPUI terminal lifecycle/input/roster functions and all nine backend terminal RPC functions are byte-identical after line shifts. Mechanical check keyboard_paste_xterm_parity_absent defect_present=True at the exact candidate; oracle mechanical checks all pass at 4b399c39a6d1479cd84ca591b4d7c88e24d38a96.

### T45-12 — Terminal output remains non-selectable/non-copyable in the integrated sidebar despite the selection implementation

- fleet45 overlap classification: **residual**; fleet58 status: **residual**; fleet60 status: **residual**; severity `major`; evidence `static-exact`.
- Rust exact-candidate evidence: rust/apps/dsh-gpui/src/main.rs:16104-16179 renders rows as static styled text and installs only key-down plus mouse-down focus handlers at 16142-16151; exact-candidate grep finds no terminal_selection_text/terminal_cell_in_selection/terminal_word_selection use in main.rs.
- Oracle evidence: packages/client/ui-sidebar-terminal/src/client/terminal.tsx:100-121 embeds xterm.js in the terminal surface; xterm provides pointer selection/copy behavior on rendered terminal output.
- Reproduction: Drag across terminal output in the native sidebar and attempt to copy a range. There is no integrated selection model or mouse-drag lifecycle; oracle xterm selects the range.
- Current-candidate verification: Exact candidate d6e23593aa48c69ef4e823a842eaddb61d2ad200 was inspected with git show, not the mutable checkout. controller/terminal/model/client/inventory, rust/apps/dsh-gpui/src/terminal.rs, and ui-sidebar-terminal locales are byte-identical to fleet58; the six integrated GPUI terminal lifecycle/input/roster functions and all nine backend terminal RPC functions are byte-identical after line shifts. Mechanical check selection_copy_absent defect_present=True at the exact candidate; oracle mechanical checks all pass at 4b399c39a6d1479cd84ca591b4d7c88e24d38a96.

## Pass/fail matrix

- `pass` **binary freshness** — manifest exact candidate=True; sha256_match=True; built_at=2026-11-29T15:20:18.665153+00:00; verified_at=2026-11-29T15:28:44.997271Z
- `pass` **runtime serialization** — mkdir /tmp/dsh60-runtime-lock acquired 2026-11-29T15:43:30Z, released 2026-11-29T15:43:53Z after probes
- `pass-runtime` **host startup/readiness** — probe exits {'basic': 0, 'attach_abort': 0, 'lifecycle_main': 0, 'postrestart': 0}; host1 ready 2026-11-29T15:43:34Z; host2 ready 2026-11-29T15:43:50Z
- `pass-runtime` **terminal/environment limits** — cwd /private/tmp/dsh60-terminal-basic-lifecycle-host/workspace; maxInputBytes=65536 maxBufferedBytes=2097152 maxCols=500 maxRows=200 scrollback=1000
- `pass-runtime+static` **shell discovery content and default-first order** — terminal/shells order ['zsh', 'bash'] and created default shell zsh; shells.rs uses vec![preferred]+push order, not BTreeMap
- `pass-runtime` **terminal/create and same-id idempotency** — created lane-e2e-terminal using zsh; idempotent_equal=True
- `pass-runtime` **attach baseline ordering and initial writability** — snapshot writable=True
- `pass-runtime` **typed input ack and end-to-end output** — input ack sequence=1; output marker seen=True sequence=9
- `pass-runtime` **resize ack and sequence-gap rejection** — resize ack sequence=2; gap error frames=1
- `pass-runtime` **explicit close/idempotent close/list cleanup** — list_after_close_count=0
- `pass-runtime` **exited terminal close cleanup** — remaining ids ['order-a', 'order-c']
- `pass-runtime` **host restart inventory/process cleanup** — host_alive_after_sigterm_wait=False; direct_child_survivor_count=0; postrestart_count=0
- `pass-runtime` **direct Host close/create overlap cleanup** — 16 race iterations, leak_count=0, close_finished_before_create_count=3
- `fail-runtime+static` **deterministic insertion-ordered terminal list/watch** — created ['order-a', 'order-b', 'order-c'] but list order ['order-a', 'order-c', 'order-b']; implementation uses unordered HashMap values (`T45-2`)
- `fail-runtime+static` **attachment drop release broadcast** — abrupt TCP close state_broadcast=False frame_count=0; Drop lacks broadcast_state (`T45-1`)
- `fail-static` **terminal/watch listener cleanup after cancellation** — rust/crates/api/terminal-controller/src/units/u004b/controller.rs:649-687 pushes every watch listener into owner rosters and the spawned task exits on cancellation, but no finally/removal path deletes the listener or empty roster entry. (`T52-13`)
- `fail-static` **agent creation total-capacity accounting** — rust/crates/api/terminal-controller/src/units/u004b/controller.rs:428-478 calls require_capacity, scans Agent control, inserts agent_pending at 470-474, and only then calls begin_pending at 478 (pending insertion at 1010-1017). The user-create allocation_lock at 379 is not taken in open_for_agent, so no single mutex covers the composite check-plus-reservation. Rust tasks run on a multi-threaded runtime, so two Agent opens (or Agent/user overlap) can both pass capacity before either reservation. require_capacity at 869-895 counts already published pending rows, but that does not close the race. (`T45-3`)
- `fail-static` **retry after terminal-list failure** — rust/crates/api/terminal-controller/src/units/u004c/model.rs:188-239 has no retry computation and always calls inventory.read(false); inventory.rs:68-80 returns cached failure when refresh is false. (`T45-4`)
- `fail-static` **ended terminal replacement action** — rust/apps/dsh-gpui/src/main.rs:16066-16080 wires terminal-new-ended to open_terminal(None); open_terminal at 13662-13711 always mints a fresh content id/open_content tab and only replaces a guide. (`T45-5`)
- `fail-static` **missing terminal empty state/recovery action** — Exact-candidate grep finds no missingTerminal, terminal-new-missing, or TerminalBodyView use in rust/apps/dsh-gpui/src/main.rs. The integrated body renders issue only through the generic bottom error path at main.rs:16183-16193. (`T45-6`)
- `fail-static` **agent roster removal cleanup** — rust/apps/dsh-gpui/src/main.rs:14323-14354 directly closes layout rows and removes views/presentations/scrolls; it never invokes the terminal close service or TerminalPresentation::unmount (rust/apps/dsh-gpui/src/terminal.rs:262-266). (`T45-7`)
- `fail-static` **fresh terminal startup coalescing/writability** — rust/crates/api/terminal-controller/src/units/u004c/client.rs:157-160 starts refresh when the model is created and model.rs:164-180 can start it again at mount. TerminalView has no creation/loading future fields (model.rs:105-126); refresh only takes operation_lock at 188-265, so the second call reruns after the first and adopt at 303-335 can spawn duplicate retain/connect generations. (`T45-8`)
- `fail-static` **dispose cleanup quiescence** — rust/crates/api/terminal-controller/src/units/u004c/model.rs:727-766 aborts lifetime/attachments/tasks and returns; no detached-cleanup collection is tracked or awaited. (`T45-10`)
- `fail-static` **keyboard/paste xterm encoding** — rust/apps/dsh-gpui/src/main.rs:14221-14268 hard-codes a small key table: Shift+Tab still sends TAB, modified arrows/function keys are absent, and paste writes raw clipboard text. Exact-candidate grep finds no evaluate_terminal_key or terminal_paste_data use in main.rs even though u168c exports them. (`T45-11`)
- `fail-static` **terminal output selection/copy** — rust/apps/dsh-gpui/src/main.rs:16104-16179 renders rows as static styled text and installs only key-down plus mouse-down focus handlers at 16142-16151; exact-candidate grep finds no terminal_selection_text/terminal_cell_in_selection/terminal_word_selection use in main.rs. (`T45-12`)
- `pass-static` **client close/create ordering** — fleet45 T45-9 remains fixed: model.rs byte-identical to fleet58 and close joins operation_lock before remote.close at exact candidate lines 705-710
- `pass-static` **login-shell fallback parity** — rust/apps/web/src/terminal.rs:80-83 now falls back to account_login_shell when SHELL is absent/empty, matching oracle subprocess-local/src/index.ts:294-298
- `pass-static` **sidebar English copy keys** — terminal_copy localization path and English keys observed in terminal-locales-extract.txt lines 53-114; no copy-key regression found in terminal blocks
- `pass-static` **single scaled cursor presentation** — cursor_fill used for one absolute cursor at main.rs:16102-16168; no second inner cursor
- `not-run` **integrated GUI screenshot** — not-run: native sidebar defects are exact static integration absences; lifecycle/input/output runtime used the verified dsh Host wire binary

## Artifact guide

- `result.json`, `runtime-summary.json`, `pass-fail-matrix.json`: machine-readable verdicts.
- `binary-verification.json`, `build-manifest-copy.json`: binary freshness evidence.
- `runtime-terminal-e2e.jsonl`, `runtime-attach-abort.jsonl`, `runtime-lifecycle-probes.jsonl`, `runtime-events-host*.jsonl`: runtime wire/control evidence after redaction of bulky terminal screens.
- `static-analysis.json`, `static-mechanical-checks.json`, `static-source-extracts.txt`, `static-grep-checks.txt`, `terminal-file-stability.json`, `gpui-terminal-function-stability.json`, `backend-terminal-function-stability.json`, `terminal-diff-fleet58-to-candidate.txt`: exact-candidate Rust evidence.
- `oracle-mechanical.json`, `oracle-source-extracts.txt`, `login-shell-oracle-comparison.txt`, `terminal-locales-extract.txt`: oracle and localization evidence.
- `exact-commands.txt`, `logs/`, `screenshot-disposition.json`: commands, timestamps, lock evidence, probe output, and screenshot disposition.
