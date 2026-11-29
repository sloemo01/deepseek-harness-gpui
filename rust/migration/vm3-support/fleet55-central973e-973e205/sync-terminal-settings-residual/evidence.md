# fleet55 sync-terminal-settings-residual evidence
Generated: `2026-11-29T12:34:08.726586+00:00`
Candidate: `973e20525b92dc7cd03d9f693c4dac30531dc9eb` (read only through `git show`/`git grep`; no checkout or branch switch)
Oracle: `/Users/devin/repos/deepseek-harness` (TypeScript/React oracle paths below)

## Verdict

**FAIL — 11 defects.** All eight fleet54 lane defect entries remain residual or residual-changed; the fleet54 STS-101 entry is split into picker-generation STS-101 plus live Models-settings STS-104, one fleet54 pass remains fixed, candidate 973e2052 adds a settings/document-updated routing regression (STS-103), and the new user-question implementation adds a timed foreground-claim defect (STS-105). The blanket fleet54 statement that all waterfalls are ignored is no longer true: GPUI now parses waterfall/cancel frames and answers some user questions, but generic/approval waterfall behavior and timed-question synchronization remain divergent.

## Runtime freshness and serialization
- Manifest `/Users/devin/dsh-fleet55-runtime/build-manifest.json` names the exact candidate and was built at `2026-11-29T12:16:25.255056+00:00`.
- `freshness.json` records exact sha256/size/mtime matches for both `/Users/devin/dsh-fleet55-runtime/dsh` and `/Users/devin/dsh-fleet55-runtime/dsh-gpui`.
- Runtime was **not launched**. At the nonblocking acquisition attempt, `/tmp/dsh55-runtime-lock` belonged to another fleet55 lane (`runtime-lock-observations.log`); the lock was not stolen. Because exact-source static mismatches are decisive, this lane reports static-only with empty binary launch fields.
- No cargo build, dependency install, broad test suite, extra worktree, commit, push, or product-source edit occurred.

## Mechanical fleet54 → candidate comparison
`blob-comparison-fleet54-to-candidate.txt` shows `remote.rs`, session-controller u003 files, terminal u004b/u004c files, `models_host.rs`, `settings_integrations.rs`, `u142b/mod.rs`, and `ui-core/interaction.rs` byte-identical; `main.rs` and `models_settings.rs` changed; `questions.rs` is new. This makes the session-journal/restart and terminal residuals mechanically decisive, while requiring re-evaluation of forwarded events and settings/model synchronization.

## Defect matrix
| ID | Severity | Classification | Surface | Result |
|---|---:|---|---|---|
| STS-001 | critical | residual-confirmed-static | session event synchronization / stale client | fail |
| STS-002R | critical | residual-confirmed-static | session follow restart/rebaseline generation | fail |
| STS-003 | critical | residual-confirmed-static | session journal ordering, transport repair, assistant stream | fail |
| STS-004 | high | residual-changed-confirmed-static | forwarded remote events / multi-client waterfall behavior | fail |
| STS-006 | high | residual-confirmed-static | terminal stale-client cleanup | fail |
| STS-007 | medium | residual-confirmed-static | terminal input-control broadcast on attachment drop | fail |
| STS-101 | high | residual-confirmed-static-with-routing-regression-separated | model picker catalog/settings synchronization and reconnect generation | fail |
| STS-102 | high | residual-confirmed-static | session/selectModel reasoningEffort wire shape / model selection synchronization | fail |
| STS-103 | high | new-regression-confirmed-static | settings/document-updated event routing / model catalog and plugin invalidation | fail |
| STS-104 | high | residual-reclassified-confirmed-static | live desktop Models settings page multi-client invalidation | fail |
| STS-105 | high | new-in-candidate-feature-confirmed-static | timed user-question foreground claim / event synchronization | fail |
| STS-005 | high | fixed-still-passing-static | terminal close/create ordering | pass |

## Defect details

### STS-001 — session event synchronization / stale client (critical, residual-confirmed-static)
**Finding.** Per-session session/follow remains one physical websocket generation. Carrier disconnect/end completes startup/error state and exits the task; the stored StreamFailureListener is never invoked, no reconnect chain is installed, dispose aborts without awaiting quiescence, and session/control handle_connected refreshes list/projection state without resynchronizing already-open per-session streams.

