# fleet58 sync-terminal-settings-residual validation evidence

Lane: `sync-terminal-settings-residual`  
Candidate: `725e33f29b3c3e336fa9aade145c7de68d95701b`  
Immediate baseline: fleet57 `4265dcaee0524760e053106a80a1dab890e3831f`  
Overall: **fail — 11 active residual defects, 1 fixed overlap still passing**  

## Freshness and runtime serialization

- Build manifest candidate matches exactly: `True`; manifest built at `2026-11-29T14:26:27.184922+00:00`.
- `dsh` sha256 `2aa1f7631932042c4711bfa7c48a591510971c5f549df3a08cf832cda88dafcd`, size `62089632`, manifest sha/size match `True`/`True`, manifest mtime `2026-11-29T14:26:26.971022+00:00`.
- `dsh-gpui` sha256 `fb7cb4cc59fa7c844358fdfc349efc51b2ca603557947d4196e1d37af945eeda`, size `60798768`, manifest sha/size match `True`/`True`, manifest mtime `2026-11-29T14:26:27.045220+00:00`.
- Runtime driver started at `2026-11-29T14:30:03.286351Z` and waited for `/tmp/dsh58-runtime-lock` until `2026-11-29T14:34:04.146241Z`; the lock changed owners but was never free. No lock was stolen, no GUI/app process was launched, and no screenshot time exists. Runtime result: `blocked` — runtime lock held continuously during the driver wait; no lane lock was stolen and no app process was launched.
- Binary verification is in `freshness.json` and `binary-verification.json`; lock traffic is in `logs/runtime-actions.jsonl`.

## Mechanical candidate-delta review (not copied from fleet57)

fleet57 4265dcae→fleet58 725e33f2 leaves the direct lane-implemented synchronization blobs byte-identical: GPUI remote.rs/questions.rs/models_settings.rs/models_host.rs, u003 session/manager/assistant_stream/wire, u004b/u004c terminal, ui-core interaction, and u142b model selection. main.rs differs, but the restricted diff and added-line scan show incremental transcript/browser WebKit work only; no settings/document-updated routing, resetConnected/resetGeneration, attachWait, approval/request, or terminal synchronization repair. The new u003 events.rs update_since/TransientTail implementation is a local render-window read optimization after the object layer has already accepted events; it does not provide oracle transport cursor validation, repair, reconnection, or assistant revision fencing. desktop_remote/backend profile-default-model composition changes model payload wiring, not synchronization generations. Adjacent Rust Web changes do not repair native GPUI behavior.

Mechanical evidence files: `source-object-hashes.json`, `blob-comparison-fleet57-to-candidate.txt`, `diff-fleet57-to-candidate-main.txt`, `diff-fleet57-to-candidate-event-window.txt`, `post-fleet57-feature-overlap.json`, `post-fleet57-diff-line-overlap.json`, `relevant-region-diff-overlap.json`, `exact-candidate-tree-grep.txt`, and `build-models-store-usage.txt`.

Post-fleet57 feature review:
- Live profile model session turns/default-model composition: desktop_remote/backend/composer changes affect which model/catalog payload is composed; they do not implement resetGeneration/resetConnected, settings invalidation forwarding, or selectModel wire-shape repair.
- Standalone Web permission plane, workspace pending approvals, worker tool metadata, and typed sandbox rejections: added-line scan contains no GPUI approval/request implementation; GPUI still delegates every non-user-questions waterfall as next.
- Reduced idle redraws and incremental native streaming transcript updates: events.rs update_since/TransientTail and main.rs apply_window_update were read exactly. They are local observer-time projection optimizations, not transport generation/reconnect repair; no new lane defect was proven from them.
- Native workspace-change Web turns, changed-file cards/diffs, and Think disclosure while streaming/scrolling: transcript/presentation adjacent; no terminal, settings, model-selection, reconnect, or waterfall ownership repair.
- DeepSeek auth in worker readiness and oracle model-facing tool ordering: no overlap with this lane’s client synchronization seams.
- WebKit embedded in the native Browser sidebar: main.rs browser host/visibility/title additions are isolated from terminal/settings/event synchronization and account for most of the main.rs blob delta.

