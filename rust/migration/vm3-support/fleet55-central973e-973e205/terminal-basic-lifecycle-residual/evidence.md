# fleet55 terminal-basic-lifecycle-residual evidence

Generated: `2026-11-29T12:31:37.992467Z`

## Scope and verdict

- Lane: `terminal-basic-lifecycle-residual`.
- Candidate: `973e20525b92dc7cd03d9f693c4dac30531dc9eb` (`gpui-rust-rewrite` direct central snapshot).
- Oracle TypeScript/React checkout: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.
- Verdict: **fail**; 13 defects remain/proven at exact candidate. Runtime host-wire probes completed successfully and confirmed the shell-order, roster-order, and abrupt-attach-release defects. Create/attach/input/output/resize/close/restart cleanup otherwise passed.
- Evidence-only constraints observed: no product source edits, commits, pushes, PRs, branch switches, cargo builds, dependency installs, or extra worktrees. Temporary `/tmp/dsh55-terminal-basic-lifecycle-host` was removed after copying small logs.

## Runtime freshness and serialization

- Binary manifest: `/Users/devin/dsh-fleet55-runtime/build-manifest.json`, candidate `973e20525b92dc7cd03d9f693c4dac30531dc9eb`, built at `2026-11-29T12:16:25.255056+00:00`.
- Verified `/Users/devin/dsh-fleet55-runtime/dsh` sha256 `df5df4789881795a4d2ff9a0eea0d618965aaabd88ce3957586b0e0d2ef3097b`, size 60,532,864, mtime `2026-11-29T12:16:25.071842+00:00`.
- Verified `/Users/devin/dsh-fleet55-runtime/dsh-gpui` sha256 `4376ae89b2c97ccebe54b06a84afb971749eeeeea830e8ae0d82308b58123f2a`, size 60,422,256, mtime `2026-11-29T12:16:25.150272+00:00`.
- Runtime lock `/tmp/dsh55-runtime-lock`: acquired `2026-11-29T12:28:42Z`, released `2026-11-29T12:29:07Z`; owner was `lane=terminal-basic-lifecycle-residual`, pid 73362.
- Host 1 launch `2026-11-29T12:28:42Z`, ready `2026-11-29T12:28:46Z`; Host 2 launch `2026-11-29T12:29:02Z`, ready `2026-11-29T12:29:04Z`. Probe exits: `{'basic': 0, 'attach_abort': 0, 'lifecycle_main': 0, 'postrestart': 0}`.
- Launch shape: exact verified `dsh` binary as `desktop-host /Users/devin/dsh-central-baea <lane-profile>` with the desktop control channel on fd 3. `/Users/devin/dsh-central-baea` was exact clean candidate `973e20525b92dc7cd03d9f693c4dac30531dc9eb` at launch; see `runtime-events-host1.jsonl`.
- The legacy plugin payload generation was lane-private symlinks plus a path-rewritten marker, not copied into artifacts.

## Runtime pass/fail evidence

- Environment: cwd `/private/tmp/dsh55-terminal-basic-lifecycle-host/workspace`, maxInputBytes=65536, maxBufferedBytes=2097152, maxCols=500, maxRows=200, scrollback=1000.
- **Fail** shell discovery order: `terminal/shells` returned `['bash', 'zsh']` / `['/opt/homebrew/bin/bash', '/bin/zsh']`, while creation selected default `zsh` at `/bin/zsh`.
- Pass create/idempotency: `lane-e2e-terminal`, idempotent equal `True`.
- Pass attach/input/output: snapshot writable `True`, input ack sequence `1`, marker output seen at sequence `9`.
- Pass resize and sequence-gap rejection: resize ack `2`, gap error frame count `1`.
- Pass explicit close/idempotent close/list cleanup: rows after close `0`.
- **Fail** roster ordering: created `['order-a', 'order-b', 'order-c']`, listed `['order-a', 'order-c', 'order-b']`.
- Pass explicit close of `order-b`: remaining `['order-a', 'order-c']`; pass exited close cleanup: remaining `['order-a', 'order-c']`.
- **Fail** abrupt attachment drop: second controller TCP close produced state broadcast `False` and `0` frames on the surviving follower.
- Pass close/create overlap cleanup: 16 iterations, leaks `0`, close-before-create responses `3`.
- Pass restart cleanup: Host absent after SIGTERM `True`, direct child survivors `0`, post-restart inventory rows `0`.