**Rust evidence.** `rust/apps/dsh-gpui/src/remote.rs:681-705,749-865,868-936; rust/crates/api/session-controller/src/units/u003/session.rs:672-710,980-1005,1680-1699; rust/crates/api/session-controller/src/units/u003/manager.rs:879-907`

**Oracle evidence.** `packages/api/gateway/src/client/remote-stream.ts:1-170; packages/api/gateway/src/client/journal-stream.ts:214-335`

**Reproduction.**
1. Open a native session and wait for the session/follow snapshot.
2. Restart the Host or close that session/follow websocket after startup.
3. Append events from another client.
4. The native follow task has exited; no failure surface or replacement generation appears, so the native client remains stale.
**Artifacts.** `excerpts/rust-remote-session-event-stream.txt`, `excerpts/rust-session-control-rebaseline.txt`, `excerpts/rust-session-manager-connected.txt`, `excerpts/oracle-remote-stream-reconnect.txt`, `excerpts/oracle-journal-stream-restart-dispose-repair.txt`, `negative-positive-grep-evidence.txt`, `blob-comparison-fleet54-to-candidate.txt`

### STS-002R — session follow restart/rebaseline generation (critical, residual-confirmed-static)
**Finding.** restart() writes true into the original immutable stop watch, creates a fresh false channel and discards it, does not directly abort the old task, and passes self.stop.subscribe()—already true—to the replacement. The replacement drops its first websocket message before parsing, so the Rebaseline repair path can never install its snapshot.

**Rust evidence.** `rust/apps/dsh-gpui/src/remote.rs:790-793,900-927; rust/crates/api/session-controller/src/units/u003/session.rs:1308-1315`

**Oracle evidence.** `packages/api/gateway/src/client/remote-stream.ts:34-160; packages/api/gateway/src/client/journal-stream.ts:214-267`

**Reproduction.**
1. Open session/follow with assistant streaming.
2. Drop or reorder one assistant chunk so accept_frame returns Rebaseline.
3. publish_assistant_entry calls stream.restart().
4. The replacement task observes stop=true on its first message and exits before applying the repair snapshot.
**Artifacts.** `excerpts/rust-remote-session-event-stream.txt`, `excerpts/rust-session-control-rebaseline.txt`, `excerpts/oracle-remote-stream-reconnect.txt`, `blob-comparison-fleet54-to-candidate.txt`

### STS-003 — session journal ordering, transport repair, assistant stream (critical, residual-confirmed-static)
**Finding.** The native transport publishes snapshot/event/assistant frames directly without oracle-equivalent durable duplicate/overlap/gap/cursor validation, bounded page repair, or assistant-revision fencing. wire.rs decodes revision but assistant_stream.rs has no revision use; buffer_older remains a no-op while the object layer forwards older entries into it. STS-002R makes the partial Rebaseline escape ineffective.

**Rust evidence.** `rust/apps/dsh-gpui/src/remote.rs:809-834,894-898; rust/crates/api/session-controller/src/units/u003/session.rs:1081-1118,1308-1315; rust/crates/api/session-controller/src/units/u003/assistant_stream.rs:121-205; rust/crates/api/session-controller/src/units/u003/wire.rs:885-938`

**Oracle evidence.** `packages/api/session-controller/src/client/transport.ts:190-285; packages/api/gateway/src/client/journal-stream.ts:214-335`

**Reproduction.**
1. Drop, duplicate, reorder, or partially overlap one durable websocket event; native appends it without continuity rejection or repair.
2. Skip one assistant-stream revision; no transport revision failure occurs.
3. Trim older history and scroll upward; entries passed to buffer_older are discarded.
**Artifacts.** `excerpts/rust-remote-session-event-stream.txt`, `excerpts/rust-assistant-stream-fold.txt`, `excerpts/rust-assistant-wire-revisions.txt`, `excerpts/rust-session-control-rebaseline.txt`, `excerpts/oracle-session-transport-revision-buffer.txt`, `negative-positive-grep-evidence.txt`

### STS-004 — forwarded remote events / multi-client waterfall behavior (high, residual-changed-confirmed-static)
**Finding.** The candidate adds parse_remote_event_downlink plus a hardcoded user-questions answerer, so the fleet54 blanket statement that every waterfall is ignored is obsolete. However there is still no oracle-equivalent owner event registry, Agent-context resolution, cancellation-aware generic waterfall dispatch, or listener result validation. Every non-user-questions waterfall—including approval/request—is answered immediately with outcome next at questions.rs:62-70 rather than surfaced for a native decision. The adjacent Rust Web client explicitly handles approval/request, while GPUI has no approval/request implementation under rust/apps/dsh-gpui/src. GPUI therefore cannot answer approval waterfalls and diverges from the oracle whenever it is the client expected to supply that decision.

