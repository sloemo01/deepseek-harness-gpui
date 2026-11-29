# fleet53 terminal-basic-lifecycle-residual evidence

- Lane: `terminal-basic-lifecycle-residual`
- Candidate: `6839679c8d6163bd9a392e397c242a1b385b661f`
- Oracle checkout used for file/line comparison: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`
- Exact candidate static source: `git archive 6839679c8d6163bd9a392e397c242a1b385b661f ...` into temporary `/tmp/dsh53-terminal-basic-lifecycle-residual-static`; never the mutable parent checkout.
- Binary: `/Users/devin/dsh-fleet53-runtime/dsh`, manifest built at `2026-11-29T10:56:56.692688+00:00`; sha256/size/mtime matched in `binary-verification.json`.
- Runtime lock: acquired `2026-11-29T11:10:23Z`, released `2026-11-29T11:10:43Z`; owner was this lane/pid 49471.
- Host launches: host1 `2026-11-29T11:10:23Z` ready `2026-11-29T11:10:24Z`; host2 `2026-11-29T11:10:40Z` ready `2026-11-29T11:10:41Z`. Probe exits: `{'basic': 0, 'attach_abort': 0, 'lifecycle_main': 0, 'postrestart': 0}`.
- Screenshots: none; no GUI process was launched. Sidebar presentation findings are exact static integration absences/mismatches. Runtime evidence is Host wire-protocol JSONL.

## Runtime outcome

- Environment pass: cwd `/private/tmp/dsh53-terminal-basic-lifecycle-host/workspace`, input/buffer `65536/2097152`, dimensions `500x200`, scrollback `1000`.
- Shell discovery fail: RPC order `['bash', 'zsh']` paths `['/opt/homebrew/bin/bash', '/bin/zsh']`, while the created default shell is `zsh` at `/bin/zsh`. This confirms T53-1.
- Create/attach/input/output pass: id `lane-e2e-terminal`, idempotent_equal `True`, snapshot writable `True`, input ack `1`, output marker seq `10`.
- Resize/gap pass: resize ack `2`, gap error frames `1`.
- Close cleanup pass: list after close count `0`; exited-close remaining `['order-c', 'order-a']`; restart postrestart count `0`; direct child survivors `0`.
- Close/create overlap pass: `16` iterations, leaks `0`, early close responses `4`.
- Ordering fail: created `['order-a', 'order-b', 'order-c']`, listed `['order-c', 'order-a', 'order-b']`, matches `False`. This confirms T45-2 at runtime.
- Abrupt attach drop fail: state_broadcast `False`, frame_count `0`. This confirms T45-1 at runtime.

## Fleet45/fleet52 overlap classification

- Fixed: T45-9 client close/create ordering (`operation_lock` joined before remote close). Attach baseline ordering and explicit close unmount remain fixed/pass.
- Residual: T45-1, T45-2, T45-4 through T45-8, T45-10 through T45-12, and T52-13.
- Changed but still residual: T45-3 now publishes `owner.pending`, but the capacity check/reservation is still non-atomic across multithreaded Rust opens; T45-8 now serializes refresh with `operation_lock`, but still does not coalesce/join oracle creation/loading work.
- New regression after fleet45: T53-1 shell discovery order. Fleet45 used Vec+HashSet insertion order; candidate uses BTreeMap alphabetic ordering.

## Defects

### T53-1 — Shell discovery loses default-first and candidate order by sorting through BTreeMap

- Overlap: new regression after fleet45 (fleet45 exact source used Vec+HashSet and preserved default-first insertion order)
- Severity/status: major / static-exact
- Rust: rust/crates/api/terminal-controller/src/units/u004b/shells.rs:120-139 inserts the preferred shell and candidates into BTreeMap then returns into_values(), so keys are emitted alphabetically rather than insertion ordered. With the default zsh and candidates zsh,bash,..., bash precedes zsh.
- Oracle: packages/api/terminal-controller/src/shells.ts:48-76 documents default first and uses insertion-ordered JavaScript Map values; packages/api/terminal-controller/src/client/index.ts:181-184 falls back to result.value[0] as the selected shell.
- Reproduction: On a host whose environment default shell is zsh, call terminal/shells. The first row must be zsh/default; Rust returns alphabetically earlier bash first, so a fresh terminal or menu default can select the wrong shell.
- Runtime confirmation: `terminal/shells` returned `[bash,zsh]` while the default-created terminal used zsh.

### T45-1 — Abrupt attachment drop clears controller without broadcasting control release

- Overlap: residual
- Severity/status: minor / static-exact
- Rust: rust/crates/api/terminal-controller/src/units/u004b/terminal.rs:835-848 Drop removes the follower and clears controller without broadcast_state; explicit detach at 787-823 broadcasts. rust/apps/web/src/backend.rs:3504-3517 places detach after the stream loop, while rust/crates/api/gateway/src/units/u001/stream_server.rs:455-464 cancels/fails streams and aborts done on socket close.
- Oracle: packages/api/terminal-controller/src/terminal.ts:108-120 finally removes the follower, clears controller, broadcasts state, returns uplink, and joins input.
- Reproduction: Attach follower A then follower B; abruptly close B TCP/WebSocket carrier without logical cancel. A must receive state showing control released, but the Drop-only path publishes none.
- Runtime confirmation: abrupt TCP close produced `state_broadcast=false`, `frame_count=0`.

### T45-2 — Host terminal list/watch order remains nondeterministic HashMap iteration

- Overlap: residual
- Severity/status: minor / static-exact
- Rust: rust/crates/api/terminal-controller/src/units/u004b/controller.rs:137-143 stores terminals/pending/allocations in HashMap; list_from_owners at 1330-1357 collects unordered HashMap values.
- Oracle: packages/api/terminal-controller/src/index.ts:178-183 reads insertion-ordered JavaScript Map values.
- Reproduction: Create terminals order-a, order-b, order-c and compare terminal/list or terminal/watch order across processes or hash seeds.
- Runtime confirmation: creation order `[order-a,order-b,order-c]` became list order `[order-c,order-a,order-b]`.

### T45-3 — Agent terminal capacity check remains non-atomic across concurrent opens

- Overlap: residual, changed/narrowed (owner.pending publication was added but the check/reservation race remains)
- Severity/status: major / static-exact
- Rust: rust/crates/api/terminal-controller/src/units/u004b/controller.rs:428-478 calls require_capacity, scans agent control, and only then inserts owner.pending; no allocation_lock or single mutex covers the composite check-plus-reservation. Rust tasks run on a multi-threaded runtime, so two Agent opens (or Agent/user overlap) can both pass capacity before either pending insertion. require_capacity at 869-895 now counts pending, but that does not close the race.
- Oracle: packages/api/terminal-controller/src/index.ts:222-243 and 409-432 execute check plus pending publication without interleaving in the single-threaded JavaScript runtime; owner.pending is visible before allocation awaits.
- Reproduction: With seven retained terminals at maxTerminals=8, start two concurrent Agent terminal opens before either publishes pending. Both can pass the capacity check and commit nine terminals.

### T52-13 — Host terminal/watch listeners are never removed after cancellation

- Overlap: residual newly carried forward from fleet52; pre-existing but absent from fleet45 rows
- Severity/status: minor / static-exact
- Rust: rust/crates/api/terminal-controller/src/units/u004b/controller.rs:649-687 pushes every watch listener into owner rosters and the spawned task exits on cancellation, but no finally/removal path deletes the listener or empty roster entry.
- Oracle: packages/api/terminal-controller/src/index.ts:278-301 uses try/finally to remove the abort listener, delete the roster listener, and delete the empty roster set.
- Reproduction: Open and cancel terminal/watch repeatedly, then create or update terminals. The Host owner roster vector retains every cancelled listener and keeps notifying stale Arc<Notify> entries, growing memory/work with watch count.

### T45-4 — Retry after terminal-list failure reuses the cached failure

- Overlap: residual
- Severity/status: major / static-exact
- Rust: rust/crates/api/terminal-controller/src/units/u004c/model.rs:188-239 has no retry computation and always calls inventory.read(false); inventory.rs:68-80 returns cached failure when refresh is false.
- Oracle: packages/api/terminal-controller/src/client/model.ts:124-134 computes retry from a non-idle phase and passes it to inventory.read(retry).
- Reproduction: Restore an existing terminal while discovery fails, restore connectivity, then click Retry; the cached failure is returned instead of a fresh list request.

### T45-5 — New terminal after exit/closure opens an additional tab instead of replacing the ended tab

- Overlap: residual
- Severity/status: major / static-exact
- Rust: rust/apps/dsh-gpui/src/main.rs:16042-16058 wires terminal-new-ended to open_terminal(None); open_terminal at 13749-13798 always mints a fresh content id/open_content tab and only replaces a guide.
- Oracle: packages/client/ui-sidebar-terminal/src/client/terminal.tsx:31-34 creates New terminal with openTab(..., replaceTab: true); lines 53-64 use it for ended terminals.
- Reproduction: Type exit in a terminal, wait for Process exited, click New terminal; the corpse remains and another terminal tab opens.

### T45-6 — Missing-terminal empty state and in-place replacement action are absent from the integrated GPUI body

- Overlap: residual
- Severity/status: major / static-exact
- Rust: Exact-candidate grep finds no missingTerminal, terminal-new-missing, or TerminalBodyView use in rust/apps/dsh-gpui/src/main.rs. The integrated body renders issue only through the generic bottom error path at main.rs:16159-16172.
- Oracle: packages/client/ui-sidebar-terminal/src/client/terminal.tsx:31-45 returns centered artwork, missingTerminal copy, and a primary New terminal button before rendering the screen.
- Reproduction: Bind/restore a sidebar tab to a terminal the Host no longer retains; the integrated body falls through to blank/normal screen plus footer error instead of the dedicated recovery empty state.

### T45-7 — Agent-terminal roster removal bypasses close-handler cleanup and leaves client attachments mounted

- Overlap: residual
- Severity/status: major / static-exact
- Rust: rust/apps/dsh-gpui/src/main.rs:14315-14346 directly closes layout rows and removes views/presentations/scrolls; it never invokes the terminal close service or TerminalPresentation::unmount (rust/apps/dsh-gpui/src/terminal.rs:251-267).
- Oracle: packages/client/ui-sidebar-terminal/src/client/index.ts:113-125 closes ended Agent tabs through sidebarRight.closeIn; ui-sidebar-right service.ts:453-464 invokes the registered close handler, and ui-sidebar-terminal/index.ts:76-78 routes it to webTerminals.close.
- Reproduction: Let an Agent-controlled terminal leave the roster while its sidebar tab exists; the tab disappears but the mounted TerminalView attachment/detach ownership is dropped without being called.

### T45-8 — Fresh terminal startup work is serialized rather than coalesced, so duplicate adopt/connect generations remain possible

- Overlap: residual, changed but not fixed
- Severity/status: major / static-exact
- Rust: rust/crates/api/terminal-controller/src/units/u004c/client.rs:157-160 starts refresh when the model is created and model.rs:164-180 can start it again at mount. TerminalView has no creation/loading future fields (model.rs:105-126); refresh only takes operation_lock at 188-265, so the second call reruns after the first and adopt at 303-335 can spawn duplicate retain/connect generations.
- Oracle: packages/api/terminal-controller/src/client/index.ts:112-117 also starts refresh at creation, but model.ts:124-134 returns an existing creation/loading promise before starting another operation, making factory and mount startup share one operation.
- Reproduction: Open a fresh terminal from the shell menu or shortcut. Factory-driven and mount-driven refresh overlap; after the serialized second refresh, duplicate retain/connect generations can interleave and leave the visible attachment read-only.

### T45-10 — Client dispose returns without attachment/stream/input cleanup quiescence

- Overlap: residual
- Severity/status: major / static-exact
- Rust: rust/crates/api/terminal-controller/src/units/u004c/model.rs:727-766 aborts lifetime/attachments/tasks and returns; no detached-cleanup collection is tracked or awaited.
- Oracle: packages/api/terminal-controller/src/client/model.ts:327-343 tracks each detached stream cleanup in detaching and dispose() awaits Promise.all(this.detaching).
- Reproduction: Mount a terminal with slow input/render or detach during output, then dispose the view/plugin. Dispose returns after cancellation signals rather than after active and detached stream iterators close.

### T45-11 — Integrated terminal keyboard/paste encoding remains simplified and does not use the xterm parity implementation

- Overlap: residual
- Severity/status: major / static-exact
- Rust: rust/apps/dsh-gpui/src/main.rs:14213-14260 hard-codes a small key table: Shift+Tab still sends TAB, modified arrows/function keys are absent, and paste writes raw clipboard text. Exact-candidate grep finds no evaluate_terminal_key or terminal_paste_data use in main.rs even though u168c exports them.
- Oracle: packages/client/ui-sidebar-terminal/src/client/terminal.tsx:100-121 constructs xterm.js and forwards xterm-encoded onData to model.write; xterm owns standard modified-key and paste encoding.
- Reproduction: Focus a terminal and press Shift+Tab or a modified arrow in an application reading key input. Oracle xterm emits the modified sequence; integrated GPUI sends the unmodified key. Bracketed-paste applications also do not receive the paste wrapper.

### T45-12 — Terminal output remains non-selectable/non-copyable in the integrated sidebar despite the selection implementation

- Overlap: residual
- Severity/status: major / static-exact
- Rust: rust/apps/dsh-gpui/src/main.rs:16083-16157 renders rows as static styled text and installs only key-down plus mouse-down focus handlers; exact-candidate grep finds no terminal_selection_text/terminal_cell_in_selection/terminal_word_selection use in main.rs.
- Oracle: packages/client/ui-sidebar-terminal/src/client/terminal.tsx:100-121 embeds xterm.js in the terminal surface; xterm provides pointer selection/copy behavior on rendered terminal output.
- Reproduction: Drag across terminal output in the native sidebar and attempt to copy a range. There is no integrated selection model or mouse-drag lifecycle; oracle xterm selects the range.

## Artifact guide

- `runtime-summary.json`, `pass-fail-matrix.json`, `result.json`: machine-readable conclusions.
- `runtime-terminal-e2e.jsonl`, `runtime-attach-abort.jsonl`, `runtime-lifecycle-probes.jsonl`: exact runtime frames/probe events.
- `static-analysis.json`, `static-grep-checks.txt`, `static-source-extracts.txt`: exact candidate/oracle evidence with file/line references.
- `terminal-file-stability.json`: mechanical fleet52-to-candidate terminal-scope comparison. Terminal controller, gateway stream server, GPUI main/terminal files are byte-identical; backend terminal blocks untouched by the only backend diff.
- `commands.log`, `logs/`: exact commands, lock/launch/probe timestamps, host stderr/stdout.
- Temporary `/tmp/dsh53-terminal-basic-lifecycle-host` and static extraction are removed after use; no binaries, node_modules, target dirs, or payload caches were copied.
