# fleet56 sync-terminal-settings-residual evidence
**Lane.** `sync-terminal-settings-residual`  **Candidate.** `71192adb8480ad4c6102f808a241edc620829e61`  **Generated.** `2026-11-29T13:17:54.419093Z`  **Verdict.** FAIL — 11 active defects; STS-005 remains fixed; no new lane-surface defect found in post-fleet55 hunks.
## Runtime freshness and serialization
- `/Users/devin/dsh-fleet56-runtime/build-manifest.json` names exact candidate `71192adb8480ad4c6102f808a241edc620829e61`, build exit 0, built at `2026-11-29T13:05:31.842708+00:00`.
- Verified before any launch consideration: `dsh` sha256 `961d514e8566d7b3ce23bbfd620fd6f387cc508b1f831e2dbfd3e5719191c649`, size 60,550,000; `dsh-gpui` sha256 `965e85259f389591618204ccfee23d5094fd0c920e309c7a8c6d54995f8f1461`, size 60,595,824. Both exactly match the manifest (`freshness.json`).
- Runtime measurement is **blocked/static-only**: `/tmp/dsh56-runtime-lock` was occupied by other fleet56 lanes on every probe. This lane never stole the lock and launched no `dsh`, `dsh-gpui`, or app process. See `runtime-lock-observations.log`.
- Because no runtime launched, there is no launch time or screenshot time. Binary build/mtime evidence is nevertheless recorded in `freshness.json`.

## Exact-candidate mechanical comparison, not copied fleet55 conclusions
- All Rust evidence was extracted with `git show 71192adb8480ad4c6102f808a241edc620829e61:<path>`; the mutable parent checkout content was not used for candidate facts.
- Oracle comparison uses `/Users/devin/repos/deepseek-harness` at clean HEAD `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` (`oracle-revision.txt`).
- Byte-identical fleet55→candidate implicated files: `remote.rs`, `questions.rs`, `models_settings.rs`, session-controller `u003/session.rs`, `manager.rs`, `assistant_stream.rs`, `wire.rs`, terminal-controller `u004c/model.rs`, `u004b/terminal.rs`, `ui-core/interaction.rs`, and `ui-model-selection/u142b/mod.rs` (`source-object-hashes.json`).
- `main.rs` changed only in question-reply copy feedback, test data, and remote-connection settings composition; mechanical hunk overlap shows `host_event_generation`, `select_model`, `$events` routing, settings invalidation, and Models loading regions unchanged (`relevant-region-diff-overlap.json`).
- `browser_app.rs` changed elsewhere, but the adjacent approval/question comparison region is mechanically untouched. `u123c/contract.rs` changed countdown publication/tick internals, not `create_waterfall_request` or `attach_waterfall` semantics (`relevant-region-diff-overlap.json`).
- The post-fleet55 feature edits were reviewed rather than assumed irrelevant: profile-settings isolation/live native Models provider editing (`profile_settings.rs`, `backend.rs`, `desktop_remote.rs`) changes server/profile composition but adds no GPUI settings/credential/llm/reset subscription; copied Ask feedback, Think parity, Web shortcuts, Plugins artwork/copy, agent-preset persistence, transcript actions/errors, and system prompt/Plugins presentation do not touch the failing seams; native model context/cache accounting is request accounting, not stream transport. Full diff inventory: `diffstat-fleet55-to-candidate-full.txt`, `diff-names-fleet55-to-candidate-full.txt`.

## Defect findings

### STS-001 — session event synchronization / stale client (critical, residual-confirmed-static)
**Finding.** Per-session session/follow remains one physical websocket generation. Carrier disconnect/end completes startup/error state and exits the task; the stored StreamFailureListener is never invoked, no reconnect chain is installed, dispose aborts without awaiting quiescence, and session/control handle_connected refreshes list/projection state without resynchronizing already-open per-session streams.

**Rust evidence.** `rust/apps/dsh-gpui/src/remote.rs:681-705,749-865,868-936; rust/crates/api/session-controller/src/units/u003/session.rs:672-710,980-1005,1680-1699; rust/crates/api/session-controller/src/units/u003/manager.rs:879-907`

**Oracle evidence.** `packages/api/gateway/src/client/remote-stream.ts:1-170; packages/api/gateway/src/client/journal-stream.ts:214-335`

