# fleet52 terminal-basic-lifecycle-residual evidence

Lane: `terminal-basic-lifecycle-residual`  
Candidate: `c9ff5b7565c004d124b2c523119c712b01256938` (exact direct central `gpui-rust-rewrite` snapshot)  
Oracle checkout: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` at `/Users/devin/repos/deepseek-harness`  
Artifact started: `2026-11-29T10:00:54Z`  

## Method, freshness, and runtime serialization

- Static Rust evidence used only immutable exact-source reads (`git show c9ff5b7565c004d124b2c523119c712b01256938:path`). The mutable parent checkout (`57a22bc1c9747bb065bf72aa8a7435697f503641`) was not evidence and was never switched or edited.
- Oracle evidence is excerpted with line numbers in `oracle-source-extracts.txt`. Candidate evidence is in `static-source-extracts.txt`; mechanical checks and results are in `static-analysis.json`.
- Binary manifest exact candidate was verified before launch at `2026-11-29T10:09:34.992201Z`: built `2026-11-29T09:59:45.796335+00:00`; `dsh` sha256 `696a3b4f4feb43f4f23c468dbd2679fda328a9908a416c3d4ee13eeb6cc47f40`; `dsh-gpui` sha256 `a4e46b5376732fe9624fa790c14389fb3770b159a9058bd7489ee1ba08215746`. See `binary-verification.json`.
- Runtime serialization used mkdir `/tmp/dsh52-runtime-lock`; this lane acquired it at `2026-11-29T10:16:26Z` as pid 53935 and released it at `2026-11-29T10:16:46Z` only after Host shutdown. Lock contention before acquisition is in `logs/runtime-lock-wait.jsonl`.
- Host launch requested `2026-11-29T10:16:26Z`, ready `2026-11-29T10:16:27Z`; post-restart Host ready `2026-11-29T10:16:44Z`. No GUI process was launched. Runtime JSONL was compacted by replacing large screen payloads with length+sha256 digests; semantic fields needed for the matrix remain intact.
- No product source was edited; no commit, push, PR, branch switch, cargo build, dependency install, broad test suite, or extra worktree occurred.

## Mechanical candidate delta since fleet51

- `terminal-file-stability.json`: all 13 terminal controller/client/GPUI/terminal-helper/stream-server files are byte-identical between fleet51 `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0` and exact candidate c9ff5b75.
- `rust/apps/web/src/backend.rs` grew elsewhere, but `backend-terminal-block-stability.json` proves `terminal_attach_stream` and all terminal endpoint registrations are byte-identical. Thus fleet51 terminal evidence was not copied blindly: each defect was rechecked mechanically at exact c9ff5b75, and runtime was rerun against the c9ff5b75 binary.

## Runtime revalidation at exact candidate

- `terminal/shells` returned `['bash', 'zsh']` / `['/opt/homebrew/bin/bash', '/bin/zsh']` while the login shell and the shell selected by direct create were zsh. This confirms the ordering defect `T52-12`; direct RPC create without an explicit shell still used zsh, but UI discovery/default selection consumes the wrongly ordered list.
- create/idempotent create passed (`idempotent_equal=True`); attach snapshot `writable=True`; typed input ack sequence `1`; end-to-end output marker observed at output sequence `7`; resize ack sequence `2`; sequence gap produced `1` error frame; repeated close succeeded and list-after-close count was `0`.
- Abrupt controller attachment TCP close produced `state_broadcast=False` with `0` follower frames, confirming `T52-1` at runtime.
- Explicit close removed `order-b` (`ids_after=['order-a', 'order-c']`); exited-terminal close left only `['order-a', 'order-c']`; 16 close/create overlap iterations had `leak_count=0` with `4` close-before-create completions.
- Host SIGTERM/restart postlist count was `0`; three direct `/bin/zsh -i` terminal children and the node child were gone after a 3000 ms grace (`direct_child_survivor_count=0`).
- The single list ordering sample happened to match `['order-a', 'order-b', 'order-c']`. That is not a pass because the implementation still collects unordered HashMap values (`T52-2`).

## Defects at exact candidate

### T52-1 — Abrupt attachment drop does not broadcast control release
- Fleet45 overlap/classification: residual (fleet45 T45-1 / fleet51 T51-1); status `residual-static-exact`; severity major; mechanical check `T52-1_drop_lacks_control_release_broadcast=true`.
- Rust exact-candidate evidence: `rust/crates/api/terminal-controller/src/units/u004b/terminal.rs:835-849; rust/apps/web/src/backend.rs:3390-3445; rust/crates/api/gateway/src/units/u001/stream_server.rs:455-465`.
- Oracle evidence: `packages/api/terminal-controller/src/terminal.ts:108-121`.
- Reproduction: Attach follower A then B; abruptly close B TCP/WebSocket without logical detach. A must receive writable/control state; Drop clears controller without broadcast.
- Runtime confirmation: `state_broadcast=false`, `frame_count=0` in `runtime-attach-abort.jsonl`.

### T52-2 — Terminal list/watch order is nondeterministic
- Fleet45 overlap/classification: residual (fleet45 T45-2 / fleet51 T51-2); status `residual-static-exact`; severity major; mechanical check `T52-2_terminal_list_hashmap_unordered=true`.
- Rust exact-candidate evidence: `rust/crates/api/terminal-controller/src/units/u004b/controller.rs:137-145,1330-1358`.
- Oracle evidence: `packages/api/terminal-controller/src/index.ts:178-183`.
- Reproduction: Create order-a/order-b/order-c and compare terminal/list order with creation order across processes/hash seeds.

### T52-3 — Agent terminal capacity check remains non-atomic across concurrent opens
- Fleet45 overlap/classification: residual (fleet45 T45-3 / fleet51 T51-3); status `residual-static-exact`; severity major; mechanical check `T52-3_agent_capacity_check_not_atomic=true`.
- Rust exact-candidate evidence: `rust/crates/api/terminal-controller/src/units/u004b/controller.rs:411-485,869-900`.
- Oracle evidence: `packages/api/terminal-controller/src/index.ts:222-243,409-432`.
- Reproduction: With seven retained terminals at maxTerminals=8, start two concurrent Agent terminal opens before either commits; both can pass capacity before pending registration.

### T52-4 — Retry after terminal-list failure returns cached failure
- Fleet45 overlap/classification: residual (fleet45 T45-4 / fleet51 T51-4); status `residual-static-exact`; severity major; mechanical check `T52-4_retry_after_list_failure_uses_cached_failure=true`.
- Rust exact-candidate evidence: `rust/crates/api/terminal-controller/src/units/u004c/model.rs:221-239; rust/crates/api/terminal-controller/src/units/u004c/inventory.rs:69-80`.
- Oracle evidence: `packages/api/terminal-controller/src/client/model.ts:119-153`.
- Reproduction: Open/restore existing terminal while discovery fails, restore connectivity, click Retry; cached failure is reused because refresh=false.

### T52-5 — Ended-terminal New terminal opens an additional tab instead of replacement
- Fleet45 overlap/classification: residual (fleet45 T45-5 / fleet51 T51-5); status `residual-static-exact`; severity major; mechanical check `T52-5_ended_new_terminal_opens_additional_tab=true`.
- Rust exact-candidate evidence: `rust/apps/dsh-gpui/src/main.rs:13749-13799,16042-16059`.
- Oracle evidence: `packages/client/ui-sidebar-terminal/src/client/terminal.tsx:31-40,53-65`.
- Reproduction: Type exit, wait for Process exited, click New terminal; corpse remains and an additional tab is created.

### T52-6 — Missing-terminal recovery empty state is absent
- Fleet45 overlap/classification: residual (fleet45 T45-6 / fleet51 T51-6); status `residual-static-exact`; severity major; mechanical check `T52-6_missing_terminal_recovery_absent=true`.
- Rust exact-candidate evidence: `rust/apps/dsh-gpui/src/main.rs:15936-16173`.
- Oracle evidence: `packages/client/ui-sidebar-terminal/src/client/terminal.tsx:31-45`.
- Reproduction: Restore/bind a tab to a terminal no longer retained; integrated UI shows normal/static screen plus footer error instead of dedicated recovery empty state.

### T52-7 — Agent roster removal bypasses close/unmount cleanup
- Fleet45 overlap/classification: residual (fleet45 T45-7 / fleet51 T51-7); status `residual-static-exact`; severity major; mechanical check `T52-7_agent_roster_removal_bypasses_unmount=true`.
- Rust exact-candidate evidence: `rust/apps/dsh-gpui/src/main.rs:14292-14347; rust/apps/dsh-gpui/src/terminal.rs:251-267`.
- Oracle evidence: `packages/client/ui-sidebar-terminal/src/client/index.ts:113-125; packages/client/ui-sidebar-right/src/client/service.ts:453-464`.
- Reproduction: Let an Agent-controlled terminal leave roster while its tab exists; tab is removed without service close handling or TerminalPresentation::unmount detach cleanup.

### T52-8 — Startup refresh is not coalesced; fresh terminal can remain read-only
- Fleet45 overlap/classification: residual (fleet45 T45-8 / fleet51 T51-8); status `residual-static-exact`; severity major; mechanical check `T52-8_refresh_starts_in_factory_and_mount_without_joined_operation=true`.
- Rust exact-candidate evidence: `rust/crates/api/terminal-controller/src/units/u004c/client.rs:145-160; rust/crates/api/terminal-controller/src/units/u004c/model.rs:164-190`.
- Oracle evidence: `packages/api/terminal-controller/src/client/model.ts:119-153`.
- Reproduction: Open a fresh terminal; factory refresh and mount refresh serialize rather than joining one creation/loading operation, so stale completion can leave state wrong.

### T52-9 — Dispose lacks cleanup quiescence
- Fleet45 overlap/classification: residual (fleet45 T45-10 / fleet51 T51-9); status `residual-static-exact`; severity major; mechanical check `T52-9_dispose_lacks_cleanup_quiescence=true`.
- Rust exact-candidate evidence: `rust/crates/api/terminal-controller/src/units/u004c/model.rs:727-766; inventory.rs:266-275; roster.rs:257-277; client.rs:565-617`.
- Oracle evidence: `packages/api/terminal-controller/src/client/model.ts:304-343; client/inventory.ts:101-119; client/roster.ts:121-132`.
- Reproduction: Dispose during slow input/render/detach or roster load; Rust aborts/clears state without awaiting stream, pending inventory, roster, or attachment cleanup completion.

### T52-10 — Keyboard/paste encoding is not xterm parity
- Fleet45 overlap/classification: residual (fleet45 T45-11 / fleet51 T51-10); status `residual-static-exact`; severity major; mechanical check `T52-10_keyboard_paste_not_xterm_parity=true`.
- Rust exact-candidate evidence: `rust/apps/dsh-gpui/src/main.rs:14205-14260; unused implementation rust/crates/client/ui-sidebar-terminal/src/units/u168c/input.rs:184-240,340-370`.
- Oracle evidence: `packages/client/ui-sidebar-terminal/src/client/terminal.tsx:72-121`.
- Reproduction: Focus terminal and press Shift+Tab/modified arrow or paste in bracketed-paste application; integrated GPUI sends simplified/raw data rather than xterm sequence/bracketed paste.

### T52-11 — Terminal output is not selectable/copyable like xterm
- Fleet45 overlap/classification: residual (fleet45 T45-12 / fleet51 T51-11); status `residual-static-exact`; severity major; mechanical check `T52-11_output_selection_copy_absent=true`.
- Rust exact-candidate evidence: `rust/apps/dsh-gpui/src/main.rs:16083-16157; unused implementation rust/crates/client/ui-sidebar-terminal/src/units/u168c/selection.rs:130-180,442-490`.
- Oracle evidence: `packages/client/ui-sidebar-terminal/src/client/terminal.tsx:100-121`.
- Reproduction: Drag across terminal output and attempt to copy a range; no terminal selection lifecycle exists in integrated sidebar.

### T52-12 — Shell discovery ordering is alphabetic rather than default-first/discovery order
- Fleet45 overlap/classification: new after fleet45; residual since fleet51 T51-12; status `residual-static-exact`; severity major; mechanical check `T52-12_shell_discovery_btreemap_alphabetic=true`.
- Rust exact-candidate evidence: `rust/crates/api/terminal-controller/src/units/u004b/shells.rs:120-140`.
- Oracle evidence: `packages/api/terminal-controller/src/shells.ts:48-77`.
- Reproduction: Run terminal/shells on a host whose default is zsh while bash exists; RPC/menu order is [bash,zsh] instead of preferred default first.
- Runtime confirmation: `terminal/shells` returned `[bash,zsh]` on this zsh-default host.

### T52-13 — Host terminal/watch listeners are never removed after cancellation
- Fleet45 overlap/classification: newly identified at fleet52; pre-existing but absent from fleet45 rows; status `residual-static-exact`; severity minor; mechanical check `T52-13_host_watch_listener_not_removed_on_cancellation=true`.
- Rust exact-candidate evidence: `rust/crates/api/terminal-controller/src/units/u004b/controller.rs:648-690`.
- Oracle evidence: `packages/api/terminal-controller/src/index.ts:277-301`.
- Reproduction: Open and cancel terminal/watch repeatedly; the Host owner roster vector retains every cancelled listener and keeps notifying stale Arc<Notify> entries because the spawned task has no removal/finally path.

## Fixed or improved revalidation

- Fleet45 T45-9 (client close/create ordering) remains fixed: `model.rs:705-710` joins the refresh/create critical section before `remote.close`; runtime close/create overlap had zero leaks.
- Attach baseline publication remains fixed: `terminal.rs:225-258` broadcasts controller state to existing followers before baseline insertion; runtime snapshot was writable.
- User close/create overlap and post-spawn cancellation cleanup remain fixed at runtime: 16/16 races cleaned, including four close-before-create completions.
- Explicit tab close invokes `TerminalPresentation::unmount` (`main.rs:13937-13973`), but Agent-roster removal still bypasses it (`T52-7`).
- Single scaled cursor remains fixed: `cursor_fill` is created once and consumed once (`main.rs:16081,16146`).

## Pass/fail matrix

See machine-readable `pass-fail-matrix.json`. Overall lane status is **fail** with 13 open defects: 11 residual fleet45-overlap rows (two partially changed), one post-fleet45 shell-ordering regression, and one newly identified pre-existing Host watch-listener cleanup leak.

## Artifact index

- Machine-readable: `result.json`, `pass-fail-matrix.json`, `runtime-summary.json`, `static-analysis.json`, `binary-verification.json`, `repo-heads.json`, `terminal-file-stability.json`, `backend-terminal-block-stability.json`.
- Exact excerpts: `static-source-extracts.txt`, `oracle-source-extracts.txt`, `shell-environment-extract.txt`, `static-focused-extracts.txt`.
- Runtime: `runtime-terminal-e2e.jsonl`, `runtime-attach-abort.jsonl`, `runtime-lifecycle-probes.jsonl`, `runtime-events-host1.jsonl`, `runtime-events-host2.jsonl`, `runtime-probe-exits.json`, `logs/`.
- Harnesses/commands: `host_supervisor.py`, `probe_basic.py`, `probe_attach_abort.py`, `probe_lifecycle.py`, `run-runtime-validation.sh`, `extract_static.py`, `commands.log`.
- No binaries, node_modules, isolated-home payload caches, target directories, extraction trees, or large runtime state are in the artifact. No screenshot was produced because validation used the serialized headless Host wire probes; sidebar presentation failures are exact-static oracle mismatches.