## Exact-candidate static comparison method

- Rust evidence used `git show 973e20525b92dc7cd03d9f693c4dac30531dc9eb:<path>` only; no mutable parent checkout source.
- Oracle evidence uses exact line excerpts in `oracle-source-extracts.txt` and token-checked machine excerpts in `oracle-mechanical.json`.
- Eight of ten terminal-relevant files are byte-identical to fleet54; `main.rs` and `backend.rs` changed for post-fleet54 product work. This lane did not infer sameness from the whole files: `gpui-terminal-function-stability.json` proves `open_terminal`, `terminal_key`, `close_key_in_layout`, `apply_terminal_roster`, `ensure_terminal_watch`, and `sync_terminal_retention` are byte-identical function bodies after line shifts, while absence scans re-verified missing xterm/selection/empty-state integrations at 973e2052.
- `backend.rs` changed, but the exact terminal attach generator still places `attachment.detach().await` after the output loop at lines 3671-3681; runtime independently reconfirmed the Drop-only release-broadcast failure.

## Defects at exact candidate

### T53-1 — Shell discovery loses default-first and candidate order by sorting through BTreeMap

- Classification: **residual** at fleet55; fleet45 overlap: new regression after fleet45 (fleet45 exact source used Vec+HashSet and preserved default-first insertion order); severity major; evidence type static-exact+runtime-correlated.
- Rust candidate evidence: rust/crates/api/terminal-controller/src/units/u004b/shells.rs:120-139 inserts the preferred shell and candidates into BTreeMap then returns into_values(), so keys are emitted alphabetically rather than insertion ordered. With the default zsh and candidates zsh,bash,..., bash precedes zsh.
- Oracle evidence: packages/api/terminal-controller/src/shells.ts:48-76 documents default first and uses insertion-ordered JavaScript Map values; packages/api/terminal-controller/src/client/index.ts:181-184 falls back to result.value[0] as the selected shell.
- Reproduction: On a host whose environment default shell is zsh, call terminal/shells. The first row must be zsh/default; Rust returns alphabetically earlier bash first, so a fresh terminal or menu default can select the wrong shell.

### T45-1 — Abrupt attachment drop clears controller without broadcasting control release

- Classification: **residual** at fleet55; fleet45 overlap: residual; severity minor; evidence type static-exact+runtime-correlated.
- Rust candidate evidence: rust/crates/api/terminal-controller/src/units/u004b/terminal.rs:835-848 Drop removes the follower and clears controller without broadcast_state; explicit detach at 787-823 broadcasts. rust/apps/web/src/backend.rs:3671-3681 places detach after the stream loop, while rust/crates/api/gateway/src/units/u001/stream_server.rs:455-464 cancels/fails streams and aborts done on socket close.
- Oracle evidence: packages/api/terminal-controller/src/terminal.ts:108-120 finally removes the follower, clears controller, broadcasts state, returns uplink, and joins input.
- Reproduction: Attach follower A then follower B; abruptly close B TCP/WebSocket carrier without logical cancel. A must receive state showing control released, but the Drop-only path publishes none.

### T45-2 — Host terminal list/watch order remains nondeterministic HashMap iteration

- Classification: **residual** at fleet55; fleet45 overlap: residual; severity minor; evidence type static-exact+runtime-correlated.
- Rust candidate evidence: rust/crates/api/terminal-controller/src/units/u004b/controller.rs:137-143 stores terminals/pending/allocations in HashMap; list_from_owners at 1330-1357 collects unordered HashMap values.
- Oracle evidence: packages/api/terminal-controller/src/index.ts:178-183 reads insertion-ordered JavaScript Map values.
- Reproduction: Create terminals order-a, order-b, order-c and compare terminal/list or terminal/watch order across processes or hash seeds.