## Pass/fail matrix summary

- `STS-001` — **fail** (residual-confirmed-static): session event synchronization / stale client
- `STS-002R` — **fail** (residual-confirmed-static): session follow restart/rebaseline generation
- `STS-003` — **fail** (residual-confirmed-static): session journal ordering, transport repair, assistant stream
- `STS-004` — **fail** (residual-confirmed-static): forwarded remote events / multi-client waterfall behavior
- `STS-006` — **fail** (residual-confirmed-static): terminal stale-client cleanup
- `STS-007` — **fail** (residual-confirmed-static): terminal input-control broadcast on attachment drop
- `STS-101` — **fail** (residual-confirmed-static): model picker catalog/settings synchronization and reconnect generation
- `STS-102` — **fail** (residual-confirmed-static): session/selectModel reasoningEffort wire shape / model selection synchronization
- `STS-103` — **fail** (residual-confirmed-static): settings/document-updated event routing / model catalog and plugin invalidation
- `STS-104` — **fail** (residual-confirmed-static): live desktop Models settings page multi-client invalidation
- `STS-105` — **fail** (residual-confirmed-static): timed user-question foreground claim / event synchronization
- `STS-005` — **pass** (fixed-still-passing-static): terminal close/create ordering
- `RUNTIME` — **blocked** (runtime lock held continuously during the driver wait; no lane lock was stolen and no app process was launched): fresh binary runtime measurement

## Defect details

### STS-001 — critical — session event synchronization / stale client — residual-confirmed-static

Fleet45 overlap: `residual/stale-carried-forward`. Rust: `rust/apps/dsh-gpui/src/remote.rs:681-705,749-865,868-956; rust/crates/api/session-controller/src/units/u003/session.rs:672-710,980-1005,1680-1699; rust/crates/api/session-controller/src/units/u003/manager.rs:879-907`. Oracle: `packages/api/gateway/src/client/remote-stream.ts:1-170; packages/api/gateway/src/client/journal-stream.ts:214-335`.

Per-session session/follow remains one physical websocket generation. Carrier disconnect/end completes startup/error state and exits the task; the stored StreamFailureListener is never invoked, no reconnect chain is installed, dispose aborts without awaiting quiescence, and session/control handle_connected refreshes list/projection state without resynchronizing already-open per-session streams.

Reproduction:
1. Open a native session and wait for the session/follow snapshot.
1. Restart the Host or close that session/follow websocket after startup.
1. Append events from another client.
1. The native follow task has exited; no failure surface or replacement generation appears, so the native client remains stale.
Evidence: `excerpts/rust-remote-session-event-stream.txt`, `excerpts/rust-session-control-rebaseline.txt`, `excerpts/rust-session-manager-connected.txt`, `excerpts/oracle-remote-stream-reconnect.txt`, `excerpts/oracle-journal-stream-restart-dispose-repair.txt`, `negative-positive-grep-evidence.txt`, `source-object-hashes.json`, `post-fleet57-feature-overlap.json`, `post-fleet57-diff-line-overlap.json`, `relevant-region-diff-overlap.json`
fleet57→fleet58 assessment: still residual at 725e33f2: direct implicated Rust blob is byte-identical to fleet57 unless noted; candidate feature diff does not repair this seam

### STS-002R — critical — session follow restart/rebaseline generation — residual-confirmed-static

Fleet45 overlap: `residual regression/stale-carried-forward`. Rust: `rust/apps/dsh-gpui/src/remote.rs:790-793,900-927; rust/crates/api/session-controller/src/units/u003/session.rs:1308-1315`. Oracle: `packages/api/gateway/src/client/remote-stream.ts:34-160; packages/api/gateway/src/client/journal-stream.ts:214-267`.

restart() writes true into the original immutable stop watch, creates a fresh false channel and discards it, does not directly abort the old task, and passes self.stop.subscribe()—already true—to the replacement. The replacement drops its first websocket message before parsing, so the Rebaseline repair path can never install its snapshot.

