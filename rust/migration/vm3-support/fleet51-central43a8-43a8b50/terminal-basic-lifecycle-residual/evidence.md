# fleet51 terminal-basic-lifecycle-residual evidence

Lane: `terminal-basic-lifecycle-residual`  
Candidate: `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0` (direct central `gpui-rust-rewrite` snapshot)  
Oracle checkout observed at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Artifact directory: `/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet51-central43a8-43a8b50/terminal-basic-lifecycle-residual`

## Method and freshness

Static comparison used exact immutable candidate source through `git show 43a8b500b647d1f89bd4100fd6a8a2da04bec9a0:path`; the mutable parent checkout was not used as evidence. Oracle comparison used the TypeScript/React checkout files excerpted in `oracle-source-extracts.txt`. No product source was edited; there were no cargo builds, broad suites, dependency installs, worktrees, commits, pushes, or PRs.

Binary freshness was verified before launch in `binary-verification.json`:

- manifest `candidate_commit`: exactly `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0`
- manifest `built_at`: `2026-11-29T09:24:01.185045+00:00`
- `dsh` sha256 `be62aee2580458e204500ab219d94e7d59dcc6fd544984ff34e035013b6ecea3`, size 58,126,752, mtime `2026-11-29T09:24:01.009701Z`
- `dsh-gpui` sha256 `cf5f032354012adb096204fa55e91c0b5eb1c6f6888c5e52fa1d6a26abd49a67`, size 59,335,840, mtime `2026-11-29T09:24:01.073174Z`
- verification time `2026-11-29T09:28:48.307228Z`; `/Users/devin/dsh-central-baea` HEAD also resolved to the exact candidate.

Runtime serialization used atomic mkdir `/tmp/dsh51-runtime-lock`; owner `terminal-basic-lifecycle-residual pid=56879`. Lock acquired `2026-11-29T09:32:58Z`, host1 ready `09:32:59Z`, host2 ready `09:33:15Z`, lock released `09:33:17Z` after host shutdown. All four probe programs exited 0 (`runtime-probe-exits.json`). No GUI or Host process was launched outside the lock.

## Mechanical candidate delta

The fleet50-to-candidate diff stat for terminal-relevant paths shows only `rust/apps/dsh-gpui/src/main.rs` and `rust/apps/web/src/backend.rs` changed. Zero added/removed lines containing `terminal` or `Terminal` appear in that diff (`fleet50-to-candidate-terminal-changed-lines.txt`). The terminal controller, client terminal implementation, GPUI terminal presentation, and gateway stream server files are byte-identical to fleet50 (`controller-file-stability.json`). The terminal-specific `open_terminal`, `close_terminal_tab`, `terminal_key`, `apply_terminal_roster`, `sync_terminal_retention`, and integrated-terminal-render-body blocks are byte-identical (`main-terminal-block-stability.json`). The backend terminal attach stream is unchanged in behavior; backend changes in this candidate are skills/working-directory projection code outside the terminal path.

## Runtime revalidation at exact candidate

- `terminal/shells` returned `[bash, zsh]`; the default terminal created without an explicit shell used `zsh`. This runtime-confirms the default-first ordering defect (T51-12).
- `terminal/environment`, create/idempotent create, websocket attach snapshot (`writable=true`), typed input ack sequence 1, end-to-end output marker `e2emarker71a243f8` at output sequence 10, resize ack sequence 2, sequence-gap rejection, rename, close/reclose, and list-after-close `[]` all completed (`runtime-terminal-e2e.jsonl`).
- Abrupt controller attachment TCP close produced `state_broadcast: false` and zero remaining-follower frames (`runtime-attach-abort.jsonl`), confirming T51-1.
- Exited-terminal close cleanup removed the exit-code-7 terminal. Sixteen close/create overlap iterations had `leak_count: 0` (four close-before-create rejections). Host SIGTERM/restart postlist count was zero (`runtime-lifecycle-probes.jsonl`).
- The single ordering sample happened to return `[order-a, order-b, order-c]`. That is not a pass: the implementation still collects unordered `HashMap` values, so insertion ordering is not guaranteed by contract (T51-2).

## Defects at exact candidate

### T51-1 — Abrupt attachment drop does not broadcast control release
- Classification: residual (fleet45 T45-1 / fleet50 T50-1); status `residual-static-exact`; mechanical check `T51-1_drop_lacks_control_release_broadcast=true`.
- Rust exact-candidate evidence: `rust/crates/api/terminal-controller/src/units/u004b/terminal.rs:835-849; rust/apps/web/src/backend.rs:3239-3252; rust/crates/api/gateway/src/units/u001/stream_server.rs:455-465`.
- Oracle evidence: `packages/api/terminal-controller/src/terminal.ts:108-121`.
- Reproduction: Attach follower A then B; abruptly close B TCP/WebSocket without logical detach. A must receive writable/control state; Drop clears controller without broadcast.