### T45-3 — Agent terminal capacity check remains non-atomic across concurrent opens

- Classification: **residual** at fleet55; fleet45 overlap: residual, changed/narrowed (owner.pending publication was added but the check/reservation race remains); severity major; evidence type static-exact.
- Rust candidate evidence: rust/crates/api/terminal-controller/src/units/u004b/controller.rs:428-478 calls require_capacity, scans Agent control, inserts agent_pending at 470-474, and only then calls begin_pending at 478 (pending insertion at 1010-1017); no allocation_lock or single mutex covers the composite check-plus-reservation. Rust tasks run on a multi-threaded runtime, so two Agent opens (or Agent/user overlap) can both pass capacity before either reservation. require_capacity at 869-895 counts already published pending rows, but that does not close the race.
- Oracle evidence: packages/api/terminal-controller/src/index.ts:222-243 performs the capacity/control scan and agentPending.add without interleaving in the single-threaded JavaScript runtime; allocate at 409-432 publishes owner.pending before the first allocation await.
- Reproduction: With seven retained terminals at maxTerminals=8, start two concurrent Agent terminal opens before either publishes pending. Both can pass the capacity check and commit nine terminals.

### T52-13 — Host terminal/watch listeners are never removed after cancellation

- Classification: **residual** at fleet55; fleet45 overlap: residual newly carried forward from fleet52; pre-existing but absent from fleet45 rows; severity minor; evidence type static-exact.
- Rust candidate evidence: rust/crates/api/terminal-controller/src/units/u004b/controller.rs:649-687 pushes every watch listener into owner rosters and the spawned task exits on cancellation, but no finally/removal path deletes the listener or empty roster entry.
- Oracle evidence: packages/api/terminal-controller/src/index.ts:278-301 uses try/finally to remove the abort listener, delete the roster listener, and delete the empty roster set.
- Reproduction: Open and cancel terminal/watch repeatedly, then create or update terminals. The Host owner roster vector retains every cancelled listener and keeps notifying stale Arc<Notify> entries, growing memory/work with watch count.

### T45-4 — Retry after terminal-list failure reuses the cached failure

- Classification: **residual** at fleet55; fleet45 overlap: residual; severity major; evidence type static-exact.
- Rust candidate evidence: rust/crates/api/terminal-controller/src/units/u004c/model.rs:188-239 has no retry computation and always calls inventory.read(false); inventory.rs:68-80 returns cached failure when refresh is false.
- Oracle evidence: packages/api/terminal-controller/src/client/model.ts:124-134 computes retry from a non-idle phase and passes it to inventory.read(retry).
- Reproduction: Restore an existing terminal while discovery fails, restore connectivity, then click Retry; the cached failure is returned instead of a fresh list request.

### T45-5 — New terminal after exit/closure opens an additional tab instead of replacing the ended tab

- Classification: **residual** at fleet55; fleet45 overlap: residual; severity major; evidence type static-exact.
- Rust candidate evidence: rust/apps/dsh-gpui/src/main.rs:15876-15892 wires terminal-new-ended to open_terminal(None); open_terminal at 13583-13632 always mints a fresh content id/open_content tab and only replaces a guide.
- Oracle evidence: packages/client/ui-sidebar-terminal/src/client/terminal.tsx:31-34 creates New terminal with openTab(..., replaceTab: true); lines 53-64 use it for ended terminals.
- Reproduction: Type exit in a terminal, wait for Process exited, click New terminal; the corpse remains and another terminal tab opens.

### T45-6 — Missing-terminal empty state and in-place replacement action are absent from the integrated GPUI body