**Reproduction.**
1. Open a native session and wait for the session/follow snapshot.
2. Restart the Host or close that session/follow websocket after startup.
3. Append events from another client.
4. The native follow task has exited; no failure surface or replacement generation appears, so the native client remains stale.
**Artifacts.** `excerpts/rust-remote-session-event-stream.txt`, `excerpts/rust-session-control-rebaseline.txt`, `excerpts/rust-session-manager-connected.txt`, `excerpts/oracle-remote-stream-reconnect.txt`, `excerpts/oracle-journal-stream-restart-dispose-repair.txt`, `negative-positive-grep-evidence.txt`, `source-object-hashes.json`

### STS-002R — session follow restart/rebaseline generation (critical, residual-confirmed-static)
**Finding.** restart() writes true into the original immutable stop watch, creates a fresh false channel and discards it, does not directly abort the old task, and passes self.stop.subscribe()—already true—to the replacement. The replacement drops its first websocket message before parsing, so the Rebaseline repair path can never install its snapshot.

**Rust evidence.** `rust/apps/dsh-gpui/src/remote.rs:790-793,900-927; rust/crates/api/session-controller/src/units/u003/session.rs:1308-1315`

**Oracle evidence.** `packages/api/gateway/src/client/remote-stream.ts:34-160; packages/api/gateway/src/client/journal-stream.ts:214-267`

**Reproduction.**
1. Open session/follow with assistant streaming.
2. Drop or reorder one assistant chunk so accept_frame returns Rebaseline.
3. publish_assistant_entry calls stream.restart().
4. The replacement task observes stop=true on its first message and exits before applying the repair snapshot.
**Artifacts.** `excerpts/rust-remote-session-event-stream.txt`, `excerpts/rust-session-control-rebaseline.txt`, `excerpts/oracle-remote-stream-reconnect.txt`, `source-object-hashes.json`

### STS-003 — session journal ordering, transport repair, assistant stream (critical, residual-confirmed-static)
**Finding.** The native transport publishes snapshot/event/assistant frames directly without oracle-equivalent durable duplicate/overlap/gap/cursor validation or bounded page repair. wire.rs decodes assistant revision but assistant_stream.rs has no revision use or cross-frame revision fence; only intra-attempt chunk indexes are checked. buffer_older remains a no-op while the object layer forwards older entries into it. STS-002R makes the partial Rebaseline escape ineffective.

**Rust evidence.** `rust/apps/dsh-gpui/src/remote.rs:809-834,894-898; rust/crates/api/session-controller/src/units/u003/session.rs:1081-1118,1308-1315; rust/crates/api/session-controller/src/units/u003/assistant_stream.rs:121-205; rust/crates/api/session-controller/src/units/u003/wire.rs:885-938`

**Oracle evidence.** `packages/api/session-controller/src/client/transport.ts:190-285; packages/api/gateway/src/client/journal-stream.ts:313-450`

**Reproduction.**
1. Drop, duplicate, reorder, or partially overlap one durable websocket event; native appends it without oracle continuity rejection or repair.
2. Skip one assistant-stream revision; no transport revision failure occurs.
3. Trim older history and scroll upward; entries passed to buffer_older are discarded.
**Artifacts.** `excerpts/rust-remote-session-event-stream.txt`, `excerpts/rust-assistant-stream-fold.txt`, `excerpts/rust-assistant-wire-revisions.txt`, `excerpts/rust-session-control-rebaseline.txt`, `excerpts/oracle-session-transport-revision-buffer.txt`, `excerpts/oracle-journal-stream-restart-dispose-repair.txt`, `negative-positive-grep-evidence.txt`

### STS-004 — forwarded remote events / multi-client waterfall behavior (high, residual-changed-confirmed-static)
**Finding.** The candidate retains parse_remote_event_downlink plus a hardcoded user-questions answerer, so the fleet45 blanket statement that every waterfall is ignored remains obsolete. There is still no oracle-equivalent owner event registry, Agent-context resolution, cancellation-aware generic waterfall dispatch, or listener result validation. Every non-user-questions waterfall—including approval/request—is immediately settled as outcome next rather than surfaced for a native decision; the adjacent Rust Web client explicitly handles approval/request and userQuestions/attachWait, while GPUI has no approval/request implementation. GPUI therefore cannot supply approval decisions when it is the expected client.