Reproduction:
1. Open session/follow with assistant streaming.
1. Drop or reorder one assistant chunk so accept_frame returns Rebaseline.
1. publish_assistant_entry calls stream.restart().
1. The replacement task observes stop=true on its first message and exits before applying the repair snapshot.
Evidence: `excerpts/rust-remote-session-event-stream.txt`, `excerpts/rust-session-control-rebaseline.txt`, `excerpts/oracle-remote-stream-reconnect.txt`, `source-object-hashes.json`, `post-fleet57-feature-overlap.json`, `post-fleet57-diff-line-overlap.json`, `relevant-region-diff-overlap.json`
fleet57→fleet58 assessment: still residual at 725e33f2: direct implicated Rust blob is byte-identical to fleet57 unless noted; candidate feature diff does not repair this seam

### STS-003 — critical — session journal ordering, transport repair, assistant stream — residual-confirmed-static

Fleet45 overlap: `residual/stale-carried-forward`. Rust: `rust/apps/dsh-gpui/src/remote.rs:809-834,894-898; rust/crates/api/session-controller/src/units/u003/session.rs:1081-1118,1308-1315; rust/crates/api/session-controller/src/units/u003/assistant_stream.rs:121-245; rust/crates/api/session-controller/src/units/u003/wire.rs:830-940`. Oracle: `packages/api/session-controller/src/client/transport.ts:190-285; packages/api/gateway/src/client/journal-stream.ts:313-450`.

The native transport publishes snapshot/event/assistant frames directly without oracle-equivalent durable duplicate/overlap/gap/cursor validation or bounded page repair. wire.rs decodes assistant revision but assistant_stream.rs has no revision use or cross-frame revision fence; only intra-attempt chunk indexes are checked. buffer_older remains a no-op while the object layer forwards older entries into it. STS-002R makes the partial Rebaseline escape ineffective.

Reproduction:
1. Drop, duplicate, reorder, or partially overlap one durable websocket event; native appends it without oracle continuity rejection or repair.
1. Skip one assistant-stream revision; no transport revision failure occurs.
1. Trim older history and scroll upward; entries passed to buffer_older are discarded.
Evidence: `excerpts/rust-remote-session-event-stream.txt`, `excerpts/rust-assistant-stream-fold.txt`, `excerpts/rust-assistant-wire-revisions.txt`, `excerpts/rust-session-control-rebaseline.txt`, `excerpts/oracle-session-transport-revision-buffer.txt`, `excerpts/oracle-journal-stream-restart-dispose-repair.txt`, `negative-positive-grep-evidence.txt`, `source-object-hashes.json`, `post-fleet57-feature-overlap.json`, `post-fleet57-diff-line-overlap.json`, `relevant-region-diff-overlap.json`, `excerpts/rust-event-window-incremental-update.txt`, `excerpts/rust-main-incremental-transcript-update.txt`, `diff-fleet57-to-candidate-event-window.txt`
fleet57→fleet58 assessment: still residual at 725e33f2: session.rs/assistant_stream.rs/wire.rs are byte-identical; the new events.rs update_since/TransientTail path is only the GPUI render-window incremental read after object-layer acceptance and adds no transport cursor validation, page repair, assistant revision fence, or working restart generation

### STS-004 — high — forwarded remote events / multi-client waterfall behavior — residual-confirmed-static

Fleet45 overlap: `residual but changed from the fleet45 blanket-missing behavior`. Rust: `rust/apps/dsh-gpui/src/main.rs:3359-3488,7119-7128; rust/apps/dsh-gpui/src/questions.rs:46-128; rust/crates/client/ui-core/src/interaction.rs:49-132`. Oracle: `packages/api/gateway/src/client/remote-events.ts:72-125,130-260; packages/api/gateway/src/index.ts:630-704`.

The candidate retains parse_remote_event_downlink plus a hardcoded user-questions answerer, so the fleet45 blanket statement that every waterfall is ignored remains obsolete. There is still no oracle-equivalent owner event registry, Agent-context resolution, cancellation-aware generic waterfall dispatch, or listener result validation. Every non-user-questions waterfall—including approval/request—is immediately settled as outcome next rather than surfaced for a native decision; the adjacent Rust Web client explicitly handles approval/request and userQuestions/attachWait, while GPUI has no approval/request implementation. GPUI therefore cannot supply approval decisions when it is the expected client.