- Classification: **residual** at fleet55; fleet45 overlap: residual; severity major; evidence type static-exact.
- Rust candidate evidence: Exact-candidate grep finds no missingTerminal, terminal-new-missing, or TerminalBodyView use in rust/apps/dsh-gpui/src/main.rs. The integrated body renders issue only through the generic bottom error path at main.rs:15993-16007.
- Oracle evidence: packages/client/ui-sidebar-terminal/src/client/terminal.tsx:31-45 returns centered artwork, missingTerminal copy, and a primary New terminal button before rendering the screen.
- Reproduction: Bind/restore a sidebar tab to a terminal the Host no longer retains; the integrated body falls through to blank/normal screen plus footer error instead of the dedicated recovery empty state.

### T45-7 — Agent-terminal roster removal bypasses close-handler cleanup and leaves client attachments mounted

- Classification: **residual** at fleet55; fleet45 overlap: residual; severity major; evidence type static-exact.
- Rust candidate evidence: rust/apps/dsh-gpui/src/main.rs:14126-14180 directly closes layout rows and removes views/presentations/scrolls; it never invokes the terminal close service or TerminalPresentation::unmount (rust/apps/dsh-gpui/src/terminal.rs:262-266).
- Oracle evidence: packages/client/ui-sidebar-terminal/src/client/index.ts:113-125 closes ended Agent tabs through sidebarRight.closeIn; ui-sidebar-right service.ts:453-464 invokes the registered close handler, and ui-sidebar-terminal/index.ts:76-78 routes it to webTerminals.close.
- Reproduction: Let an Agent-controlled terminal leave the roster while its sidebar tab exists; the tab disappears but the mounted TerminalView attachment/detach ownership is dropped without being called.

### T45-8 — Fresh terminal startup work is serialized rather than coalesced, so duplicate adopt/connect generations remain possible

- Classification: **residual** at fleet55; fleet45 overlap: residual, changed but not fixed; severity major; evidence type static-exact.
- Rust candidate evidence: rust/crates/api/terminal-controller/src/units/u004c/client.rs:157-160 starts refresh when the model is created and model.rs:164-180 can start it again at mount. TerminalView has no creation/loading future fields (model.rs:105-126); refresh only takes operation_lock at 188-265, so the second call reruns after the first and adopt at 303-335 can spawn duplicate retain/connect generations.
- Oracle evidence: packages/api/terminal-controller/src/client/index.ts:112-117 also starts refresh at creation, but model.ts:124-134 returns an existing creation/loading promise before starting another operation, making factory and mount startup share one operation.
- Reproduction: Open a fresh terminal from the shell menu or shortcut. Factory-driven and mount-driven refresh overlap; after the serialized second refresh, duplicate retain/connect generations can interleave and leave the visible attachment read-only.

### T45-10 — Client dispose returns without attachment/stream/input cleanup quiescence

- Classification: **residual** at fleet55; fleet45 overlap: residual; severity major; evidence type static-exact.
- Rust candidate evidence: rust/crates/api/terminal-controller/src/units/u004c/model.rs:727-766 aborts lifetime/attachments/tasks and returns; no detached-cleanup collection is tracked or awaited.
- Oracle evidence: packages/api/terminal-controller/src/client/model.ts:327-343 tracks each detached stream cleanup in detaching and dispose() awaits Promise.all(this.detaching).
- Reproduction: Mount a terminal with slow input/render or detach during output, then dispose the view/plugin. Dispose returns after cancellation signals rather than after active and detached stream iterators close.

### T45-11 — Integrated terminal keyboard/paste encoding remains simplified and does not use the xterm parity implementation

- Classification: **residual** at fleet55; fleet45 overlap: residual; severity major; evidence type static-exact.
- Rust candidate evidence: rust/apps/dsh-gpui/src/main.rs:14047-14093 hard-codes a small key table: Shift+Tab still sends TAB, modified arrows/function keys are absent, and paste writes raw clipboard text. Exact-candidate grep finds no evaluate_terminal_key or terminal_paste_data use in main.rs even though u168c exports them.
- Oracle evidence: packages/client/ui-sidebar-terminal/src/client/terminal.tsx:100-121 constructs xterm.js and forwards xterm-encoded onData to model.write; xterm owns standard modified-key and paste encoding.
- Reproduction: Focus a terminal and press Shift+Tab or a modified arrow in an application reading key input. Oracle xterm emits the modified sequence; integrated GPUI sends the unmodified key. Bracketed-paste applications also do not receive the paste wrapper.

