# terminal-basic-lifecycle-residual — fleet54 central 4e9cc501

## Verdict

**FAIL — 13 exact defects remain residual at `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057`.** No fleet45/fleet53 terminal defect in this lane was fixed; T45-9 remains fixed. No new terminal-scope defect was identified. Runtime positive lifecycle coverage passed, but shell ordering, roster ordering, and abrupt-attachment control-release failures were reproduced at runtime; the remaining defects are exact static oracle mismatches.

## Freshness, source identity, and serialization

- Candidate: `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057`; TypeScript oracle checkout `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.
- Binary build time: `2026-11-29T11:33:17.537254+00:00`; sha256/size/mtime matched `build-manifest.json` for both `dsh` and `dsh-gpui` (`binary-verification.json`).
- Runtime source root used by the corrected production-shaped Host launch: `/Users/devin/dsh-central-baea`, verified exact clean candidate in `runtime-events.jsonl` (`runtime-source`).
- Runtime lock: acquired `2026-11-29T11:54:35Z` with owner `lane=terminal-basic-lifecycle-residual pid=28169`, released `2026-11-29T11:59:38Z` after the corrected Host process tree exited.
- Corrected Host launches: host1 requested `2026-11-29T11:59:14Z`, ready `2026-11-29T11:59:17Z`; host2 requested `2026-11-29T11:59:32Z`, ready `2026-11-29T11:59:34Z`. Probe exits: `{'basic': 0, 'attach_abort': 0, 'lifecycle_main': 0, 'postrestart': 0}`.
- First attempt transparency: the inherited fleet53 probe harness used an empty synthetic runtime root. Exact launch evidence in `runtime-launch-shape.txt` shows the native shell passes a discovered install/source runtime root, while legacy payload materialization requires source-shaped `packages` plus `vendor`; an empty synthetic root is therefore not production-shaped at this candidate. `session/create` failed before any terminal probe. This harness setup failure is preserved in `logs/invalid-empty-runtime-first-attempt/`, was not counted as a product defect, and was corrected without editing product source by using `/Users/devin/dsh-central-baea` plus a lane-private symlinked payload home.

## Mechanical revalidation, not copied fleet53 conclusions

- `terminal-file-stability.json` proves every terminal controller/client model/gateway stream-server/GPUI terminal-presentation file inspected here is **byte-identical** between fleet53 central6839 and exact candidate 4e9cc501.
- The changed `rust/apps/dsh-gpui/src/main.rs` terminal-responsibility blocks are **exactly equal after the uniform -117 line shift**; the `rust/apps/web/src/backend.rs` attach block is exactly equal after its surrounding feature-insertion shift.
- `oracle-mechanical.json` records oracle file hashes and exact behavioral pattern hits; `static-source-extracts.txt` contains line-numbered exact candidate and oracle excerpts; `static-grep-checks.txt` records exact-candidate absences.

## Runtime pass/fail highlights

- **environment limits** — pass: cwd `/private/tmp/dsh54-terminal-basic-lifecycle-host/workspace`, input 65536, buffered 2097152, cols/rows 500/200, scrollback 1000.
- **shell discovery/default order** — fail: `terminal/shells` returned `['bash', 'zsh']` with paths `['/opt/homebrew/bin/bash', '/bin/zsh']`, but creation selected default `zsh` at `/bin/zsh`.
- **create/idempotency** — pass: `lane-e2e-terminal`; idempotent_equal=True.
- **attach/input/output/resize** — pass: snapshot writable=True; input ack sequence 1; output marker sequence 6; resize ack 2; gap errors 1.
- **close/list cleanup** — pass: list_after_close_count=0; exited close remaining ids ['order-a', 'order-c'].
- **close/create race** — pass: 16 iterations, leak_count=0, close finished before create count=4.
- **restart cleanup** — pass: host_alive_after_sigterm_wait=False; direct_child_survivor_count=0; postrestart_count=0.
- **list/watch ordering** — fail: created `['order-a', 'order-b', 'order-c']` but listed `['order-a', 'order-c', 'order-b']`.
- **abrupt attachment drop** — fail: state_broadcast=False, frame_count=0.

## Defects at exact candidate

### T53-1 — Shell discovery loses default-first and candidate order by sorting through BTreeMap

- Classification: **residual** (new regression after fleet45 (fleet45 exact source used Vec+HashSet and preserved default-first insertion order)); severity major; status static-exact.
- Rust candidate evidence: rust/crates/api/terminal-controller/src/units/u004b/shells.rs:120-139 inserts the preferred shell and candidates into BTreeMap then returns into_values(), so keys are emitted alphabetically rather than insertion ordered. With the default zsh and candidates zsh,bash,..., bash precedes zsh.
- Oracle evidence: packages/api/terminal-controller/src/shells.ts:48-76 documents default first and uses insertion-ordered JavaScript Map values; packages/api/terminal-controller/src/client/index.ts:181-184 falls back to result.value[0] as the selected shell.
- Reproduction: On a host whose environment default shell is zsh, call terminal/shells. The first row must be zsh/default; Rust returns alphabetically earlier bash first, so a fresh terminal or menu default can select the wrong shell.

### T45-1 — Abrupt attachment drop clears controller without broadcasting control release

- Classification: **residual** (residual); severity minor; status static-exact.
- Rust candidate evidence: rust/crates/api/terminal-controller/src/units/u004b/terminal.rs:835-848 Drop removes the follower and clears controller without broadcast_state; explicit detach at 787-823 broadcasts. rust/apps/web/src/backend.rs:3500-3523 places detach after the stream loop, while rust/crates/api/gateway/src/units/u001/stream_server.rs:455-464 cancels/fails streams and aborts done on socket close.
- Oracle evidence: packages/api/terminal-controller/src/terminal.ts:108-120 finally removes the follower, clears controller, broadcasts state, returns uplink, and joins input.
- Reproduction: Attach follower A then follower B; abruptly close B TCP/WebSocket carrier without logical cancel. A must receive state showing control released, but the Drop-only path publishes none.

### T45-2 — Host terminal list/watch order remains nondeterministic HashMap iteration

- Classification: **residual** (residual); severity minor; status static-exact.
- Rust candidate evidence: rust/crates/api/terminal-controller/src/units/u004b/controller.rs:137-143 stores terminals/pending/allocations in HashMap; list_from_owners at 1330-1357 collects unordered HashMap values.
- Oracle evidence: packages/api/terminal-controller/src/index.ts:178-183 reads insertion-ordered JavaScript Map values.
- Reproduction: Create terminals order-a, order-b, order-c and compare terminal/list or terminal/watch order across processes or hash seeds.

### T45-3 — Agent terminal capacity check remains non-atomic across concurrent opens

- Classification: **residual** (residual, changed/narrowed (owner.pending publication was added but the check/reservation race remains)); severity major; status static-exact.
- Rust candidate evidence: rust/crates/api/terminal-controller/src/units/u004b/controller.rs:428-478 calls require_capacity, scans agent control, and only then inserts owner.pending; no allocation_lock or single mutex covers the composite check-plus-reservation. Rust tasks run on a multi-threaded runtime, so two Agent opens (or Agent/user overlap) can both pass capacity before either pending insertion. require_capacity at 869-895 now counts pending, but that does not close the race.
- Oracle evidence: packages/api/terminal-controller/src/index.ts:222-243 and 409-432 execute check plus pending publication without interleaving in the single-threaded JavaScript runtime; owner.pending is visible before allocation awaits.
- Reproduction: With seven retained terminals at maxTerminals=8, start two concurrent Agent terminal opens before either publishes pending. Both can pass the capacity check and commit nine terminals.

### T52-13 — Host terminal/watch listeners are never removed after cancellation

- Classification: **residual** (residual newly carried forward from fleet52; pre-existing but absent from fleet45 rows); severity minor; status static-exact.
- Rust candidate evidence: rust/crates/api/terminal-controller/src/units/u004b/controller.rs:649-687 pushes every watch listener into owner rosters and the spawned task exits on cancellation, but no finally/removal path deletes the listener or empty roster entry.
- Oracle evidence: packages/api/terminal-controller/src/index.ts:278-301 uses try/finally to remove the abort listener, delete the roster listener, and delete the empty roster set.
- Reproduction: Open and cancel terminal/watch repeatedly, then create or update terminals. The Host owner roster vector retains every cancelled listener and keeps notifying stale Arc<Notify> entries, growing memory/work with watch count.

### T45-4 — Retry after terminal-list failure reuses the cached failure

- Classification: **residual** (residual); severity major; status static-exact.
- Rust candidate evidence: rust/crates/api/terminal-controller/src/units/u004c/model.rs:188-239 has no retry computation and always calls inventory.read(false); inventory.rs:68-80 returns cached failure when refresh is false.
- Oracle evidence: packages/api/terminal-controller/src/client/model.ts:124-134 computes retry from a non-idle phase and passes it to inventory.read(retry).
- Reproduction: Restore an existing terminal while discovery fails, restore connectivity, then click Retry; the cached failure is returned instead of a fresh list request.

### T45-5 — New terminal after exit/closure opens an additional tab instead of replacing the ended tab

- Classification: **residual** (residual); severity major; status static-exact.
- Rust candidate evidence: rust/apps/dsh-gpui/src/main.rs:15925-15941 wires terminal-new-ended to open_terminal(None); open_terminal at 13632-13681 always mints a fresh content id/open_content tab and only replaces a guide.
- Oracle evidence: packages/client/ui-sidebar-terminal/src/client/terminal.tsx:31-34 creates New terminal with openTab(..., replaceTab: true); lines 53-64 use it for ended terminals.
- Reproduction: Type exit in a terminal, wait for Process exited, click New terminal; the corpse remains and another terminal tab opens.

### T45-6 — Missing-terminal empty state and in-place replacement action are absent from the integrated GPUI body

- Classification: **residual** (residual); severity major; status static-exact.
- Rust candidate evidence: Exact-candidate grep finds no missingTerminal, terminal-new-missing, or TerminalBodyView use in rust/apps/dsh-gpui/src/main.rs. The integrated body renders issue only through the generic bottom error path at main.rs:16042-16055.
- Oracle evidence: packages/client/ui-sidebar-terminal/src/client/terminal.tsx:31-45 returns centered artwork, missingTerminal copy, and a primary New terminal button before rendering the screen.
- Reproduction: Bind/restore a sidebar tab to a terminal the Host no longer retains; the integrated body falls through to blank/normal screen plus footer error instead of the dedicated recovery empty state.

### T45-7 — Agent-terminal roster removal bypasses close-handler cleanup and leaves client attachments mounted

- Classification: **residual** (residual); severity major; status static-exact.
- Rust candidate evidence: rust/apps/dsh-gpui/src/main.rs:14198-14229 directly closes layout rows and removes views/presentations/scrolls; it never invokes the terminal close service or TerminalPresentation::unmount (rust/apps/dsh-gpui/src/terminal.rs:251-267).
- Oracle evidence: packages/client/ui-sidebar-terminal/src/client/index.ts:113-125 closes ended Agent tabs through sidebarRight.closeIn; ui-sidebar-right service.ts:453-464 invokes the registered close handler, and ui-sidebar-terminal/index.ts:76-78 routes it to webTerminals.close.
- Reproduction: Let an Agent-controlled terminal leave the roster while its sidebar tab exists; the tab disappears but the mounted TerminalView attachment/detach ownership is dropped without being called.

### T45-8 — Fresh terminal startup work is serialized rather than coalesced, so duplicate adopt/connect generations remain possible

- Classification: **residual** (residual, changed but not fixed); severity major; status static-exact.
- Rust candidate evidence: rust/crates/api/terminal-controller/src/units/u004c/client.rs:157-160 starts refresh when the model is created and model.rs:164-180 can start it again at mount. TerminalView has no creation/loading future fields (model.rs:105-126); refresh only takes operation_lock at 188-265, so the second call reruns after the first and adopt at 303-335 can spawn duplicate retain/connect generations.
- Oracle evidence: packages/api/terminal-controller/src/client/index.ts:112-117 also starts refresh at creation, but model.ts:124-134 returns an existing creation/loading promise before starting another operation, making factory and mount startup share one operation.
- Reproduction: Open a fresh terminal from the shell menu or shortcut. Factory-driven and mount-driven refresh overlap; after the serialized second refresh, duplicate retain/connect generations can interleave and leave the visible attachment read-only.

### T45-10 — Client dispose returns without attachment/stream/input cleanup quiescence

- Classification: **residual** (residual); severity major; status static-exact.
- Rust candidate evidence: rust/crates/api/terminal-controller/src/units/u004c/model.rs:727-766 aborts lifetime/attachments/tasks and returns; no detached-cleanup collection is tracked or awaited.
- Oracle evidence: packages/api/terminal-controller/src/client/model.ts:327-343 tracks each detached stream cleanup in detaching and dispose() awaits Promise.all(this.detaching).
- Reproduction: Mount a terminal with slow input/render or detach during output, then dispose the view/plugin. Dispose returns after cancellation signals rather than after active and detached stream iterators close.

### T45-11 — Integrated terminal keyboard/paste encoding remains simplified and does not use the xterm parity implementation

- Classification: **residual** (residual); severity major; status static-exact.
- Rust candidate evidence: rust/apps/dsh-gpui/src/main.rs:14096-14143 hard-codes a small key table: Shift+Tab still sends TAB, modified arrows/function keys are absent, and paste writes raw clipboard text. Exact-candidate grep finds no evaluate_terminal_key or terminal_paste_data use in main.rs even though u168c exports them.
- Oracle evidence: packages/client/ui-sidebar-terminal/src/client/terminal.tsx:100-121 constructs xterm.js and forwards xterm-encoded onData to model.write; xterm owns standard modified-key and paste encoding.
- Reproduction: Focus a terminal and press Shift+Tab or a modified arrow in an application reading key input. Oracle xterm emits the modified sequence; integrated GPUI sends the unmodified key. Bracketed-paste applications also do not receive the paste wrapper.

### T45-12 — Terminal output remains non-selectable/non-copyable in the integrated sidebar despite the selection implementation

- Classification: **residual** (residual); severity major; status static-exact.
- Rust candidate evidence: rust/apps/dsh-gpui/src/main.rs:15964-16040 renders rows as static styled text and installs only key-down plus mouse-down focus handlers; exact-candidate grep finds no terminal_selection_text/terminal_cell_in_selection/terminal_word_selection use in main.rs.
- Oracle evidence: packages/client/ui-sidebar-terminal/src/client/terminal.tsx:100-121 embeds xterm.js in the terminal surface; xterm provides pointer selection/copy behavior on rendered terminal output.
- Reproduction: Drag across terminal output in the native sidebar and attempt to copy a range. There is no integrated selection model or mouse-drag lifecycle; oracle xterm selects the range.

## Fixed/pass rows

- **T45-9 remains fixed**: `model.rs` is byte-identical to the fleet53 fixed implementation; close joins `operation_lock` before `remote.close` at `model.rs:705-710`.
- Sidebar localized copy keys and the single scaled cursor presentation remain pass-static; no copy-key or duplicate-cursor regression was found in the exact terminal blocks.
- Integrated GUI screenshot was not run: the sidebar presentation failures are exact integration absences in `main.rs` and do not need screenshot interpretation. Host wire runtime used the verified `dsh` binary.

## Artifact guide

- `result.json`, `runtime-summary.json`, `pass-fail-matrix.json`: machine-readable conclusions.
- `binary-verification.json`, `build-manifest-copy.json`, `runtime-launch-shape.txt`: exact binary freshness and production-shaped Host launch/input evidence.
- `runtime-terminal-e2e.jsonl`, `runtime-attach-abort.jsonl`, `runtime-lifecycle-probes.jsonl`, `runtime-events*.jsonl`: exact runtime frames/probe events.
- `terminal-file-stability.json`, `oracle-mechanical.json`, `static-analysis.json`, `static-grep-checks.txt`, `static-source-extracts.txt`: mechanical exact-candidate/oracle evidence.
- `exact-commands.txt`, `commands.log`, `logs/`: commands, timestamps, lock evidence, probe output, and the preserved invalid first harness attempt.
- Temporary `/tmp/dsh54-terminal-basic-lifecycle-host` may be removed after artifact generation; no binary, node_modules tree, target directory, or payload cache was copied into artifacts. The legacy payload was only symlinked inside lane temp state for production-shaped plugin resolution.