Reproduction:
1. Open a session in GPUI and trigger a tool approval waterfall.
1. The Host forwards approval/request over $events.
1. GPUI questions.rs takes the non-user-questions branch and posts outcome next without rendering an approval control.
1. If no other client owns an approval listener, the request cannot receive the native decision the oracle UI would supply.
Evidence: `excerpts/rust-main-host-event-listener.txt`, `excerpts/rust-questions-waterfall.txt`, `excerpts/rust-remote-event-downlink-parser.txt`, `excerpts/rust-web-client-approval-question-comparison.txt`, `excerpts/oracle-remote-events-waterfall-result.txt`, `excerpts/oracle-gateway-waterfall-delivery-settlement.txt`, `negative-positive-grep-evidence.txt`, `relevant-region-diff-overlap.json`, `exact-candidate-tree-grep.txt`, `source-object-hashes.json`, `post-fleet57-feature-overlap.json`, `post-fleet57-diff-line-overlap.json`
fleet57→fleet58 assessment: still residual at 725e33f2: direct implicated Rust blob is byte-identical to fleet57 unless noted; candidate feature diff does not repair this seam; main.rs changed only for incremental transcript/browser presentation in the fleet57→725e diff, and the added-line mechanical scan contains no repair hit for this seam

### STS-006 — high — terminal stale-client cleanup — residual-confirmed-static

Fleet45 overlap: `residual/stale-carried-forward`. Rust: `rust/crates/api/terminal-controller/src/units/u004c/model.rs:692-766`. Oracle: `packages/api/terminal-controller/src/client/model.ts:304-345`.

dispose() aborts lifetime/connector/attachment work and returns without awaiting connector, stream iterator, detached stream cleanup, or input-pump quiescence. detach() cancels pieces but does not track or join cleanup, unlike the oracle’s active plus previously detached cleanup await.

Reproduction:
1. Open a terminal, attach it, and leave input/output work in flight.
1. Dispose the client view or unload the plugin.
1. Rust returns immediately after aborting pieces; downstream cleanup can still race a replacement attachment or Host generation.
1. The oracle only returns after active and previously detached stream iterators have closed.
Evidence: `excerpts/rust-terminal-create-close-dispose.txt`, `excerpts/oracle-terminal-close-dispose.txt`, `source-object-hashes.json`, `post-fleet57-feature-overlap.json`, `post-fleet57-diff-line-overlap.json`, `relevant-region-diff-overlap.json`
fleet57→fleet58 assessment: still residual at 725e33f2: direct implicated Rust blob is byte-identical to fleet57 unless noted; candidate feature diff does not repair this seam

### STS-007 — medium — terminal input-control broadcast on attachment drop — residual-confirmed-static

Fleet45 overlap: `residual/stale-carried-forward`. Rust: `rust/crates/api/terminal-controller/src/units/u004b/terminal.rs:787-849`. Oracle: `packages/api/terminal-controller/src/terminal.ts:93-125`.

Explicit async detach() broadcasts state when controlling input is removed, but TerminalAttachment Drop clears controller without broadcast_state(). Other clients can retain stale writable/controller state because dropping the attachment is part of the public Rust contract.

Reproduction:
1. Attach a controlling client and a second follower to one terminal.
1. Drop the controlling TerminalAttachment without calling detach().await.
1. The controller is cleared in Drop but no state frame is broadcast, so the surviving follower is not told that writability/control changed.
Evidence: `excerpts/rust-terminal-attachment-detach-drop.txt`, `excerpts/oracle-terminal-attachment-finally.txt`, `source-object-hashes.json`, `post-fleet57-feature-overlap.json`, `post-fleet57-diff-line-overlap.json`, `relevant-region-diff-overlap.json`
fleet57→fleet58 assessment: still residual at 725e33f2: direct implicated Rust blob is byte-identical to fleet57 unless noted; candidate feature diff does not repair this seam

### STS-101 — high — model picker catalog/settings synchronization and reconnect generation — residual-confirmed-static

Fleet45 overlap: `residual/stale-carried-forward`. Rust: `rust/apps/dsh-gpui/src/main.rs:3359-3488,6856-6938,7119-7195`. Oracle: `packages/client/ui-model-selection/src/client/service.ts:43-75; packages/client/ui-model-selection/src/client/catalog.ts:43-107; packages/client/ui-model-selection/src/client/directory.ts:85-150`.