### T45-12 — Terminal output remains non-selectable/non-copyable in the integrated sidebar despite the selection implementation

- Classification: **residual** at fleet55; fleet45 overlap: residual; severity major; evidence type static-exact.
- Rust candidate evidence: rust/apps/dsh-gpui/src/main.rs:15899-15991 renders rows as static styled text and installs only key-down plus mouse-down focus handlers at 15957-15964; exact-candidate grep finds no terminal_selection_text/terminal_cell_in_selection/terminal_word_selection use in main.rs.
- Oracle evidence: packages/client/ui-sidebar-terminal/src/client/terminal.tsx:100-121 embeds xterm.js in the terminal surface; xterm provides pointer selection/copy behavior on rendered terminal output.
- Reproduction: Drag across terminal output in the native sidebar and attempt to copy a range. There is no integrated selection model or mouse-drag lifecycle; oracle xterm selects the range.

## Fixed/pass rows

- **T45-9 remains fixed/pass-static**: `model.rs` is byte-identical to fleet54 and close joins `operation_lock` before `remote.close` at exact candidate lines 705-710.
- Sidebar localized terminal copy keys are present in `rust/crates/client/ui-sidebar-terminal/src/units/u168c/locales.rs` lines 53-114 (`terminal-locales-extract.txt`); no English copy-key regression was found.
- Single scaled cursor presentation remains pass-static: one `cursor_fill` use path at `main.rs:15915-15980`, with no second inner cursor evidence.
- Integrated GUI screenshot: **not run**. The sidebar failures are exact integration absences in `main.rs` and the relevant GPUI terminal functions are byte-identical to fleet54; host-wire runtime used the verified `dsh` binary. No screenshot pixels are needed to prove missing `missingTerminal`, xterm-encoding, or selection integration.

## Artifact guide

- `result.json`, `runtime-summary.json`, `pass-fail-matrix.json`: machine-readable verdicts.
- `binary-verification.json`, `build-manifest-copy.json`, `runtime-launch-shape.txt`: exact binary freshness and launch-shape evidence.
- `runtime-terminal-e2e.jsonl`, `runtime-attach-abort.jsonl`, `runtime-lifecycle-probes.jsonl`, `runtime-events-host1.jsonl`, `runtime-events-host2.jsonl`: runtime wire/control evidence.
- `static-analysis.json`, `static-mechanical-checks.json`, `static-source-extracts.txt`, `static-grep-checks.txt`, `terminal-file-stability.json`, `gpui-terminal-function-stability.json`: exact-candidate Rust evidence.
- `oracle-mechanical.json`, `oracle-source-extracts.txt`, `terminal-locales-extract.txt`: oracle/localization evidence.
- `exact-commands.txt`, `commands.log`, `logs/`: commands, timestamps, lock evidence, probe output, host2 small logs, and temp cleanup time.
- `relevant-diff-from-fleet54.txt`: scoped fleet54-to-candidate diff summary showing the changed files and why terminal revalidation focused on exact terminal blocks.

## Note on artifact-generation command error

One early command-record heredoc was malformed because it nested the same delimiter; it only failed to write the command record and attempted literal `{art}` paths that do not exist. It did not alter product source or validation runtime state. The corrected command record is present.

## Runtime implementation note

`logs/host2-stderr.log` includes a generic legacy-module warning for `@deepseek-ai/dsh-api-terminal-controller`, but the runtime evidence is not oracle-plugin evidence: exact candidate `rust/apps/web/src/backend.rs` constructs and stores `Arc<TerminalController<LocalTerminalRuntime>>` at lines 2321 and 2592-2594 and routes `terminal/*` RPCs through that native controller at lines 3536-3681 (excerpt appended to `static-source-extracts.txt`). The observed bash-before-zsh ordering, HashMap roster order, and missing abrupt-detach broadcast are also opposite to the TypeScript oracle and match the Rust implementation.
