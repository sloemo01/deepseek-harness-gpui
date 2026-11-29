# fleet51 sync-terminal-settings-residual validation

## Verdict

**FAIL** at exact central candidate `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0`: 8 synchronization defects remain or regressed. This was revalidated mechanically at the exact candidate; fleet45/fleet50 conclusions were not copied blindly.

Key changes versus fleet45: STS-005 terminal close/create ordering is fixed and remains fixed; terminal physical carrier reconnect is improved; model invalidation now notices the expected event names but remains incomplete; STS-002 (previously fixed) has regressed into a restart path that can never install its replacement generation.

## Sources and exactness

- Rust candidate: `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0` (`repo-heads.txt`). Every Rust excerpt in `excerpts/` was generated with `git show 43a8b500...:path`, not from the mutable parent checkout.
- TypeScript oracle: `/Users/devin/repos/deepseek-harness` HEAD `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.
- Mechanical drift evidence: `source-object-hashes.json`, `logs/diff-fleet50-to-candidate.txt`, and `logs/main-diff-term-scan.json`. Most lane-critical files are byte-identical to fleet50; `main.rs` changed elsewhere, and a machine scan found no diff chunk containing the lane synchronization/model/event terms. `session.rs` only gained test trait methods; `models_host.rs` only changed RPC plumbing.
- Exact grep evidence: `logs/mechanical-grep-evidence.txt`.

## Runtime freshness and serialization

- `/Users/devin/dsh-fleet51-runtime/build-manifest.json` exists, has `candidate_commit` exactly `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0`, `build_exit=0`, built at `2026-11-29T09:24:01.185045+00:00`.
- Before any launch decision, both binary sha256 and size matched the manifest (`freshness.json`): `dsh` `be62aee2580458e204500ab219d94e7d59dcc6fd544984ff34e035013b6ecea3`; `dsh-gpui` `cf5f032354012adb096204fa55e91c0b5eb1c6f6888c5e52fa1d6a26abd49a67`.
- A serialized runtime probe was started at `2026-11-29T09:28:41Z`, but `/tmp/dsh51-runtime-lock` was owned by other fleet51 lanes at each observation. The waiter never acquired the lock and was terminated at `2026-11-29T09:32:12Z` before launching any `dsh`/`dsh-gpui` process. No screenshot or runtime behavior is used in any verdict. See `runtime-lock-status.txt`.
- Because no runtime was launched, `binary_built_at` is intentionally empty in `result.json`; the binary build time above is freshness metadata only. Temporary probe state was removed.

## Pass/fail matrix

| Check | Result | Evidence |
|---|---|---|
| exact candidate source and oracle identification | **pass** | repo-heads.txt; source-object-hashes.json; all Rust excerpts generated with git show 43a8b500:path; oracle HEAD 4b399c39a6d1479cd84ca591b4d7c88e24d38a96 |
| binary freshness metadata | **pass-not-launched** | freshness.json: manifest candidate exact, build_exit=0, dsh/dsh-gpui sha256+size match; binaries were not launched because runtime lock was owned by other lanes at each observation and static defects are decisive |
| fleet45/fleet50 drift re-measured rather than copied | **pass** | source-object-hashes.json; logs/diff-fleet50-to-candidate.txt; logs/main-diff-term-scan.json; key lane behavior is unchanged or exactly re-inspected at 43a8b500 |
| ordinary settings/document-updated invalidation resync | **pass-static-caveated** | main.rs:3520-3657 reconnecting permission/settings $events listener; main.rs:3598-3600 recognizes settings/document-updated; main.rs:7434-7438 reruns settings describe. Caveated by no runtime exercise and STS-004 waterfall gaps |
| terminal physical carrier reconnect/stale input policy | **pass-static-caveated** | u004c/model.rs:372-475 supervises replacement generations; u004c/reconnect.rs:8-21 paces carrier replacement; remote.rs:1077-1126 classifies websocket loss gateway/carrier-lost. Caveated by STS-006/STS-007 and no runtime exercise |
| terminal close/create ordering | **pass-static** | u004c/model.rs:692-725 joins operation_lock at 706-710 before terminal/close; oracle terminal model.ts:313-315 |
| session/follow automatic reconnect and stale-client notification | **fail** | excerpts/rust-remote-session-follow-restart-control-43a8.txt; excerpts/oracle-remote-stream-reconnect.txt; excerpts/oracle-journal-stream-restart-dispose-repair.txt |
| assistant/session stream restart repair generation | **fail** | remote.rs:900-918 sends true then passes the already-true subscription; excerpts/rust-remote-session-follow-restart-control-43a8.txt |
| journal ordering, durable continuity, bounded repair, assistant revision validation, older buffering | **fail** | excerpts/rust-assistant-stream-fold-43a8.txt; excerpts/rust-session-wire-assistant-follow-43a8.txt; excerpts/oracle-session-transport-revision-buffer.txt; logs/mechanical-grep-evidence.txt |
| forwarded remote waterfall/cancel/result behavior | **fail** | main.rs:3357-3363,3577-3617 and models_host.rs:290-310 accept emit/ready only; no literal waterfall or $events/result in rust/apps/dsh-gpui; excerpts/oracle-remote-events-waterfall-result.txt |
| terminal dispose/detach quiescence | **fail** | u004c/model.rs:728-766 returns after aborts; remote.rs:994-1011 hides stream JoinHandle; oracle terminal model.ts:327-343 awaits detaching |
| terminal attachment Drop controller-state broadcast | **fail** | terminal.rs:787-824 vs 835-849; backend.rs:3239-3252; oracle terminal.ts:108-120 |
| model catalog/settings invalidation and reconnect generation reset | **fail** | main.rs:7253-7321 clears but does not fence/reload/project the picker catalog; main.rs:6996-7073 generation and select logic; models_host.rs:243-250 omits llm/models-updated; oracle model service/catalog/directory excerpts |
| session/selectModel optional reasoningEffort omission | **fail** | main.rs:7046-7055 emits reasoningEffort selection.reasoning_effort; u142b/mod.rs:681-704 requires skip_serializing_if; oracle directory.ts:99-106 |
| runtime interaction/reconnect experiment | **blocked-not-run** | runtime-lock-status.txt: serialized probe waited from 2026-11-29T09:28:41Z to 09:32:12Z but never acquired /tmp/dsh51-runtime-lock; waiter terminated before launching any process; no screenshot/runtime verdict used |

## fleet45 overlap verdicts

| fleet45 defect | verdict at 43a8b500 | Notes |
|---|---|---|
| STS-001 | **residual** |  |
| STS-002 | **regressed-after-fleet45** | fleet45 said fixed-remains-fixed; at 43a8 restart uses an already-true stop subscription |
| STS-003 | **residual-changed** |  |
| STS-004 | **residual** |  |
| STS-005 | **fixed-remains-fixed** | close now joins operation_lock before terminal/close |
| STS-006 | **residual** |  |
| STS-007 | **residual** |  |
| STS-101 | **residual-changed** |  |
| STS-102 | **residual** |  |

## Confirmed defects


### STS-001 — session event synchronization / stale client (critical; residual-unchanged)

**Status.** residual-confirmed-static.

**Defect.** Per-session session/follow remains one physical websocket generation with no automatic reconnect chain. When the carrier disconnects or ends, follow() only completes the startup/error channel and exits; the stored StreamFailureListener is never invoked. dispose() aborts without awaiting task quiescence. The separate session/control reconnect path refreshes list/projection state but does not resynchronize open per-session event streams.

**Exact candidate source.** `rust/apps/dsh-gpui/src/remote.rs:681-705,749-865,868-936,1678-1800; rust/crates/api/session-controller/src/units/u003/session.rs:689-737,981-1005,1681-1698; rust/crates/api/session-controller/src/units/u003/manager.rs:880-907`.

**Oracle reference.** `packages/api/gateway/src/client/remote-stream.ts:34-160; packages/api/gateway/src/client/journal-stream.ts:222-267,277-335`.

**Reproduction.**
1. Open a native session and wait for the session/follow snapshot.
1. Restart the Host or close the session/follow websocket after startup.
1. Append events from another client.
1. The native follow task has exited; no failure notification or automatic replacement occurs, so the native client remains stale until unrelated manual recovery.

**Evidence files.** `excerpts/rust-remote-session-follow-restart-control-43a8.txt`, `excerpts/rust-session-object-event-stream-43a8.txt`, `excerpts/oracle-remote-stream-reconnect.txt`, `excerpts/oracle-journal-stream-restart-dispose-repair.txt`.


### STS-002R — assistant/session stream restart repair generation (critical; regressed-after-fleet45 (fleet45 STS-002 was fixed); persists at 43a8)

**Status.** regression-residual-confirmed-static.

**Defect.** restart() sends true into the original immutable stop channel, creates a fresh channel only to discard it, does not abort the old task, and passes self.stop.subscribe()—already true—to the replacement. The first websocket message reaches the loop and is dropped by the stop check before parsing, so the rebaseline generation can never install; the old generation can also linger if quiet. This disables the repair path used when ClientAssistantStream returns Rebaseline.

**Exact candidate source.** `rust/apps/dsh-gpui/src/remote.rs:900-927; rust/crates/api/session-controller/src/units/u003/session.rs:1308-1315`.

**Oracle reference.** `packages/api/gateway/src/client/remote-stream.ts:64-69,98-160; packages/api/gateway/src/client/journal-stream.ts:222-225`.

**Reproduction.**
1. Open session/follow with assistant streaming.
1. Drop or reorder one assistant chunk so accept_frame returns Rebaseline.
1. publish_assistant_entry calls stream.restart().
1. The replacement follow task subscribes to a watch already containing true and exits on its first message instead of applying the snapshot; no repaired baseline follows.

**Evidence files.** `excerpts/rust-remote-session-follow-restart-control-43a8.txt`, `excerpts/rust-session-object-event-stream-43a8.txt`, `excerpts/oracle-remote-stream-reconnect.txt`.


### STS-003 — session journal ordering, repair, assistant stream (critical; residual-changed)

**Status.** residual-changed-confirmed-static.

**Defect.** The transport still performs no oracle-equivalent journal continuity validation or bounded page repair. A snapshot may omit the opted-in assistant baseline because the wire field is Optional and accepted; durable event duplicate/overlap/gap/cursor ordering is unchecked; assistant frame revision is decoded but never compared with the opening baseline revision; a missing assistant Start still makes chunks inert rather than forcing carrier failure/repair; replacement snapshots are not cursor-validated. The object layer now calls buffer_older, but the Remote implementation remains a no-op, so buffered older entries cannot be restored locally.

**Exact candidate source.** `rust/apps/dsh-gpui/src/remote.rs:749-865,894-898; rust/crates/api/session-controller/src/units/u003/session.rs:1081-1118,1174-1224; rust/crates/api/session-controller/src/units/u003/assistant_stream.rs:121-255; rust/crates/api/session-controller/src/units/u003/wire.rs:849-905,923-938`.

**Oracle reference.** `packages/api/session-controller/src/client/transport.ts:199-254; packages/api/gateway/src/client/journal-stream.ts:277-335`.

**Reproduction.**
1. Drop, duplicate, reorder, or partially overlap one durable websocket event; the native client appends it without transport continuity checks or repair.
1. Skip one assistant Start or one assistant-stream revision; chunks can be ignored or folded without the required revision failure.
1. Trim older history and scroll upward; Session.buffer_older forwards entries into a stream method whose implementation discards them.

**Evidence files.** `excerpts/rust-assistant-stream-fold-43a8.txt`, `excerpts/rust-session-wire-assistant-follow-43a8.txt`, `excerpts/rust-session-object-event-stream-43a8.txt`, `excerpts/oracle-session-transport-revision-buffer.txt`, `logs/mechanical-grep-evidence.txt`.


### STS-004 — forwarded remote events / multi-client waterfall behavior (critical; residual-unchanged)

**Status.** residual-confirmed-static.

**Defect.** The GPUI shell still opens independent $events streams but handles only ready/emit frames. waterfall and cancel frames fall through, and rust/apps/dsh-gpui contains no waterfall/RemoteEventDownlink/$events/result integration. Owner streams therefore cannot answer scoped Host waterfalls or cancel deliveries; pending Host waterfalls can remain unanswered and first-result/delegation semantics diverge across clients.

**Exact candidate source.** `rust/apps/dsh-gpui/src/main.rs:3289-3390,3520-3657; rust/apps/dsh-gpui/src/models_host.rs:253-347`.

**Oracle reference.** `packages/api/gateway/src/client/remote-events.ts:122-184,186-228`.

**Reproduction.**
1. Start the native shell so its owner $events streams connect.
1. Trigger a scoped forwarded waterfall visible to owner clients.
1. The GPUI stream readers ignore the waterfall frame and never POST $events/result; cancel frames are ignored too.
1. The Host waterfall remains pending for those owner client generations or is settled by another client with different semantics.

**Evidence files.** `excerpts/rust-main-events-settings-model-catalog-43a8.txt`, `excerpts/rust-models-host-events-43a8.txt`, `excerpts/oracle-remote-events-waterfall-result.txt`, `logs/mechanical-grep-evidence.txt`.


### STS-006 — terminal stale-client cleanup (high; residual-unchanged)

**Status.** residual-confirmed-static.

**Defect.** dispose() still returns after mounted=false, lifetime abort, and detach() signals. detach() aborts the connection/connector/attachment cancellation and clears pending render state but never awaits the connector task, stream iterator, physical mux stream task, or input pump. NativeTerminalRemote.open_stream hides its JoinHandle in a fire-and-forget spawn, so callers cannot join websocket cancellation/close. Late frames or input completion can occur after unload, unlike the oracle which tracks and awaits all detaching stream cleanup.

**Exact candidate source.** `rust/crates/api/terminal-controller/src/units/u004c/model.rs:728-766; rust/apps/dsh-gpui/src/remote.rs:994-1011,1054-1199`.

**Oracle reference.** `packages/api/terminal-controller/src/client/model.ts:323-343`.

**Reproduction.**
1. Mount a terminal with active output or input.
1. Dispose/unload the view while the attachment is active.
1. dispose returns immediately after cancellation signals; the physical stream task and consumer are not joined before the caller proceeds.

**Evidence files.** `excerpts/rust-terminal-model-close-dispose-43a8.txt`, `excerpts/rust-terminal-remote-mux-43a8.txt`, `excerpts/oracle-terminal-close-dispose.txt`.


### STS-007 — terminal input-control broadcast on attachment drop (medium; residual-unchanged)

**Status.** residual-confirmed-static.

**Defect.** Explicit async detach() broadcasts state when the controlling attachment detaches, but TerminalAttachment Drop still clears controller without broadcast_state(). This is production-reachable: the web attach stream only reaches attachment.detach().await on natural stream termination; cancellation/drop of the Rust stream drops the attachment without executing that asynchronous tail. Other clients can retain stale writable/controller state.

**Exact candidate source.** `rust/crates/api/terminal-controller/src/units/u004b/terminal.rs:787-849; rust/apps/web/src/backend.rs:3197-3253`.

**Oracle reference.** `packages/api/terminal-controller/src/terminal.ts:108-120`.

**Reproduction.**
1. Attach two clients so the newer attachment owns input.
1. Cancel or drop the controlling terminal/attach stream before natural end.
1. TerminalAttachment Drop removes the follower/controller but emits no state frame; remaining clients keep stale writability/controller state.

**Evidence files.** `excerpts/rust-terminal-attachment-detach-drop-43a8.txt`, `excerpts/rust-web-terminal-attach-stream-43a8.txt`, `excerpts/oracle-terminal-attachment-finally.txt`.


### STS-101 — model catalog/settings synchronization and reconnect generation (medium; residual-changed)

**Status.** residual-changed-confirmed-static.

**Defect.** Model invalidation handling improved but remains incorrect. The shell now notices llm/adapters-updated, llm/models-updated, settings/document-updated, and credential update emits in apply_host_event and clears both catalog fields, but it only reloads composer_model_catalog through ensure_model_catalog. It does not increment model_catalog_generation, invoke request_model_catalog for an open picker, project the picker, or reset picker status; a pre-invalidation request can therefore pass the unchanged generation fence and reinstall stale catalog data. connection/reset only notifies the goal bus and does not reset catalog or in-flight selection generations, unlike oracle resetGeneration/resetConnected. The separate ModelsSettingsStore invalidation listener still omits llm/models-updated.

**Exact candidate source.** `rust/apps/dsh-gpui/src/main.rs:6520-6561,6941-7073,7253-7321; rust/apps/dsh-gpui/src/models_host.rs:243-347; rust/apps/dsh-gpui/src/model_picker.rs:25-34,139-200`.

**Oracle reference.** `packages/client/ui-model-selection/src/client/service.ts:46-59; packages/client/ui-model-selection/src/client/catalog.ts:47-106; packages/client/ui-model-selection/src/client/directory.ts:92-143`.

**Reproduction.**
1. Open the native model picker and start or complete a catalog load.
1. From another client change model settings/credentials or emit llm/models-updated.
1. The invalidation clears fields without fencing/reloading/projecting the open picker; a pre-change request can repopulate stale data and the visible picker does not receive the fresh catalog generation.
1. Alternatively start selectModel before a Host connection reset; no resetConnected equivalent fences the late settlement in the replacement generation.

**Evidence files.** `excerpts/rust-main-events-settings-model-catalog-43a8.txt`, `excerpts/rust-models-host-events-43a8.txt`, `excerpts/rust-model-picker-events-43a8.txt`, `excerpts/oracle-model-service-invalidation-reset.txt`, `excerpts/oracle-model-catalog-generation.txt`, `excerpts/oracle-model-directory-select-reset.txt`.


### STS-102 — session/selectModel wire shape / model selection synchronization (high; residual-unchanged)

**Status.** residual-confirmed-static.

**Defect.** The shell still hand-builds session/selectModel JSON with "reasoningEffort": selection.reasoning_effort. serde_json emits null when the Option is None. The oracle and the Rust ui-model-selection SelectModelRequest contract omit the key entirely when no explicit effort is selected. For a model without reasoning support, the Host oracle treats null as an explicit unsupported effort because null !== undefined and rejects selection; provider-default/non-reasoning selection can fail and the durable selection projection cannot synchronize as intended.

**Exact candidate source.** `rust/apps/dsh-gpui/src/main.rs:7036-7073; rust/crates/client/ui-model-selection/src/units/u142b/mod.rs:681-704,2112-2132`.

**Oracle reference.** `packages/client/ui-model-selection/src/client/ModelSelect.tsx:426-438; packages/client/ui-model-selection/src/client/directory.ts:99-106; packages/llm/llm/src/index.ts:901-915`.

**Reproduction.**
1. Open the native picker in a session.
1. Choose a model row with no explicit reasoning effort, or choose the provider-default effort row so reasoning_effort is None.
1. The outbound request carries reasoningEffort:null instead of omitting the member.
1. The same selection in the oracle omits the member; Host validation can reject the native request for non-reasoning models.

**Evidence files.** `excerpts/rust-main-events-settings-model-catalog-43a8.txt`, `excerpts/rust-select-model-wire-contract-43a8.txt`, `excerpts/oracle-model-select-effort-omit.txt`, `excerpts/oracle-llm-reasoning-null-validation.txt`.


## Fixed or improved checks

### STS-005 — terminal close/create ordering is fixed and remains fixed
`u004c/model.rs:692-725` now patches Closing, detaches, then joins `operation_lock` at lines 706-710 before sending Host close. That matches the oracle ordering at `packages/api/terminal-controller/src/client/model.ts:313-315` (`await this.creation` before remote close). The fleet45 close/create race is therefore **fixed-remains-fixed** at 43a8b500.

### Terminal physical carrier reconnect improved
`u004c/model.rs:372-475` owns a logical attachment across physical generations, marks carrier loss Disconnected, and waits for replacement. `u004c/reconnect.rs:8-21` classifies `gateway/carrier-lost` and paces replacement; `remote.rs:1077-1126` emits carrier-loss errors for connect/read/close failures. Input is not replayed across generations. This is a static positive check only; it does not cure STS-006/STS-007.

### Ordinary settings invalidation path exists
`main.rs:3520-3657` reconnects the permission/settings `$events` listener, `main.rs:3598-3600` recognizes `settings/document-updated`, and `main.rs:7434-7438` reruns settings describe. This is static evidence only and does not include waterfall delivery, which remains broken under STS-004.

## Artifact index

- `result.json`
- `pass-fail-matrix.json`
- `freshness.json`
- `source-object-hashes.json`
- `repo-heads.txt`
- `commands.log`
- `runtime-lock-status.txt`
- `logs/mechanical-grep-evidence.txt`
- `logs/diff-fleet50-to-candidate.txt`
- `logs/main-diff-term-scan.json`
- `excerpts/`

No binaries, node_modules, payload caches, target directories, or extraction trees were copied into this artifact directory. No product source was edited, committed, pushed, or branch-switched.