connection/reset still only notifies the goal activation bus. It does not resetGeneration the shared picker catalog or resetConnected/invalidate in-flight selection generations. model_selection_generation changes only when a new selection starts, so a selection RPC from the prior Host/event generation can still clear pending and write success/error state after reconnect. The catalog is not cleared/reloaded as a replacement Host generation boundary either. Exact grep finds no resetConnected/resetGeneration equivalent.

Reproduction:
1. Open the model picker and begin a selection RPC.
1. Restart/replace the Host or remote event generation before the RPC settles.
1. The GPUI connection/reset branch does not invalidate that selection generation or reset the catalog.
1. The stale pre-reset RPC can settle into the new generation and the picker can retain prior-Host catalog state.
Evidence: `excerpts/rust-main-host-event-listener.txt`, `excerpts/oracle-model-service-invalidation-reset.txt`, `excerpts/oracle-model-catalog-generation.txt`, `excerpts/oracle-model-directory-select-reset.txt`, `negative-positive-grep-evidence.txt`, `relevant-region-diff-overlap.json`, `exact-candidate-tree-grep.txt`, `source-object-hashes.json`, `post-fleet57-feature-overlap.json`, `post-fleet57-diff-line-overlap.json`
fleet57→fleet58 assessment: still residual at 725e33f2: direct implicated Rust blob is byte-identical to fleet57 unless noted; candidate feature diff does not repair this seam; main.rs changed only for incremental transcript/browser presentation in the fleet57→725e diff, and the added-line mechanical scan contains no repair hit for this seam

### STS-102 — high — session/selectModel reasoningEffort wire shape / model selection synchronization — residual-confirmed-static

Fleet45 overlap: `residual/stale-carried-forward`. Rust: `rust/apps/dsh-gpui/src/main.rs:6902-6938; rust/crates/client/ui-model-selection/src/units/u142b/mod.rs:653-707,2088-2135`. Oracle: `packages/client/ui-model-selection/src/client/directory.ts:92-106; packages/client/ui-model-selection/src/client/ModelSelect.tsx:426-442; packages/llm/llm/src/index.ts:893-925`.

select_model still emits "reasoningEffort": selection.reasoning_effort through serde_json::json!. None therefore serializes as null, while both the oracle and Rust SelectModelRequest contract omit the property when absent. Host reasoning validation treats null as an explicit unsupported effort for non-reasoning models, so provider-default/non-reasoning selection can be rejected or lose dynamic-default semantics.

Reproduction:
1. Select a non-reasoning model or choose provider/default effort in GPUI.
1. The wire body contains reasoningEffort:null instead of omitting the key.
1. The Host validates null as an explicit effort and can reject the selection even though the oracle omits the property and uses the provider default.
Evidence: `excerpts/rust-main-host-event-listener.txt`, `excerpts/rust-select-model-wire-contract.txt`, `excerpts/oracle-model-select-effort-omit.txt`, `excerpts/oracle-model-directory-select-reset.txt`, `excerpts/oracle-llm-reasoning-null-validation.txt`, `relevant-region-diff-overlap.json`, `source-object-hashes.json`, `post-fleet57-feature-overlap.json`, `post-fleet57-diff-line-overlap.json`
fleet57→fleet58 assessment: still residual at 725e33f2: direct implicated Rust blob is byte-identical to fleet57 unless noted; candidate feature diff does not repair this seam; main.rs changed only for incremental transcript/browser presentation in the fleet57→725e diff, and the added-line mechanical scan contains no repair hit for this seam

### STS-103 — high — settings/document-updated event routing / model catalog and plugin invalidation — residual-confirmed-static

Fleet45 overlap: `new-in-fleet55 regression now stale/carried forward`. Rust: `rust/apps/dsh-gpui/src/main.rs:3359-3488,7119-7195,7288-7320`. Oracle: `packages/client/ui-model-selection/src/client/service.ts:54-58; packages/client/ui-settings-models/src/client/index.ts:123-139`.