**Rust evidence.** `rust/apps/dsh-gpui/src/main.rs:3330-3480,7080-7085; rust/apps/dsh-gpui/src/questions.rs:46-128; rust/crates/client/ui-core/src/interaction.rs:49-132`

**Oracle evidence.** `packages/api/gateway/src/client/remote-events.ts:72-125,130-260; packages/api/gateway/src/index.ts:630-704`

**Reproduction.**
1. Open a session in GPUI and trigger a tool approval waterfall.
2. The Host forwards approval/request over $events.
3. GPUI questions.rs takes the non-user-questions branch and posts outcome next without rendering an approval control.
4. If no other client owns an approval listener, the request cannot receive the native decision the oracle UI would supply.
**Artifacts.** `excerpts/rust-main-host-event-listener.txt`, `excerpts/rust-questions-waterfall.txt`, `excerpts/rust-remote-event-downlink-parser.txt`, `excerpts/rust-web-client-approval-question-comparison.txt`, `excerpts/oracle-remote-events-waterfall-result.txt`, `excerpts/oracle-gateway-waterfall-delivery-settlement.txt`, `negative-positive-grep-evidence.txt`, `exact-candidate-tree-grep.txt`, `relevant-region-diff-overlap.json`

### STS-006 — terminal stale-client cleanup (high, residual-confirmed-static)
**Finding.** dispose() aborts lifetime/connector/attachment work and returns without awaiting connector, stream iterator, detached stream cleanup, or input-pump quiescence. detach() cancels pieces but does not track or join cleanup, unlike the oracle’s active plus previously detached cleanup await.

**Rust evidence.** `rust/crates/api/terminal-controller/src/units/u004c/model.rs:727-766`

**Oracle evidence.** `packages/api/terminal-controller/src/client/model.ts:304-345`

**Reproduction.**
1. Open a terminal, attach it, and leave input/output work in flight.
2. Dispose the client view or unload the plugin.
3. Rust returns immediately after aborting pieces; downstream cleanup can still race a replacement attachment or Host generation.
4. The oracle only returns after active and previously detached stream iterators have closed.
**Artifacts.** `excerpts/rust-terminal-create-close-dispose.txt`, `excerpts/oracle-terminal-close-dispose.txt`, `source-object-hashes.json`

### STS-007 — terminal input-control broadcast on attachment drop (medium, residual-confirmed-static)
**Finding.** Explicit async detach() broadcasts state when controlling input is removed, but TerminalAttachment Drop clears controller without broadcast_state(). Other clients can retain stale writable/controller state because dropping the attachment is part of the public Rust contract.

**Rust evidence.** `rust/crates/api/terminal-controller/src/units/u004b/terminal.rs:787-849`

**Oracle evidence.** `packages/api/terminal-controller/src/terminal.ts:93-125`

**Reproduction.**
1. Attach a controlling client and a second follower to one terminal.
2. Drop the controlling TerminalAttachment without calling detach().await.
3. The controller is cleared in Drop but no state frame is broadcast, so the surviving follower is not told that writability/control changed.
**Artifacts.** `excerpts/rust-terminal-attachment-detach-drop.txt`, `excerpts/oracle-terminal-attachment-finally.txt`, `source-object-hashes.json`

### STS-101 — model picker catalog/settings synchronization and reconnect generation (high, residual-confirmed-static)
**Finding.** connection/reset still only notifies the goal activation bus. It does not resetGeneration the shared picker catalog or resetConnected/invalidate in-flight selection generations. model_selection_generation changes only when a new selection starts, so a selection RPC from the prior Host/event generation can still clear pending and write success/error state after reconnect. The catalog is not cleared/reloaded as a replacement Host generation boundary either. Exact grep finds no resetConnected/resetGeneration equivalent.

**Rust evidence.** `rust/apps/dsh-gpui/src/main.rs:3401-3408,6817-6897,7087-7150`

**Oracle evidence.** `packages/client/ui-model-selection/src/client/service.ts:43-75; packages/client/ui-model-selection/src/client/catalog.ts:43-107; packages/client/ui-model-selection/src/client/directory.ts:85-150`