**Rust evidence.** `rust/apps/dsh-gpui/src/main.rs:3388-3458,7078-7083; rust/apps/dsh-gpui/src/questions.rs:47-121; rust/crates/client/ui-core/src/interaction.rs:52-125`

**Oracle evidence.** `packages/api/gateway/src/client/remote-events.ts:72-125,130-260; packages/api/gateway/src/index.ts:630-704`

**Reproduction.**
1. Start the native shell so its owner $events stream connects.
2. Trigger a scoped approval/request waterfall for an Agent visible in the native client.
3. GPUI routes the invocation to questions/events, determines the event is not user-questions/request, and posts $events/result with outcome next without showing an approval decision.
4. With no other answering owner client, the Host waterfall settles as delegated/unanswered instead of receiving a native approval decision.
**Artifacts.** `excerpts/rust-main-host-event-listener.txt`, `excerpts/rust-questions-waterfall.txt`, `excerpts/rust-remote-event-downlink-parser.txt`, `excerpts/rust-web-client-approval-question-comparison.txt`, `excerpts/oracle-remote-events-waterfall-result.txt`, `excerpts/oracle-gateway-waterfall-delivery-settlement.txt`, `negative-positive-grep-evidence.txt`, `diff-fleet54-to-candidate-main.txt`

### STS-006 — terminal stale-client cleanup (high, residual-confirmed-static)
**Finding.** dispose() aborts lifetime/connector/attachment work and returns without awaiting connector, stream iterator, detached stream cleanup, or input-pump quiescence. detach() cancels pieces but does not track or join cleanup, unlike the oracle’s active plus previously detached cleanup await.

**Rust evidence.** `rust/crates/api/terminal-controller/src/units/u004c/model.rs:727-766`

**Oracle evidence.** `packages/api/terminal-controller/src/client/model.ts:304-345`

**Reproduction.**
1. Mount a terminal and produce slow input/render or detach during output.
2. Dispose the view/plugin.
3. Native dispose returns after cancellation signals rather than after active and previously detached streams have closed; late work can complete after unload.
**Artifacts.** `excerpts/rust-terminal-create-close-dispose.txt`, `excerpts/oracle-terminal-close-dispose.txt`, `blob-comparison-fleet54-to-candidate.txt`

### STS-007 — terminal input-control broadcast on attachment drop (medium, residual-confirmed-static)
**Finding.** Explicit async detach() broadcasts state when controlling input is removed, but TerminalAttachment Drop clears controller without broadcast_state(). Other clients can retain stale writable/controller state because dropping the attachment is part of the public Rust contract.

**Rust evidence.** `rust/crates/api/terminal-controller/src/units/u004b/terminal.rs:787-849`

**Oracle evidence.** `packages/api/terminal-controller/src/terminal.ts:93-125`

**Reproduction.**
1. Attach two clients so the newer attachment owns input.
2. Drop the controlling TerminalAttachment without awaiting detach().
3. Controller is cleared internally but no state frame tells other clients; stale writability/controller state remains visible.
**Artifacts.** `excerpts/rust-terminal-attachment-detach-drop.txt`, `excerpts/oracle-terminal-attachment-finally.txt`, `blob-comparison-fleet54-to-candidate.txt`

### STS-101 — model picker catalog/settings synchronization and reconnect generation (high, residual-confirmed-static-with-routing-regression-separated)
**Finding.** connection/reset still only notifies the goal activation bus. It does not resetGeneration the shared picker catalog or resetConnected/invalidate in-flight selection generations. model_selection_generation changes only when a new selection starts, so a selection RPC from the prior Host/event generation can still clear pending and write success/error state after reconnect. The catalog is not cleared/reloaded as a replacement Host generation boundary either. Exact grep finds no resetConnected/resetGeneration equivalent.

**Rust evidence.** `rust/apps/dsh-gpui/src/main.rs:3401-3408,6814-6897,7085-7124`

**Oracle evidence.** `packages/client/ui-model-selection/src/client/service.ts:43-75; packages/client/ui-model-selection/src/client/catalog.ts:43-115; packages/client/ui-model-selection/src/client/directory.ts:85-150`

