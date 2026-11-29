# fleet57 terminal basic lifecycle residual validation

- Lane: `terminal-basic-lifecycle-residual`
- Exact candidate: `4265dcaee0524760e053106a80a1dab890e3831f`
- Immediate baseline treated as prior evidence only: fleet56 central `71192adb8480ad4c6102f808a241edc620829e61`
- TypeScript oracle checkout: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`
- Evidence rendered at: `2026-11-29T14:01:27.674862Z`
- Verdict: **fail**; defects: **13**

## Runtime/binary freshness

- Manifest copied to `build-manifest-copy.json`; candidate `4265dcaee0524760e053106a80a1dab890e3831f` built at `2026-11-29T13:44:49.602918+00:00`.
- `dsh`: sha256 match `True`, size match `True`, path `/Users/devin/dsh-fleet57-runtime/dsh`, sha256 `09e54515931bff0ff1ce0f12511218d4191d5ef0063a95c0cbfc488d37eae6f5`, mtime `2026-11-29T13:44:49.457772Z`.
- `dsh-gpui`: sha256 match `True`, size match `True`, path `/Users/devin/dsh-fleet57-runtime/dsh-gpui`, sha256 `7363318b4b0651c3a75243ad614fdfac1519ca85cbd73e592d3a0ef60690a1a0`, mtime `2026-11-29T13:44:49.500071Z`.

Launch-time evidence is in `ready-host1.json`, `ready-host2.json`, `logs/lock-acquired-at.txt`, `logs/host*-launch-requested-at.txt`, `logs/host*-ready-at.txt`, and `runtime-summary.json` when the serialized runtime completed. Screenshot disposition is `screenshots/NOT-RUN.txt`.

## Exact-candidate change control vs fleet56

`terminal-relevant-diff-check.txt` records the mechanical `git diff --name-status 71192adb... 4265dcae...` over `rust/crates/api/terminal-controller`, `rust/apps/dsh-gpui/src/main.rs`, `rust/apps/dsh-gpui/src/terminal.rs`, `rust/apps/web/src/backend.rs`, `rust/crates/client/ui-sidebar-terminal`, and gateway `stream_server.rs`: **zero output / zero changes**.

`terminal-file-stability.json` shows every terminal-controller host/client implementation file, integrated GPUI terminal file, web backend terminal-RPC file, and terminal locale file is byte-identical to fleet56. `backend-terminal-function-stability.json` shows all nine backend terminal RPC functions byte-identical; `gpui-terminal-function-stability.json` shows all six integrated terminal lifecycle/input/roster functions byte-identical. `remote-mux-terminal-diff.txt` shows the only remote-mux delta is an integration-test query string, not production socket-close behavior.

This is not a blind copy of fleet56 conclusions: every defect token/integration absence below was rechecked with `git show 4265dcae...:<path>` in `static-mechanical-checks.json`/`static-grep-checks.txt`, and the oracle checkout was mechanically token-checked in `oracle-mechanical.json`.

## Runtime wire summary

- Runtime status `completed`; lock acquired `2026-11-29T13:57:58Z`, released `2026-11-29T13:58:22Z`; probe exits `{'basic': 0, 'attach_abort': 0, 'lifecycle_main': 0, 'postrestart': 0}`.
- Shell discovery order `['bash', 'zsh']` / paths `['/opt/homebrew/bin/bash', '/bin/zsh']`; terminal created with `zsh` at `/bin/zsh`.
- Create idempotency `True`; attach writable snapshot `True`; input ack sequence `1`; output marker seen `True` at sequence `9`; resize ack `2`; sequence-gap error frames `1`; list count after close `0`.
- Ordering probe created `['order-a', 'order-b', 'order-c']` but listed `['order-b', 'order-c', 'order-a']`; matches `False`. Explicit close remaining `['order-c', 'order-a']`; exited-close remaining `['order-c', 'order-a']`.
- Restart/process cleanup: host alive after SIGTERM wait `False`, direct child survivors `0`, post-restart terminal count `0`; close/create race leaks `0` over `16` iterations.
- Abrupt attach drop: release state broadcast `False`, frames `0`.

## Runtime implementation note

Host stderr contains legacy-package warnings, including a terminal-controller legacy-module warning. That warning does not make the observed terminal RPC path oracle JavaScript: exact candidate `rust/apps/web/src/backend.rs` lines 2323 and 2597-2599 construct `Arc<TerminalController<LocalTerminalRuntime>>`, lines 3542-3690 route terminal RPCs through it, and all nine backend terminal RPC functions are byte-identical to fleet56. Most importantly, the fresh wire observations themselves contradict oracle JS behavior and match the Rust defects: shell discovery returned alphabetical `bash,zsh` rather than oracle default-first `zsh,bash`; terminal/list order was permuted; and abrupt attachment drop produced no release broadcast.


## Oracle comparison anchor points

- `packages/api/terminal-controller/src/shells.ts:48-76`: insertion-ordered `Map`, documented default-first discovery.
- `packages/api/terminal-controller/src/client/index.ts:181-184`: client falls back to `result.value[0]` as selected shell.
- `packages/api/terminal-controller/src/terminal.ts:108-120`: attach `finally` removes follower, clears controller, broadcasts state, returns uplink, and joins input.
- `packages/api/terminal-controller/src/index.ts:178-183`: host list reads insertion-ordered JavaScript `Map` values; `278-301` watch uses `finally` listener cleanup; `222-243` agent capacity/reservation is un-interleaved in the JS runtime; `409-432` publishes owner pending before allocation awaits.
- `packages/api/terminal-controller/src/client/model.ts:124-134`: retry computation plus creation/loading coalescing; `327-343`: dispose awaits detached cleanup.
- `packages/client/ui-sidebar-terminal/src/client/terminal.tsx:31-64`: replacement-tab and missing-terminal recovery UI; `100-121`: xterm instance supplies input encoding and output selection/copy behavior.
- `packages/client/ui-sidebar-terminal/src/client/index.ts:113-125`, `packages/client/ui-sidebar-right/src/client/service.ts:453-464`, `packages/client/ui-sidebar-terminal/src/client/index.ts:76-78`: roster close-handler chain.

Exact numbered excerpts are in `oracle-source-extracts.txt`; exact Rust candidate excerpts are in `static-source-extracts.txt`.

## Defects at exact candidate 4265dcae

### T53-1 — Shell discovery loses default-first and candidate order by sorting through BTreeMap

- fleet45 overlap classification: **new**; fleet57 status: **residual**; severity `major`; evidence `static-exact+runtime-correlated`.
- Rust exact-candidate evidence: rust/crates/api/terminal-controller/src/units/u004b/shells.rs:120-139 inserts the preferred shell and candidates into BTreeMap then returns into_values(), so keys are emitted alphabetically rather than insertion ordered. With the default zsh and candidates zsh,bash,..., bash precedes zsh.
- Oracle evidence: packages/api/terminal-controller/src/shells.ts:48-76 documents default first and uses insertion-ordered JavaScript Map values; packages/api/terminal-controller/src/client/index.ts:181-184 falls back to result.value[0] as the selected shell.
- Reproduction: On a host whose environment default shell is zsh, call terminal/shells. The first row must be zsh/default; Rust returns alphabetically earlier bash first, so a fresh terminal or menu default can select the wrong shell.
- Current-candidate verification: fleet57 exact-candidate verification: every terminal-controller host/client file, rust/apps/dsh-gpui/src/main.rs, rust/apps/dsh-gpui/src/terminal.rs, rust/apps/web/src/backend.rs, ui-sidebar-terminal locales, and gateway stream_server.rs is byte-identical to immediate fleet56 baseline 71192adb8480ad4c6102f808a241edc620829e61 (terminal-file-stability.json/additional-file-stability.json). The same defect-triggering tokens remain present/absent in static-mechanical-checks.json generated with git show at exact candidate 4265dcaee0524760e053106a80a1dab890e3831f; oracle token checks all pass at oracle commit 4b399c39a6d1479cd84ca591b4d7c88e24d38a96. Fresh runtime at 2026-11-29T13:58:02Z returned terminal/shells order ['bash', 'zsh'] while terminal/create selected default zsh (/bin/zsh), exactly reproducing the default-first ordering defect on the verified 4265dcae binary.

### T45-1 — Abrupt attachment drop clears controller without broadcasting control release

- fleet45 overlap classification: **residual**; fleet57 status: **residual**; severity `minor`; evidence `static-exact+runtime-correlated`.
- Rust exact-candidate evidence: rust/crates/api/terminal-controller/src/units/u004b/terminal.rs:835-848 Drop removes the follower and clears controller without broadcast_state; explicit detach at 787-823 broadcasts. rust/apps/web/src/backend.rs:3681-3690 places detach after the stream loop, while rust/crates/api/gateway/src/units/u001/stream_server.rs:455-464 cancels/fails streams and aborts done on socket close.
- Oracle evidence: packages/api/terminal-controller/src/terminal.ts:108-120 finally removes the follower, clears controller, broadcasts state, returns uplink, and joins input.
- Reproduction: Attach follower A then follower B; abruptly close B TCP/WebSocket carrier without logical cancel. A must receive state showing control released, but the Drop-only path publishes none.
- Current-candidate verification: fleet57 exact-candidate verification: every terminal-controller host/client file, rust/apps/dsh-gpui/src/main.rs, rust/apps/dsh-gpui/src/terminal.rs, rust/apps/web/src/backend.rs, ui-sidebar-terminal locales, and gateway stream_server.rs is byte-identical to immediate fleet56 baseline 71192adb8480ad4c6102f808a241edc620829e61 (terminal-file-stability.json/additional-file-stability.json). The same defect-triggering tokens remain present/absent in static-mechanical-checks.json generated with git show at exact candidate 4265dcaee0524760e053106a80a1dab890e3831f; oracle token checks all pass at oracle commit 4b399c39a6d1479cd84ca591b4d7c88e24d38a96. Fresh runtime abruptly closed the controlling attachment carrier; the surviving follower observed state_broadcast=False with frame_count=0, exactly reproducing the missing control-release broadcast on the verified 4265dcae binary.

### T45-2 — Host terminal list/watch order remains nondeterministic HashMap iteration

- fleet45 overlap classification: **residual**; fleet57 status: **residual**; severity `minor`; evidence `static-exact+runtime-correlated`.
- Rust exact-candidate evidence: rust/crates/api/terminal-controller/src/units/u004b/controller.rs:137-143 stores terminals/pending/allocations in HashMap; list_from_owners at 1330-1357 collects unordered HashMap values.
- Oracle evidence: packages/api/terminal-controller/src/index.ts:178-183 reads insertion-ordered JavaScript Map values.
- Reproduction: Create terminals order-a, order-b, order-c and compare terminal/list or terminal/watch order across processes or hash seeds.
- Current-candidate verification: fleet57 exact-candidate verification: every terminal-controller host/client file, rust/apps/dsh-gpui/src/main.rs, rust/apps/dsh-gpui/src/terminal.rs, rust/apps/web/src/backend.rs, ui-sidebar-terminal locales, and gateway stream_server.rs is byte-identical to immediate fleet56 baseline 71192adb8480ad4c6102f808a241edc620829e61 (terminal-file-stability.json/additional-file-stability.json). The same defect-triggering tokens remain present/absent in static-mechanical-checks.json generated with git show at exact candidate 4265dcaee0524760e053106a80a1dab890e3831f; oracle token checks all pass at oracle commit 4b399c39a6d1479cd84ca591b4d7c88e24d38a96. Fresh runtime created ['order-a', 'order-b', 'order-c'] but terminal/list returned ['order-b', 'order-c', 'order-a'] (matches=False), exactly reproducing nondeterministic/non-insertion roster ordering on the verified 4265dcae binary.

### T45-3 — Agent terminal capacity check remains non-atomic across concurrent opens

- fleet45 overlap classification: **residual**; fleet57 status: **residual**; severity `major`; evidence `static-exact`.
- Rust exact-candidate evidence: rust/crates/api/terminal-controller/src/units/u004b/controller.rs:428-478 calls require_capacity, scans Agent control, inserts agent_pending at 470-474, and only then calls begin_pending at 478 (pending insertion at 1010-1017); no allocation_lock or single mutex covers the composite check-plus-reservation. Rust tasks run on a multi-threaded runtime, so two Agent opens (or Agent/user overlap) can both pass capacity before either reservation. require_capacity at 869-895 counts already published pending rows, but that does not close the race.
- Oracle evidence: packages/api/terminal-controller/src/index.ts:222-243 performs the capacity/control scan and agentPending.add without interleaving in the single-threaded JavaScript runtime; allocate at 409-432 publishes owner.pending before the first allocation await.
- Reproduction: With seven retained terminals at maxTerminals=8, start two concurrent Agent terminal opens before either publishes pending. Both can pass the capacity check and commit nine terminals.
- Current-candidate verification: fleet57 exact-candidate verification: every terminal-controller host/client file, rust/apps/dsh-gpui/src/main.rs, rust/apps/dsh-gpui/src/terminal.rs, rust/apps/web/src/backend.rs, ui-sidebar-terminal locales, and gateway stream_server.rs is byte-identical to immediate fleet56 baseline 71192adb8480ad4c6102f808a241edc620829e61 (terminal-file-stability.json/additional-file-stability.json). The same defect-triggering tokens remain present/absent in static-mechanical-checks.json generated with git show at exact candidate 4265dcaee0524760e053106a80a1dab890e3831f; oracle token checks all pass at oracle commit 4b399c39a6d1479cd84ca591b4d7c88e24d38a96.

### T52-13 — Host terminal/watch listeners are never removed after cancellation

- fleet45 overlap classification: **residual**; fleet57 status: **residual**; severity `minor`; evidence `static-exact`.
- Rust exact-candidate evidence: rust/crates/api/terminal-controller/src/units/u004b/controller.rs:649-687 pushes every watch listener into owner rosters and the spawned task exits on cancellation, but no finally/removal path deletes the listener or empty roster entry.
- Oracle evidence: packages/api/terminal-controller/src/index.ts:278-301 uses try/finally to remove the abort listener, delete the roster listener, and delete the empty roster set.
- Reproduction: Open and cancel terminal/watch repeatedly, then create or update terminals. The Host owner roster vector retains every cancelled listener and keeps notifying stale Arc<Notify> entries, growing memory/work with watch count.
- Current-candidate verification: fleet57 exact-candidate verification: every terminal-controller host/client file, rust/apps/dsh-gpui/src/main.rs, rust/apps/dsh-gpui/src/terminal.rs, rust/apps/web/src/backend.rs, ui-sidebar-terminal locales, and gateway stream_server.rs is byte-identical to immediate fleet56 baseline 71192adb8480ad4c6102f808a241edc620829e61 (terminal-file-stability.json/additional-file-stability.json). The same defect-triggering tokens remain present/absent in static-mechanical-checks.json generated with git show at exact candidate 4265dcaee0524760e053106a80a1dab890e3831f; oracle token checks all pass at oracle commit 4b399c39a6d1479cd84ca591b4d7c88e24d38a96.

### T45-4 — Retry after terminal-list failure reuses the cached failure

- fleet45 overlap classification: **residual**; fleet57 status: **residual**; severity `major`; evidence `static-exact`.
- Rust exact-candidate evidence: rust/crates/api/terminal-controller/src/units/u004c/model.rs:188-239 has no retry computation and always calls inventory.read(false); inventory.rs:68-80 returns cached failure when refresh is false.
- Oracle evidence: packages/api/terminal-controller/src/client/model.ts:124-134 computes retry from a non-idle phase and passes it to inventory.read(retry).
- Reproduction: Restore an existing terminal while discovery fails, restore connectivity, then click Retry; the cached failure is returned instead of a fresh list request.
- Current-candidate verification: fleet57 exact-candidate verification: every terminal-controller host/client file, rust/apps/dsh-gpui/src/main.rs, rust/apps/dsh-gpui/src/terminal.rs, rust/apps/web/src/backend.rs, ui-sidebar-terminal locales, and gateway stream_server.rs is byte-identical to immediate fleet56 baseline 71192adb8480ad4c6102f808a241edc620829e61 (terminal-file-stability.json/additional-file-stability.json). The same defect-triggering tokens remain present/absent in static-mechanical-checks.json generated with git show at exact candidate 4265dcaee0524760e053106a80a1dab890e3831f; oracle token checks all pass at oracle commit 4b399c39a6d1479cd84ca591b4d7c88e24d38a96.

### T45-5 — New terminal after exit/closure opens an additional tab instead of replacing the ended tab

- fleet45 overlap classification: **residual**; fleet57 status: **residual**; severity `major`; evidence `static-exact`.
- Rust exact-candidate evidence: rust/apps/dsh-gpui/src/main.rs:15884-15900 wires terminal-new-ended to open_terminal(None); open_terminal at 13588-13637 always mints a fresh content id/open_content tab and only replaces a guide.
- Oracle evidence: packages/client/ui-sidebar-terminal/src/client/terminal.tsx:31-34 creates New terminal with openTab(..., replaceTab: true); lines 53-64 use it for ended terminals.
- Reproduction: Type exit in a terminal, wait for Process exited, click New terminal; the corpse remains and another terminal tab opens.
- Current-candidate verification: fleet57 exact-candidate verification: every terminal-controller host/client file, rust/apps/dsh-gpui/src/main.rs, rust/apps/dsh-gpui/src/terminal.rs, rust/apps/web/src/backend.rs, ui-sidebar-terminal locales, and gateway stream_server.rs is byte-identical to immediate fleet56 baseline 71192adb8480ad4c6102f808a241edc620829e61 (terminal-file-stability.json/additional-file-stability.json). The same defect-triggering tokens remain present/absent in static-mechanical-checks.json generated with git show at exact candidate 4265dcaee0524760e053106a80a1dab890e3831f; oracle token checks all pass at oracle commit 4b399c39a6d1479cd84ca591b4d7c88e24d38a96.

### T45-6 — Missing-terminal empty state and in-place replacement action are absent from the integrated GPUI body

- fleet45 overlap classification: **residual**; fleet57 status: **residual**; severity `major`; evidence `static-exact`.
- Rust exact-candidate evidence: Exact-candidate grep finds no missingTerminal, terminal-new-missing, or TerminalBodyView use in rust/apps/dsh-gpui/src/main.rs. The integrated body renders issue only through the generic bottom error path at main.rs:16001-16011.
- Oracle evidence: packages/client/ui-sidebar-terminal/src/client/terminal.tsx:31-45 returns centered artwork, missingTerminal copy, and a primary New terminal button before rendering the screen.
- Reproduction: Bind/restore a sidebar tab to a terminal the Host no longer retains; the integrated body falls through to blank/normal screen plus footer error instead of the dedicated recovery empty state.
- Current-candidate verification: fleet57 exact-candidate verification: every terminal-controller host/client file, rust/apps/dsh-gpui/src/main.rs, rust/apps/dsh-gpui/src/terminal.rs, rust/apps/web/src/backend.rs, ui-sidebar-terminal locales, and gateway stream_server.rs is byte-identical to immediate fleet56 baseline 71192adb8480ad4c6102f808a241edc620829e61 (terminal-file-stability.json/additional-file-stability.json). The same defect-triggering tokens remain present/absent in static-mechanical-checks.json generated with git show at exact candidate 4265dcaee0524760e053106a80a1dab890e3831f; oracle token checks all pass at oracle commit 4b399c39a6d1479cd84ca591b4d7c88e24d38a96.

### T45-7 — Agent-terminal roster removal bypasses close-handler cleanup and leaves client attachments mounted

- fleet45 overlap classification: **residual**; fleet57 status: **residual**; severity `major`; evidence `static-exact`.
- Rust exact-candidate evidence: rust/apps/dsh-gpui/src/main.rs:14131-14185 directly closes layout rows and removes views/presentations/scrolls; it never invokes the terminal close service or TerminalPresentation::unmount (rust/apps/dsh-gpui/src/terminal.rs:262-266).
- Oracle evidence: packages/client/ui-sidebar-terminal/src/client/index.ts:113-125 closes ended Agent tabs through sidebarRight.closeIn; ui-sidebar-right service.ts:453-464 invokes the registered close handler, and ui-sidebar-terminal/index.ts:76-78 routes it to webTerminals.close.
- Reproduction: Let an Agent-controlled terminal leave the roster while its sidebar tab exists; the tab disappears but the mounted TerminalView attachment/detach ownership is dropped without being called.
- Current-candidate verification: fleet57 exact-candidate verification: every terminal-controller host/client file, rust/apps/dsh-gpui/src/main.rs, rust/apps/dsh-gpui/src/terminal.rs, rust/apps/web/src/backend.rs, ui-sidebar-terminal locales, and gateway stream_server.rs is byte-identical to immediate fleet56 baseline 71192adb8480ad4c6102f808a241edc620829e61 (terminal-file-stability.json/additional-file-stability.json). The same defect-triggering tokens remain present/absent in static-mechanical-checks.json generated with git show at exact candidate 4265dcaee0524760e053106a80a1dab890e3831f; oracle token checks all pass at oracle commit 4b399c39a6d1479cd84ca591b4d7c88e24d38a96.

### T45-8 — Fresh terminal startup work is serialized rather than coalesced, so duplicate adopt/connect generations remain possible

- fleet45 overlap classification: **residual**; fleet57 status: **residual**; severity `major`; evidence `static-exact`.
- Rust exact-candidate evidence: rust/crates/api/terminal-controller/src/units/u004c/client.rs:157-160 starts refresh when the model is created and model.rs:164-180 can start it again at mount. TerminalView has no creation/loading future fields (model.rs:105-126); refresh only takes operation_lock at 188-265, so the second call reruns after the first and adopt at 303-335 can spawn duplicate retain/connect generations.
- Oracle evidence: packages/api/terminal-controller/src/client/index.ts:112-117 also starts refresh at creation, but model.ts:124-134 returns an existing creation/loading promise before starting another operation, making factory and mount startup share one operation.
- Reproduction: Open a fresh terminal from the shell menu or shortcut. Factory-driven and mount-driven refresh overlap; after the serialized second refresh, duplicate retain/connect generations can interleave and leave the visible attachment read-only.
- Current-candidate verification: fleet57 exact-candidate verification: every terminal-controller host/client file, rust/apps/dsh-gpui/src/main.rs, rust/apps/dsh-gpui/src/terminal.rs, rust/apps/web/src/backend.rs, ui-sidebar-terminal locales, and gateway stream_server.rs is byte-identical to immediate fleet56 baseline 71192adb8480ad4c6102f808a241edc620829e61 (terminal-file-stability.json/additional-file-stability.json). The same defect-triggering tokens remain present/absent in static-mechanical-checks.json generated with git show at exact candidate 4265dcaee0524760e053106a80a1dab890e3831f; oracle token checks all pass at oracle commit 4b399c39a6d1479cd84ca591b4d7c88e24d38a96.

### T45-10 — Client dispose returns without attachment/stream/input cleanup quiescence

- fleet45 overlap classification: **residual**; fleet57 status: **residual**; severity `major`; evidence `static-exact`.
- Rust exact-candidate evidence: rust/crates/api/terminal-controller/src/units/u004c/model.rs:727-766 aborts lifetime/attachments/tasks and returns; no detached-cleanup collection is tracked or awaited.
- Oracle evidence: packages/api/terminal-controller/src/client/model.ts:327-343 tracks each detached stream cleanup in detaching and dispose() awaits Promise.all(this.detaching).
- Reproduction: Mount a terminal with slow input/render or detach during output, then dispose the view/plugin. Dispose returns after cancellation signals rather than after active and detached stream iterators close.
- Current-candidate verification: fleet57 exact-candidate verification: every terminal-controller host/client file, rust/apps/dsh-gpui/src/main.rs, rust/apps/dsh-gpui/src/terminal.rs, rust/apps/web/src/backend.rs, ui-sidebar-terminal locales, and gateway stream_server.rs is byte-identical to immediate fleet56 baseline 71192adb8480ad4c6102f808a241edc620829e61 (terminal-file-stability.json/additional-file-stability.json). The same defect-triggering tokens remain present/absent in static-mechanical-checks.json generated with git show at exact candidate 4265dcaee0524760e053106a80a1dab890e3831f; oracle token checks all pass at oracle commit 4b399c39a6d1479cd84ca591b4d7c88e24d38a96.

### T45-11 — Integrated terminal keyboard/paste encoding remains simplified and does not use the xterm parity implementation

- fleet45 overlap classification: **residual**; fleet57 status: **residual**; severity `major`; evidence `static-exact`.
- Rust exact-candidate evidence: rust/apps/dsh-gpui/src/main.rs:14052-14098 hard-codes a small key table: Shift+Tab still sends TAB, modified arrows/function keys are absent, and paste writes raw clipboard text. Exact-candidate grep finds no evaluate_terminal_key or terminal_paste_data use in main.rs even though u168c exports them.
- Oracle evidence: packages/client/ui-sidebar-terminal/src/client/terminal.tsx:100-121 constructs xterm.js and forwards xterm-encoded onData to model.write; xterm owns standard modified-key and paste encoding.
- Reproduction: Focus a terminal and press Shift+Tab or a modified arrow in an application reading key input. Oracle xterm emits the modified sequence; integrated GPUI sends the unmodified key. Bracketed-paste applications also do not receive the paste wrapper.
- Current-candidate verification: fleet57 exact-candidate verification: every terminal-controller host/client file, rust/apps/dsh-gpui/src/main.rs, rust/apps/dsh-gpui/src/terminal.rs, rust/apps/web/src/backend.rs, ui-sidebar-terminal locales, and gateway stream_server.rs is byte-identical to immediate fleet56 baseline 71192adb8480ad4c6102f808a241edc620829e61 (terminal-file-stability.json/additional-file-stability.json). The same defect-triggering tokens remain present/absent in static-mechanical-checks.json generated with git show at exact candidate 4265dcaee0524760e053106a80a1dab890e3831f; oracle token checks all pass at oracle commit 4b399c39a6d1479cd84ca591b4d7c88e24d38a96.

### T45-12 — Terminal output remains non-selectable/non-copyable in the integrated sidebar despite the selection implementation

- fleet45 overlap classification: **residual**; fleet57 status: **residual**; severity `major`; evidence `static-exact`.
- Rust exact-candidate evidence: rust/apps/dsh-gpui/src/main.rs:15902-15996 renders rows as static styled text and installs only key-down plus mouse-down focus handlers at 15960-15969; exact-candidate grep finds no terminal_selection_text/terminal_cell_in_selection/terminal_word_selection use in main.rs.
- Oracle evidence: packages/client/ui-sidebar-terminal/src/client/terminal.tsx:100-121 embeds xterm.js in the terminal surface; xterm provides pointer selection/copy behavior on rendered terminal output.
- Reproduction: Drag across terminal output in the native sidebar and attempt to copy a range. There is no integrated selection model or mouse-drag lifecycle; oracle xterm selects the range.
- Current-candidate verification: fleet57 exact-candidate verification: every terminal-controller host/client file, rust/apps/dsh-gpui/src/main.rs, rust/apps/dsh-gpui/src/terminal.rs, rust/apps/web/src/backend.rs, ui-sidebar-terminal locales, and gateway stream_server.rs is byte-identical to immediate fleet56 baseline 71192adb8480ad4c6102f808a241edc620829e61 (terminal-file-stability.json/additional-file-stability.json). The same defect-triggering tokens remain present/absent in static-mechanical-checks.json generated with git show at exact candidate 4265dcaee0524760e053106a80a1dab890e3831f; oracle token checks all pass at oracle commit 4b399c39a6d1479cd84ca591b4d7c88e24d38a96.

## Pass/fail matrix

- `pass` **binary freshness** — binary-verification.json: exact candidate 4265dcae; sha256/size/mtime matched for dsh and dsh-gpui
- `pass` **runtime serialization** — mkdir /tmp/dsh57-runtime-lock acquired 2026-11-29T13:57:58Z, released 2026-11-29T13:58:22Z after probes
- `pass-runtime` **host startup/readiness** — probe exits {'basic': 0, 'attach_abort': 0, 'lifecycle_main': 0, 'postrestart': 0}; host1 ready 2026-11-29T13:58:02Z; host2 ready 2026-11-29T13:58:20Z
- `pass-runtime` **terminal/environment limits** — cwd /private/tmp/dsh57-terminal-basic-lifecycle-host/workspace; maxInputBytes=65536 maxBufferedBytes=2097152 maxCols=500 maxRows=200 scrollback=1000
- `fail-runtime+static` **shell discovery content and default-first order** — terminal/shells order ['bash', 'zsh'] while created default shell is zsh; BTreeMap sorts alphabetically (`T53-1`)
- `pass-runtime` **terminal/create and same-id idempotency** — created lane-e2e-terminal using zsh; idempotent_equal=True
- `pass-runtime` **attach baseline ordering and initial writability** — snapshot writable=True
- `pass-runtime` **typed input ack and end-to-end output** — input ack sequence=1; output marker seen=True sequence=9
- `pass-runtime` **resize ack and sequence-gap rejection** — resize ack sequence=2; gap error frames=1
- `pass-runtime` **explicit close/idempotent close/list cleanup** — list_after_close_count=0
- `pass-runtime` **exited terminal close cleanup** — remaining ids ['order-c', 'order-a']
- `pass-runtime` **host restart inventory/process cleanup** — host_alive_after_sigterm_wait=False; direct_child_survivor_count=0; postrestart_count=0
- `pass-runtime` **direct Host close/create overlap cleanup** — 16 race iterations, leak_count=0, close_finished_before_create_count=3
- `fail-runtime+static` **deterministic insertion-ordered terminal list/watch** — created ['order-a', 'order-b', 'order-c'] but list order ['order-b', 'order-c', 'order-a']; implementation uses unordered HashMap values (`T45-2`)
- `fail-runtime+static` **attachment drop release broadcast** — abrupt TCP close state_broadcast=False frame_count=0; Drop lacks broadcast_state (`T45-1`)
- `fail-static` **terminal/watch listener cleanup after cancellation** — rust/crates/api/terminal-controller/src/units/u004b/controller.rs:649-687 pushes every watch listener into owner rosters and the spawned task exits on cancellation, but no finally/removal path deletes the listener or empty roster entry. (`T52-13`)
- `fail-static` **agent creation total-capacity accounting** — rust/crates/api/terminal-controller/src/units/u004b/controller.rs:428-478 calls require_capacity, scans Agent control, inserts agent_pending at 470-474, and only then calls begin_pending at 478 (pending insertion at 1010-1017); no allocation_lock or single mutex covers the composite check-plus-reservation. Rust tasks run on a multi-threaded runtime, so two Agent opens (or Agent/user overlap) can both pass capacity before either reservation. require_capacity at 869-895 counts already published pending rows, but that does not close the race. (`T45-3`)
- `fail-static` **retry after terminal-list failure** — rust/crates/api/terminal-controller/src/units/u004c/model.rs:188-239 has no retry computation and always calls inventory.read(false); inventory.rs:68-80 returns cached failure when refresh is false. (`T45-4`)
- `fail-static` **ended terminal replacement action** — rust/apps/dsh-gpui/src/main.rs:15884-15900 wires terminal-new-ended to open_terminal(None); open_terminal at 13588-13637 always mints a fresh content id/open_content tab and only replaces a guide. (`T45-5`)
- `fail-static` **missing terminal empty state/recovery action** — Exact-candidate grep finds no missingTerminal, terminal-new-missing, or TerminalBodyView use in rust/apps/dsh-gpui/src/main.rs. The integrated body renders issue only through the generic bottom error path at main.rs:16001-16011. (`T45-6`)
- `fail-static` **agent roster removal cleanup** — rust/apps/dsh-gpui/src/main.rs:14131-14185 directly closes layout rows and removes views/presentations/scrolls; it never invokes the terminal close service or TerminalPresentation::unmount (rust/apps/dsh-gpui/src/terminal.rs:262-266). (`T45-7`)
- `fail-static` **fresh terminal startup coalescing/writability** — rust/crates/api/terminal-controller/src/units/u004c/client.rs:157-160 starts refresh when the model is created and model.rs:164-180 can start it again at mount. TerminalView has no creation/loading future fields (model.rs:105-126); refresh only takes operation_lock at 188-265, so the second call reruns after the first and adopt at 303-335 can spawn duplicate retain/connect generations. (`T45-8`)
- `fail-static` **dispose cleanup quiescence** — rust/crates/api/terminal-controller/src/units/u004c/model.rs:727-766 aborts lifetime/attachments/tasks and returns; no detached-cleanup collection is tracked or awaited. (`T45-10`)
- `fail-static` **keyboard/paste xterm encoding** — rust/apps/dsh-gpui/src/main.rs:14052-14098 hard-codes a small key table: Shift+Tab still sends TAB, modified arrows/function keys are absent, and paste writes raw clipboard text. Exact-candidate grep finds no evaluate_terminal_key or terminal_paste_data use in main.rs even though u168c exports them. (`T45-11`)
- `fail-static` **terminal output selection/copy** — rust/apps/dsh-gpui/src/main.rs:15902-15996 renders rows as static styled text and installs only key-down plus mouse-down focus handlers at 15960-15969; exact-candidate grep finds no terminal_selection_text/terminal_cell_in_selection/terminal_word_selection use in main.rs. (`T45-12`)
- `pass-static` **client close/create ordering** — fleet45 T45-9 remains fixed: model.rs byte-identical and close joins operation_lock before remote.close at 705-710
- `pass-static` **sidebar English copy keys** — terminal_copy localization path and English keys observed in terminal-locales-extract.txt lines 53-114; no copy-key regression found in terminal blocks
- `pass-static` **single scaled cursor presentation** — cursor_fill used for one absolute cursor at main.rs:15920-15985; no second inner cursor
- `not-run` **integrated GUI screenshot** — no dsh-gpui GUI launch was needed; sidebar presentation failures are exact static integration absences. Host wire runtime used verified dsh binary when lock was available.

## Fixed/pass rows

- **T45-9 remains fixed/pass-static**: `model.rs` is byte-identical to fleet56 and close joins `operation_lock` before `remote.close` at exact candidate lines 705-710.
- Sidebar localized terminal copy keys remain present in `rust/crates/client/ui-sidebar-terminal/src/units/u168c/locales.rs` lines 53-114 (`terminal-locales-extract.txt`).
- Single scaled cursor presentation remains pass-static: one `cursor_fill` use path at `main.rs:15920-15985`, with no second inner cursor evidence.

## Artifact guide

- `result.json`, `runtime-summary.json`, `pass-fail-matrix.json`: machine-readable verdicts.
- `binary-verification.json`, `build-manifest-copy.json`, `runtime-launch-shape.txt`, `legacy-payload-generation-summary.json`: binary freshness and launch shape.
- `runtime-terminal-e2e.jsonl`, `runtime-attach-abort.jsonl`, `runtime-lifecycle-probes.jsonl`, `runtime-events-host*.jsonl`: runtime wire/control evidence, with large terminal-cell matrices redacted to hashes/sizes/prefixes when present.
- `static-analysis.json`, `static-mechanical-checks.json`, `static-source-extracts.txt`, `static-grep-checks.txt`, `terminal-file-stability.json`, `gpui-terminal-function-stability.json`, `backend-terminal-function-stability.json`, `additional-file-stability.json`, `terminal-relevant-diff-check.txt`: exact-candidate Rust evidence.
- `oracle-mechanical.json`, `oracle-source-extracts.txt`, `terminal-locales-extract.txt`: oracle/localization evidence.
- `exact-commands.txt`, `commands.log`, `logs/`, `screenshots/NOT-RUN.txt`, `screenshot-disposition.json`: commands, timestamps, lock evidence, probe output, small Host logs, screenshot disposition/time, and cleanup time.