**Reproduction.**
1. Open the model picker and begin a selection RPC.
2. Restart/replace the Host or remote event generation before the RPC settles.
3. The GPUI connection/reset branch does not invalidate that selection generation or reset the catalog.
4. The stale pre-reset RPC can settle into the new generation and the picker can retain prior-Host catalog state.
**Artifacts.** `excerpts/rust-main-host-event-listener.txt`, `excerpts/oracle-model-service-invalidation-reset.txt`, `excerpts/oracle-model-catalog-generation.txt`, `excerpts/oracle-model-directory-select-reset.txt`, `negative-positive-grep-evidence.txt`, `exact-candidate-tree-grep.txt`, `relevant-region-diff-overlap.json`

### STS-102 — session/selectModel reasoningEffort wire shape / model selection synchronization (high, residual-confirmed-static)
**Finding.** select_model still emits "reasoningEffort": selection.reasoning_effort through serde_json::json!. None therefore serializes as null, while both the oracle and Rust SelectModelRequest contract omit the property when absent. Host reasoning validation treats null as an explicit unsupported effort for non-reasoning models, so provider-default/non-reasoning selection can be rejected or lose dynamic-default semantics.

**Rust evidence.** `rust/apps/dsh-gpui/src/main.rs:6863-6881; rust/crates/client/ui-model-selection/src/units/u142b/mod.rs:681-707,2114-2131`

**Oracle evidence.** `packages/client/ui-model-selection/src/client/directory.ts:92-106; packages/client/ui-model-selection/src/client/ModelSelect.tsx:426-442; packages/llm/llm/src/index.ts:893-925`

**Reproduction.**
1. Select a non-reasoning model or choose provider/default effort in GPUI.
2. The wire body contains reasoningEffort:null instead of omitting the key.
3. The Host validates null as an explicit effort and can reject the selection even though the oracle omits the property and uses the provider default.
**Artifacts.** `excerpts/rust-main-host-event-listener.txt`, `excerpts/rust-select-model-wire-contract.txt`, `excerpts/oracle-model-select-effort-omit.txt`, `excerpts/oracle-model-directory-select-reset.txt`, `excerpts/oracle-llm-reasoning-null-validation.txt`, `relevant-region-diff-overlap.json`

### STS-103 — settings/document-updated event routing / model catalog and plugin invalidation (high, residual-carried-new-regression-confirmed-static)
**Finding.** The consolidated host_event_generation intercepts settings/document-updated into a dedicated HostEvent method and does not also forward it as a $events emit. Consequently the $events consumer predicate that explicitly includes settings/document-updated for refresh_model_catalog, and the plugin-manager subagent catalog predicate that includes the same event, are unreachable for that event. The dedicated branch only runs request_settings_describe.

**Rust evidence.** `rust/apps/dsh-gpui/src/main.rs:3430-3448,7087-7150,7254-7269`

**Oracle evidence.** `packages/client/ui-model-selection/src/client/service.ts:54-58; packages/client/ui-settings-models/src/client/index.ts:123-139`

**Reproduction.**
1. Open the native model picker or a plugin/subagent surface whose catalog depends on provider settings.
2. Change provider/model settings from another client so the Host emits settings/document-updated.
3. GPUI coalesces the frame into the dedicated settings/document-updated method and refreshes only settings describe.
4. The $events branch never receives the emit, so refresh_model_catalog and plugin_manager_surface.subagent_catalog_changed do not run; picker/plugin surfaces remain stale until another invalidation or reconnect.
**Artifacts.** `excerpts/rust-main-host-event-listener.txt`, `relevant-region-diff-overlap.json`, `excerpts/oracle-settings-models-invalidation.txt`, `excerpts/oracle-model-service-invalidation-reset.txt`

### STS-104 — live desktop Models settings page multi-client invalidation (high, residual-confirmed-static)
**Finding.** NativeModelsSection loads its provider/settings snapshot when first opened and after its own edits, but neither it nor main.rs subscribes to settings/document-updated, credentials/record-updated, credentials/reference-updated, llm/adapters-updated, or connection/reset to refresh an already loaded Models page. ensure_loaded returns unless status is Idle, so merely revisiting the section does not resynchronize it. The oracle explicitly refreshes an already loaded Models store on all those pushed invalidations/reset.

**Rust evidence.** `rust/apps/dsh-gpui/src/models_settings.rs:2434-2565,2788-2812; rust/apps/dsh-gpui/src/main.rs:8863-8882`

**Oracle evidence.** `packages/client/ui-settings-models/src/client/index.ts:58-64,123-139`