### T51-2 — Terminal list/watch order is nondeterministic
- Classification: residual (fleet45 T45-2 / fleet50 T50-2); status `residual-static-exact`; mechanical check `T51-2_terminal_list_hashmap_unordered=true`.
- Rust exact-candidate evidence: `rust/crates/api/terminal-controller/src/units/u004b/controller.rs:137-145,1330-1358`.
- Oracle evidence: `packages/api/terminal-controller/src/index.ts:178-183`.
- Reproduction: Create order-a/order-b/order-c and compare terminal/list order with creation order across processes/hash seeds.

### T51-3 — Agent terminal capacity check remains non-atomic across concurrent opens
- Classification: residual (fleet45 T45-3 / fleet50 T50-3); status `residual-static-exact`; mechanical check `T51-3_agent_capacity_check_not_atomic=true`.
- Rust exact-candidate evidence: `rust/crates/api/terminal-controller/src/units/u004b/controller.rs:411-485,869-900`.
- Oracle evidence: `packages/api/terminal-controller/src/index.ts:222-243,409-432`.
- Reproduction: With seven retained terminals at maxTerminals=8, start two concurrent Agent terminal opens before either commits; both can pass capacity before pending registration.

### T51-4 — Retry after terminal-list failure returns cached failure
- Classification: residual (fleet45 T45-4 / fleet50 T50-4); status `residual-static-exact`; mechanical check `T51-4_retry_after_list_failure_uses_cached_failure=true`.
- Rust exact-candidate evidence: `rust/crates/api/terminal-controller/src/units/u004c/model.rs:221-239; rust/crates/api/terminal-controller/src/units/u004c/inventory.rs:69-80`.
- Oracle evidence: `packages/api/terminal-controller/src/client/model.ts:119-153`.
- Reproduction: Open/restore existing terminal while discovery fails, restore connectivity, click Retry; cached failure is reused because refresh=false.

### T51-5 — Ended-terminal New terminal opens an additional tab instead of replacement
- Classification: residual (fleet45 T45-5 / fleet50 T50-5); status `residual-static-exact`; mechanical check `T51-5_ended_new_terminal_opens_additional_tab=true`.
- Rust exact-candidate evidence: `rust/apps/dsh-gpui/src/main.rs:13749-13799,16042-16059`.
- Oracle evidence: `packages/client/ui-sidebar-terminal/src/client/terminal.tsx:31-40,53-65`.
- Reproduction: Type exit, wait for Process exited, click New terminal; corpse remains and an additional tab is created.

### T51-6 — Missing-terminal recovery empty state is absent
- Classification: residual (fleet45 T45-6 / fleet50 T50-6); status `residual-static-exact`; mechanical check `T51-6_missing_terminal_recovery_absent=true`.
- Rust exact-candidate evidence: `rust/apps/dsh-gpui/src/main.rs:15936-16173`.
- Oracle evidence: `packages/client/ui-sidebar-terminal/src/client/terminal.tsx:31-45`.
- Reproduction: Restore/bind a tab to a terminal no longer retained; integrated UI shows normal/static screen plus footer error instead of dedicated recovery empty state.

### T51-7 — Agent roster removal bypasses close/unmount cleanup
- Classification: residual (fleet45 T45-7 / fleet50 T50-7); status `residual-static-exact`; mechanical check `T51-7_agent_roster_removal_bypasses_unmount=true`.
- Rust exact-candidate evidence: `rust/apps/dsh-gpui/src/main.rs:14292-14347; rust/apps/dsh-gpui/src/terminal.rs:251-267`.
- Oracle evidence: `packages/client/ui-sidebar-terminal/src/client/index.ts:113-125; packages/client/ui-sidebar-right/src/client/service.ts:453-464`.
- Reproduction: Let an Agent-controlled terminal leave roster while its tab exists; tab is removed without service close handling or TerminalPresentation::unmount detach cleanup.

### T51-8 — Startup refresh is not coalesced; fresh terminal can remain read-only
- Classification: residual (fleet45 T45-8 / fleet50 T50-8); status `residual-static-exact`; mechanical check `T51-8_refresh_starts_in_factory_and_mount_without_joined_operation=true`.
- Rust exact-candidate evidence: `rust/crates/api/terminal-controller/src/units/u004c/client.rs:145-160; rust/crates/api/terminal-controller/src/units/u004c/model.rs:164-190`.
- Oracle evidence: `packages/api/terminal-controller/src/client/model.ts:119-153`.
- Reproduction: Open a fresh terminal; factory refresh and mount refresh serialize rather than joining one creation/loading operation, so stale completion can leave state wrong.