**Reproduction.**
1. Start a native selectModel request.
2. Force the owner $events connection replacement/Host reset before it settles; the new ready frame synthesizes connection/reset.
3. apply_host_event handles that reset only through goal_activation_bus.notify_reset().
4. The old selection generation remains current and its late response writes picker state, contrary to the oracle resetConnected generation fence.
**Artifacts.** `excerpts/rust-main-host-event-listener.txt`, `excerpts/oracle-model-service-invalidation-reset.txt`, `excerpts/oracle-model-catalog-generation.txt`, `excerpts/oracle-model-directory-select-reset.txt`, `negative-positive-grep-evidence.txt`, `diff-fleet54-to-candidate-main.txt`

### STS-102 — session/selectModel reasoningEffort wire shape / model selection synchronization (high, residual-confirmed-static)
**Finding.** select_model still emits "reasoningEffort": selection.reasoning_effort through serde_json::json!. None therefore serializes as null, while both the oracle and Rust SelectModelRequest contract omit the property when absent. Host reasoning validation treats null as an explicit unsupported effort for non-reasoning models, so provider-default/non-reasoning selection can be rejected or lose dynamic-default semantics.

**Rust evidence.** `rust/apps/dsh-gpui/src/main.rs:6860-6880; rust/crates/client/ui-model-selection/src/units/u142b/mod.rs:681-707,2114-2131`

**Oracle evidence.** `packages/client/ui-model-selection/src/client/directory.ts:92-106; packages/client/ui-model-selection/src/client/ModelSelect.tsx:426-442; packages/llm/llm/src/index.ts:893-925`

**Reproduction.**
1. Open the native model picker in a session.
2. Pick a model row with no explicit effort, or choose provider default so reasoning_effort is None.
3. Observe outbound session/selectModel args: native sends reasoningEffort:null instead of omitting the key.
4. The oracle omits the key for the same selection; Host validation can reject the native wire shape for a non-reasoning model.
**Artifacts.** `excerpts/rust-main-host-event-listener.txt`, `excerpts/rust-select-model-wire-contract.txt`, `excerpts/oracle-model-select-effort-omit.txt`, `excerpts/oracle-model-directory-select-reset.txt`, `excerpts/oracle-llm-reasoning-null-validation.txt`, `diff-fleet54-to-candidate-main.txt`

### STS-103 — settings/document-updated event routing / model catalog and plugin invalidation (high, new-regression-confirmed-static)
**Finding.** The consolidated host_event_generation intercepts settings/document-updated into a dedicated HostEvent method and does not also forward it as a $events emit. Consequently the $events consumer predicate that explicitly includes settings/document-updated for refresh_model_catalog, and the plugin-manager subagent catalog predicate that includes the same event, are unreachable for that event. The dedicated branch only runs request_settings_describe. Fleet54 had a separate generic stream that republished every emit, including settings/document-updated.

**Rust evidence.** `rust/apps/dsh-gpui/src/main.rs:3429-3458,7088-7097,7143-7146,7262-7265`

**Oracle evidence.** `packages/client/ui-model-selection/src/client/service.ts:54-58; packages/client/ui-settings-models/src/client/index.ts:123-139`

**Reproduction.**
1. Open the native model picker or a plugin/subagent surface whose catalog depends on provider settings.
2. Change provider/model settings from another client so the Host emits settings/document-updated.
3. GPUI coalesces the frame into the dedicated settings/document-updated method and refreshes only settings describe.
4. The $events branch never receives the emit, so refresh_model_catalog and plugin_manager_surface.subagent_catalog_changed do not run; the picker/plugin surfaces remain stale until another invalidation or reconnect.
**Artifacts.** `excerpts/rust-main-host-event-listener.txt`, `excerpts/fleet54-main-generic-events-stream.txt`, `diff-fleet54-to-candidate-main.txt`, `excerpts/oracle-settings-models-invalidation.txt`, `excerpts/oracle-model-service-invalidation-reset.txt`

### STS-104 — live desktop Models settings page multi-client invalidation (high, residual-reclassified-confirmed-static)
**Finding.** NativeModelsSection loads its provider/settings snapshot when first opened and after its own edits, but neither it nor main.rs subscribes to settings/document-updated, credentials/record-updated, credentials/reference-updated, llm/adapters-updated, or connection/reset to refresh an already loaded Models page. ensure_loaded returns unless status is Idle, so merely revisiting the section does not resynchronize it. The oracle explicitly refreshes an already loaded Models store on all those pushed invalidations/reset.