**Reproduction.**
1. Open Settings → Models in GPUI and let the provider snapshot load.
2. From another client, change a provider credential or provider settings document (or reconnect the Host).
3. Keep or revisit the GPUI Models section without making a local edit.
4. Its status remains Ready, so ensure_loaded/load does not fetch the changed snapshot; stale rows/credentials/provider state remain visible.
**Artifacts.** `excerpts/rust-models-settings-loading.txt`, `excerpts/rust-main-models-loading.txt`, `excerpts/rust-main-host-event-listener.txt`, `excerpts/oracle-settings-models-invalidation.txt`, `source-object-hashes.json`

### STS-105 — timed user-question foreground claim / event synchronization (high, residual-carried-new-feature-confirmed-static)
**Finding.** The GPUI user-question answerer reads event.request["callId"] even though the wire contract places the tool identity at request.wait.callId, ignores wait.timed entirely, and never opens userQuestions/attachWait. It creates the waterfall with no Host-computed deadline or cancellation lifetime and forces dismissal to Cancel. For timed ask_user_question calls the Host countdown therefore continues as if no answer UI holds the wait, the card is keyed/dismissed as a non-tool question, and reconnect/cancellation behavior cannot match the oracle. Exact grep finds no attachWait/attach_wait use anywhere in GPUI questions.rs, while the adjacent Rust Web client implements userQuestions/attachWait. The candidate u123c countdown/test edits do not touch the constructor or attach_waterfall semantics.

**Rust evidence.** `rust/apps/dsh-gpui/src/questions.rs:52-90; rust/apps/dsh-gpui/src/main.rs:3422-3429; rust/crates/client/ui-user-questions/src/units/u123c/contract.rs:342-435,821-849`

**Oracle evidence.** `packages/client/ui-user-questions/src/client/index.ts:213-281; packages/interaction/user-questions/src/types.ts:147-169`

**Reproduction.**
1. Trigger a timed ask_user_question in a session visible to the native GPUI client.
2. Observe the forwarded waterfall request carries wait.callId and wait.timed.
3. GPUI looks only at top-level request["callId"], receives None, never calls userQuestions/attachWait, and starts a local waterfall without the Host remaining deadline.
4. The Host timed wait continues counting down as unclaimed; the native card can expire or lose synchronized cancellation/delegation state even while the user is answering.
**Artifacts.** `excerpts/rust-questions-waterfall.txt`, `excerpts/rust-question-waterfall-contract.txt`, `excerpts/oracle-user-questions-wait-claim.txt`, `excerpts/oracle-user-questions-wait-contract.txt`, `excerpts/rust-web-client-approval-question-comparison.txt`, `negative-positive-grep-evidence.txt`, `exact-candidate-tree-grep.txt`, `relevant-region-diff-overlap.json`

## Passing/fixed overlap
- **STS-005** remains fixed: close() joins operation_lock before remote.close, matching oracle await-this-creation ordering. The file is byte-identical to fleet55 and no candidate diff regressed this ordering. Rust `rust/crates/api/terminal-controller/src/units/u004c/model.rs:692-725`, oracle `packages/api/terminal-controller/src/client/model.ts:304-320`.

## Runtime assessment
Static evidence is decisive for every failing row because the defective control flow is directly visible in exact candidate source and the implicated files/regions are mechanically unchanged from fleet55. Runtime was not needed to infer correctness, and runtime use was impossible without violating the fleet-wide serialization lock. The runtime row is therefore `blocked`, not `pass` or `fail`.

## Artifact guide
- `result.json`
- `pass-fail-matrix.json`
- `lane-structured-output.json`
- `freshness.json`
- `runtime-lock-observations.log`
- `source-object-hashes.json`
- `relevant-region-diff-overlap.json`
- `negative-positive-grep-evidence.txt`
- `exact-candidate-tree-grep.txt`
- `grep-evidence.json`
- `diffstat-fleet55-to-candidate-implicated.txt`
- `diffstat-fleet55-to-candidate-full.txt`
- `diff-names-fleet55-to-candidate-full.txt`
- `diff-fleet55-to-candidate-main.txt`
- `diff-fleet55-to-candidate-adjacent-sync.txt`
- `commands.txt`
- `oracle-revision.txt`
- `excerpts/`

No binaries, node_modules, payload caches, target directories, or large runtime state were copied into this artifact directory.