The consolidated host_event_generation intercepts settings/document-updated into a dedicated HostEvent method and does not also forward it as a $events emit. Consequently the $events consumer predicate that explicitly includes settings/document-updated for refresh_model_catalog, and the plugin-manager subagent catalog predicate that includes the same event, are unreachable for that event. The dedicated branch only runs request_settings_describe.

Reproduction:
1. Open the native model picker or a plugin/subagent surface whose catalog depends on provider settings.
1. Change provider/model settings from another client so the Host emits settings/document-updated.
1. GPUI coalesces the frame into the dedicated settings/document-updated method and refreshes only settings describe.
1. The $events branch never receives the emit, so refresh_model_catalog and plugin_manager_surface.subagent_catalog_changed do not run; picker/plugin surfaces remain stale until another invalidation or reconnect.
Evidence: `excerpts/rust-main-host-event-listener.txt`, `relevant-region-diff-overlap.json`, `excerpts/oracle-settings-models-invalidation.txt`, `excerpts/oracle-model-service-invalidation-reset.txt`, `source-object-hashes.json`, `post-fleet57-feature-overlap.json`, `post-fleet57-diff-line-overlap.json`
fleet57→fleet58 assessment: still residual at 725e33f2: direct implicated Rust blob is byte-identical to fleet57 unless noted; candidate feature diff does not repair this seam; main.rs changed only for incremental transcript/browser presentation in the fleet57→725e diff, and the added-line mechanical scan contains no repair hit for this seam

### STS-104 — high — live desktop Models settings page multi-client invalidation — residual-confirmed-static

Fleet45 overlap: `residual/stale-carried-forward`. Rust: `rust/apps/dsh-gpui/src/models_settings.rs:2478-2570,2788-2820; rust/apps/dsh-gpui/src/main.rs:5628-5650,8902-8927; rust/apps/dsh-gpui/src/models_host.rs:237-357,497-516`. Oracle: `packages/client/ui-settings-models/src/client/index.ts:58-64,123-139`.

NativeModelsSection loads its provider/settings snapshot when first opened and after its own edits, but the live section itself has no settings/document-updated, credentials/record-updated, credentials/reference-updated, llm/adapters-updated, or connection/reset subscription. main.rs separately constructs ModelsSettingsStore with NativeModelsHost::new and NativeModelsSection::new; it never calls models_host::build_models_store, the only construction path that would spawn the invalidation bridge. Exact tree grep finds build_models_store only at its definition (migration overlap text aside), so the apparently oracle-like bridge in models_host.rs is dead product wiring for the live desktop Models page. ensure_loaded returns unless status is Idle, so revisiting the section does not resynchronize it. The oracle explicitly refreshes an already loaded Models store on all those pushed invalidations/reset.

Reproduction:
1. Open Settings → Models in GPUI and let the provider snapshot load.
1. From another client, change a provider credential or provider settings document (or reconnect the Host).
1. Keep or revisit the GPUI Models section without making a local edit.
1. Its status remains Ready, so ensure_loaded/load does not fetch the changed snapshot; stale rows/credentials/provider state remain visible.
Evidence: `excerpts/rust-models-settings-loading.txt`, `excerpts/rust-main-models-loading.txt`, `excerpts/rust-main-host-event-listener.txt`, `excerpts/oracle-settings-models-invalidation.txt`, `source-object-hashes.json`, `post-fleet57-feature-overlap.json`, `excerpts/rust-models-host-invalidation-bridge.txt`, `build-models-store-usage.txt`, `post-fleet57-diff-line-overlap.json`, `relevant-region-diff-overlap.json`
fleet57→fleet58 assessment: still residual at 725e33f2: direct implicated Rust blob is byte-identical to fleet57 unless noted; candidate feature diff does not repair this seam

### STS-105 — high — timed user-question foreground claim / event synchronization — residual-confirmed-static

Fleet45 overlap: `new-in-fleet55 defect now stale/carried forward`. Rust: `rust/apps/dsh-gpui/src/questions.rs:52-90; rust/apps/dsh-gpui/src/main.rs:3450-3462; rust/crates/client/ui-user-questions/src/units/u123c/contract.rs:342-435,821-849`. Oracle: `packages/client/ui-user-questions/src/client/index.ts:213-281; packages/interaction/user-questions/src/types.ts:147-169`.