### T51-9 — Dispose lacks cleanup quiescence
- Classification: residual (fleet45 T45-10 / fleet50 T50-9); status `residual-static-exact`; mechanical check `T51-9_dispose_lacks_cleanup_quiescence=true`.
- Rust exact-candidate evidence: `rust/crates/api/terminal-controller/src/units/u004c/model.rs:727-766; inventory.rs:266-275; roster.rs:257-277; client.rs:565-617`.
- Oracle evidence: `packages/api/terminal-controller/src/client/model.ts:304-343; client/inventory.ts:101-119; client/roster.ts:121-132`.
- Reproduction: Dispose during slow input/render/detach or roster load; Rust aborts/clears state without awaiting stream, pending inventory, roster, or attachment cleanup completion.

### T51-10 — Keyboard/paste encoding is not xterm parity
- Classification: residual (fleet45 T45-11 / fleet50 T50-10); status `residual-static-exact`; mechanical check `T51-10_keyboard_paste_not_xterm_parity=true`.
- Rust exact-candidate evidence: `rust/apps/dsh-gpui/src/main.rs:14205-14260; unused implementation rust/crates/client/ui-sidebar-terminal/src/units/u168c/input.rs:184-240,340-370`.
- Oracle evidence: `packages/client/ui-sidebar-terminal/src/client/terminal.tsx:72-121`.
- Reproduction: Focus terminal and press Shift+Tab/modified arrow or paste in bracketed-paste application; integrated GPUI sends simplified/raw data rather than xterm sequence/bracketed paste.

### T51-11 — Terminal output is not selectable/copyable like xterm
- Classification: residual (fleet45 T45-12 / fleet50 T50-11); status `residual-static-exact`; mechanical check `T51-11_output_selection_copy_absent=true`.
- Rust exact-candidate evidence: `rust/apps/dsh-gpui/src/main.rs:16083-16157; unused implementation rust/crates/client/ui-sidebar-terminal/src/units/u168c/selection.rs:130-180,442-490`.
- Oracle evidence: `packages/client/ui-sidebar-terminal/src/client/terminal.tsx:100-121`.
- Reproduction: Drag across terminal output and attempt to copy a range; no terminal selection lifecycle exists in integrated sidebar.

### T51-12 — Shell discovery ordering is alphabetic rather than default-first/discovery order
- Classification: new after fleet45; residual since fleet50 T50-12; status `residual-static-exact`; mechanical check `T51-12_shell_discovery_btreemap_alphabetic=true`.
- Rust exact-candidate evidence: `rust/crates/api/terminal-controller/src/units/u004b/shells.rs:120-140`.
- Oracle evidence: `packages/api/terminal-controller/src/shells.ts:48-77`.
- Reproduction: Run terminal/shells on a host whose default is zsh while bash exists; RPC/menu order is [bash,zsh] instead of preferred default first.

## Fixed or improved revalidation

- Fleet45 T45-9 close/create ordering remains fixed: exact `model.rs:705-710` joins the refresh/create critical section before `remote.close`; runtime close/create overlap had `leak_count: 0`.
- Attach baseline publication ordering remains fixed: exact `terminal.rs:235-258` broadcasts controller state before snapshot baseline insertion; runtime snapshot was writable.
- Explicit tab close invokes `TerminalPresentation::unmount` (`main.rs:13937-13973`), but agent-roster removal still bypasses it (T51-7).

## Pass/fail matrix

See machine-readable `pass-fail-matrix.json`. Overall lane status is **fail** with 12 open defects. No additional terminal-specific defect was newly introduced by central 43a8b500 relative to fleet50; the visual parity merge did not change the terminal lifecycle/presentation blocks.

## Artifact index

- `result.json`, `pass-fail-matrix.json`, `runtime-summary.json`, `static-analysis.json` — machine-readable conclusions.
- `static-source-extracts.txt`, `oracle-source-extracts.txt` — exact source/oracle excerpts with line numbers.
- `binary-verification.json`, `build-manifest-copy.json`, `controller-file-stability.json`, `main-terminal-block-stability.json`, `fleet50-to-candidate-terminal-diffstat.txt`, `fleet50-to-candidate-terminal-diff-index.txt`, `fleet50-to-candidate-terminal-changed-lines.txt` — freshness and exact-delta evidence.
- `runtime-terminal-e2e.jsonl`, `runtime-attach-abort.jsonl`, `runtime-lifecycle-probes.jsonl`, `runtime-events-host1.jsonl`, `runtime-events-host2.jsonl`, `logs/` — runtime evidence and exact timestamps.
- `host_supervisor.py`, `probe_basic.py`, `probe_attach_abort.py`, `probe_lifecycle.py`, `run-runtime-validation.sh`, `extract_static.py` — exact small validation harnesses. No binaries, node_modules, target directories, payload caches, or extraction trees are in the artifact.

## Commands

`commands.log` records the exact validation commands and the serialized runtime invocation.