**Rust evidence.** `rust/apps/dsh-gpui/src/models_settings.rs:2434-2565,2788-2812; rust/apps/dsh-gpui/src/main.rs:8860-8879`

**Oracle evidence.** `packages/client/ui-settings-models/src/client/index.ts:58-64,123-139`

**Reproduction.**
1. Open Settings → Models in GPUI and let the provider snapshot load.
2. From another client, change a provider credential or provider settings document (or reconnect the Host).
3. Keep or revisit the GPUI Models section without making a local edit.
4. Its status remains Ready, so ensure_loaded/load does not fetch the changed snapshot; stale rows/credentials/provider state remain visible.
**Artifacts.** `excerpts/rust-models-settings-loading.txt`, `excerpts/rust-main-host-event-listener.txt`, `excerpts/oracle-settings-models-invalidation.txt`, `blob-comparison-fleet54-to-candidate.txt`

### STS-105 — timed user-question foreground claim / event synchronization (high, new-in-candidate-feature-confirmed-static)
**Finding.** The new GPUI user-question answerer reads event.request["callId"] even though the wire contract places the tool identity at request.wait.callId, ignores wait.timed entirely, and never opens userQuestions/attachWait. It creates the waterfall with no Host-computed deadline or cancellation lifetime and forces dismissal to Cancel. For timed ask_user_question calls the Host countdown therefore continues as if no answer UI holds the wait, the card is keyed/dismissed as a non-tool question, and reconnect/cancellation behavior cannot match the oracle. Exact grep finds no attachWait/attach_wait use anywhere under rust/apps/dsh-gpui/src, while the adjacent Rust Web client implements userQuestions/attachWait.

**Rust evidence.** `rust/apps/dsh-gpui/src/questions.rs:52-90; rust/apps/dsh-gpui/src/main.rs:3388-3458`

**Oracle evidence.** `packages/client/ui-user-questions/src/client/index.ts:213-281; packages/interaction/user-questions/src/types.ts:147-169`

**Reproduction.**
1. Trigger a timed ask_user_question in a session visible to the native GPUI client.
2. Observe the forwarded waterfall request carries wait.callId and wait.timed.
3. GPUI looks only at top-level request["callId"], receives None, never calls userQuestions/attachWait, and starts a local waterfall without the Host remaining deadline.
4. The Host timed wait continues counting down as unclaimed; the native card can expire or lose synchronized cancellation/delegation state even while the user is answering.
**Artifacts.** `excerpts/rust-questions-waterfall.txt`, `excerpts/oracle-user-questions-wait-claim.txt`, `excerpts/oracle-user-questions-wait-contract.txt`, `excerpts/rust-web-client-approval-question-comparison.txt`, `negative-positive-grep-evidence.txt`

## Passing/fixed overlap
- **STS-005** remains fixed: close() joins operation_lock before remote.close, matching oracle await-this-creation ordering. Rust `rust/crates/api/terminal-controller/src/units/u004c/model.rs:692-725`, oracle `packages/api/terminal-controller/src/client/model.ts:304-320`.

## Important candidate changes not copied blindly from fleet54
- `main.rs` removed the fleet54 generic `spawn_events_stream` and consolidated permission/settings/events into `host_event_generation` (`diff-fleet54-to-candidate-main.txt`).
- New `questions.rs` handles `user-questions/request` and posts `$events/result`; this partially remediates STS-004 but does not implement approval/generic waterfalls and mishandles timed foreground waits (STS-105).
- The same consolidation newly prevents `settings/document-updated` from reaching `$events` consumers, producing STS-103.
- `models_settings.rs` changed, but still has no pushed invalidation/reset path for an already loaded live Models settings page, producing the reclassified STS-104.

## Artifact guide
- `result.json`: complete machine-readable verdict and reproduction steps.
- `pass-fail-matrix.json`: compact matrix.
- `freshness.json`: exact binary manifest verification.
- `runtime-lock-observations.log`: lock owner and no-steal decision.
- `negative-positive-grep-evidence.txt`: exact candidate grep evidence for missing generation/revision/dispatch/timed-claim pieces and newly present `$events/result` handling.
- `diff-fleet54-to-candidate-main.txt`: complete main.rs diff used for changed/residual/new classification.
- `excerpts/`: small numbered exact-candidate/oracle source excerpts; no binaries or large runtime state copied.