The GPUI user-question answerer reads event.request["callId"] even though the wire contract places the tool identity at request.wait.callId, ignores wait.timed entirely, and never opens userQuestions/attachWait. It creates the waterfall with no Host-computed deadline or cancellation lifetime and forces dismissal to Cancel. For timed ask_user_question calls the Host countdown therefore continues as if no answer UI holds the wait, the card is keyed/dismissed as a non-tool question, and reconnect/cancellation behavior cannot match the oracle. Exact grep finds no attachWait/attach_wait use anywhere in GPUI questions.rs, while the adjacent Rust Web client implements userQuestions/attachWait. The candidate u123c countdown/test edits do not touch the constructor or attach_waterfall semantics.

Reproduction:
1. Trigger a timed ask_user_question in a session visible to the native GPUI client.
1. Observe the forwarded waterfall request carries wait.callId and wait.timed.
1. GPUI looks only at top-level request["callId"], receives None, never calls userQuestions/attachWait, and starts a local waterfall without the Host remaining deadline.
1. The Host timed wait continues counting down as unclaimed; the native card can expire or lose synchronized cancellation/delegation state even while the user is answering.
Evidence: `excerpts/rust-questions-waterfall.txt`, `excerpts/rust-question-waterfall-contract.txt`, `excerpts/oracle-user-questions-wait-claim.txt`, `excerpts/oracle-user-questions-wait-contract.txt`, `excerpts/rust-web-client-approval-question-comparison.txt`, `negative-positive-grep-evidence.txt`, `relevant-region-diff-overlap.json`, `exact-candidate-tree-grep.txt`, `source-object-hashes.json`, `post-fleet57-feature-overlap.json`, `post-fleet57-diff-line-overlap.json`
fleet57→fleet58 assessment: still residual at 725e33f2: direct implicated Rust blob is byte-identical to fleet57 unless noted; candidate feature diff does not repair this seam; main.rs changed only for incremental transcript/browser presentation in the fleet57→725e diff, and the added-line mechanical scan contains no repair hit for this seam

## Fixed overlap still passing

- `STS-005`: close() joins operation_lock before remote.close, matching oracle await-this-creation ordering. The terminal client model blob is byte-identical to fleet57 and the fleet57→725e feature diff did not regress this ordering. Assessment: still passing at 725e33f2: terminal client model blob is byte-identical to fleet57 and close() still joins operation_lock before remote.close Evidence: `excerpts/rust-terminal-create-close-dispose.txt`, `excerpts/oracle-terminal-close-dispose.txt`, `source-object-hashes.json`, `post-fleet57-feature-overlap.json`, `post-fleet57-diff-line-overlap.json`, `relevant-region-diff-overlap.json`

## Exact oracle/reference index

Oracle worktree `/Users/devin/repos/deepseek-harness`, HEAD `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`, dirty=`False`. Numbered excerpts are under `excerpts/`; every Rust excerpt header names exact candidate `725e33f29b3c3e336fa9aade145c7de68d95701b` and every oracle excerpt names its file and line range. Important oracle references: `packages/api/gateway/src/client/remote-stream.ts:1-170`, `packages/api/gateway/src/client/journal-stream.ts:214-450`, `packages/api/session-controller/src/client/transport.ts:190-285`, `packages/api/gateway/src/client/remote-events.ts:72-260`, `packages/api/terminal-controller/src/client/model.ts:304-345`, `packages/api/terminal-controller/src/terminal.ts:93-125`, `packages/client/ui-model-selection/src/client/service.ts:43-75`, `packages/client/ui-settings-models/src/client/index.ts:58-139`, `packages/client/ui-user-questions/src/client/index.ts:213-281`.

## Commands

Exact command forms are in `commands.txt`; static generation stdout/stderr are in `static-generation.stdout.json` and `static-generation.stderr.log`. Runtime driver stdout/stderr are `run-validation.stdout.log` and `run-validation.stderr.log`; `runtime-summary.json` records the serialized-lock block. No product source was edited, no commit/push/PR action was taken, and no runtime temp tree remains because no app launch occurred.
