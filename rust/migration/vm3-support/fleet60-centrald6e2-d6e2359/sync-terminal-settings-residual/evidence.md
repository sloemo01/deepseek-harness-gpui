# fleet60 sync-terminal-settings-residual evidence

Generated: `2026-11-29T15:35:21.681823Z`
Lane: `sync-terminal-settings-residual`
Candidate: `d6e23593aa48c69ef4e823a842eaddb61d2ad200`
Prior complete baseline used only as overlap checklist: `725e33f29b3c3e336fa9aade145c7de68d95701b` (fleet58)
Overall: **FAIL** with 11 active defects and 1 fixed overlap still passing.

## Scope and method

Validated multi-client terminal/settings/event synchronization, reconnect/stale-client behavior, forwarded event/waterfall ownership, model picker/settings invalidation, and terminal attachment cleanup at exact candidate `d6e23593aa48c69ef4e823a842eaddb61d2ad200`. Rust evidence was read only with `git show <candidate>:<path>` or read-only `git diff`/`git grep`; the mutable parent checkout content was not used as product evidence. TypeScript oracle excerpts were read read-only from `/Users/devin/repos/deepseek-harness` at HEAD `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` (dirty=`False`).

Mechanical evidence files: `source-object-hashes.json`, `blob-comparison-fleet58-to-candidate.txt`, `diff-fleet58-to-candidate-main.txt`, `diff-fleet58-to-candidate-event-window.txt`, `post-fleet58-feature-overlap.json`, `post-fleet58-diff-line-overlap.json`, `relevant-region-diff-overlap.json`, `exact-candidate-tree-grep.txt`, `build-models-store-usage.txt`, and `post-fleet58-commit-log.txt`.

## Binary freshness and runtime serialization

Manifest `/Users/devin/dsh-fleet60-runtime/build-manifest.json` candidate matches: `True`. Manifest built at `2026-11-29T15:20:18.665153+00:00`.
- `dsh` sha256 `39d7ac0d09629d5f2720aa41f64630f1223db53579f93c904d6fe260a940b35a` / size `62089168` / mtime `2026-11-29T07:20:18.515532`; manifest sha256 match `True`, size match `True`.
- `dsh-gpui` sha256 `15935f9946dc94184203e6efcdab01abc7d6260f40663d89277515c441e4f892` / size `60899936` / mtime `2026-11-29T07:20:18.576134`; manifest sha256 match `True`, size match `True`.

Runtime driver started under the mandatory serialization protocol but did **not** launch any app: `/tmp/dsh60-runtime-lock` was continuously owned by other fleet60 lanes for the driver's 240-second wait. Final recorded owner: `lane=bash-jobs-lifecycle-residual fleet60
pid=40497
acquired_at=2026-11-29T15:30:40.814294Z
`; blocked at `2026-11-29T15:30:59.044503Z`. No lock was stolen, no screenshots exist for this lane, and no runtime temp tree remains. Binary verification time is in `freshness.json`; launch/screenshot times are absent because launch was blocked.

## Candidate delta review (not blindly copied)

fleet58 725e33f2→fleet60 d6e23593 leaves remote.rs, questions.rs, models_settings.rs, models_host.rs, u003 session/manager/assistant_stream/wire/events, u004b terminal.rs, u004c model.rs, ui-core interaction.rs, and u142b model selection byte-identical. main.rs, desktop_remote.rs, Web client/backend, ui-settings-models section, and u004b shells.rs changed, but mechanical hunk overlap shows the main.rs changes are outside the lane synchronization regions and the added-line scan has zero occurrences of the lane repair terms. Post-fleet58 permission/runtime-context work is worker/agent-plane plumbing rather than GPUI approval waterfall dispatch; terminal ownership/settings changes are tests or web/backend behavior; Browser storage is workspace-scoped presentation state; provider-model catalog work does not reset picker generations or alter selectModel wire shape; the Account/Appearance/workspace-review/login-shell/docs changes do not intersect these seams.

Post-fleet58 commit log reviewed exactly:
- `e5a7c90157cd60b2e0a54031463240aa0c8d959b Project live permission rules into worker runtime context`
- `2157b812200e124a3c676756dd23bcd071597b1d Scope native Browser storage to its workspace`
- `baf4c68d191ffbb43b68cc6fc836d4d938a14118 Check credential-gated provider models in Desktop catalog`
- `d665758ea325f7206bf21a2f94ab5e8c2523302a Exercise Desktop terminals with real session owners`
- `b87ee10234a0688884e349fdf85897f5e225edc9 Test concurrent writes on a configurable settings namespace`
- `b0dac0b79a1b5939a93e46f38fe194cd0a49c912 Assert the oracle's header-only oversized body response`
- `9c9957240da06a59ad71ad7d581448b8b3df1631 Frame time context as a system reminder`
- `7affb5f7523693f8fa9af712fcd621cda1026c84 Match the DeepSeek Account signed-in indicator`
- `bb963a812db5fe8836564073f39c36db45c9e4f6 Match responsive Appearance cards to the oracle`
- `9f0026b706126d61e95d602b138217021582fe65 Match Web workspace review controls and preview sizing`
- `4a85728123e49f439b5386c5eb0d3f66db138c93 Keep the login shell first in Terminal`
- `d6e23593aa48c69ef4e823a842eaddb61d2ad200 docs: readme progress — fusion wave-2 (ask-question, permissions, think rows)`

Feature-specific review:
- Project live permission rules into worker runtime context: touches runtime_boot, u002 composer, agent_plane_bridge, sandbox factories, and js bridge; no GPUI questions.rs/approval waterfall repair.
- Scope native Browser storage to its workspace: accounts for almost all main.rs churn; hunks start around imports/browser state and later Browser rendering/test code, outside host event/model/settings regions.
- Check credential-gated provider models in Desktop catalog: desktop_remote test/catalog behavior only; no resetConnected/resetGeneration or selectModel wire-shape change.
- Exercise Desktop terminals with real session owners and concurrent settings namespace tests: test coverage/session identity changes, not terminal dispose/drop broadcast or GPUI settings-event forwarding repair.
- Time-context system reminder, Account indicator, Appearance cards, Web workspace review controls/preview sizing, login-shell ordering, and docs: disjoint or visual/test ordering changes; u004b shell ordering does not affect multi-client terminal control-state synchronization.

Key mechanical facts:

- Direct non-main implicated blobs are byte-identical from fleet58 to candidate (`blob-comparison-fleet58-to-candidate.txt`).
- `post-fleet58-diff-line-overlap.json` records zero added lines containing lane repair terms (`resetConnected`, `resetGeneration`, GPUI `approval/request`, `attachWait`, session/follow repair, terminal synchronization repair, settings forwarding repair).
- `relevant-region-diff-overlap.json` records no main.rs diff hunks overlapping the exact host-event/model/settings regions implicated here; the main.rs delta is Browser workspace storage plus tests/presentation.
- Exact grep in candidate `main.rs`: `resetConnected` 0, `resetGeneration` 0, `build_models_store` 0; `reasoningEffort` remains at line 6939.
- Exact grep in candidate `questions.rs`: `attachWait`/`attach_wait`/`timed`/`approval/request` all 0; top-level `event.request["callId"]` remains at line 76.
- Exact grep in candidate `models_settings.rs`: settings/credentials/llm invalidation and connection/reset subscriptions all 0.

## Pass/fail matrix

| ID | Surface | Result | Classification | Severity | fleet45 overlap |
|---|---|---|---|---|---|
| `STS-001` | session event synchronization / stale client | **fail** | residual-confirmed-static | critical | residual/stale-carried-forward |
| `STS-002R` | session follow restart/rebaseline generation | **fail** | residual-confirmed-static | critical | residual regression/stale-carried-forward |
| `STS-003` | session journal ordering, transport repair, assistant stream | **fail** | residual-confirmed-static | critical | residual/stale-carried-forward |
| `STS-004` | forwarded remote events / multi-client waterfall behavior | **fail** | residual-confirmed-static | high | residual but changed from the fleet45 blanket-missing behavior |
| `STS-006` | terminal stale-client cleanup | **fail** | residual-confirmed-static | high | residual/stale-carried-forward |
| `STS-007` | terminal input-control broadcast on attachment drop | **fail** | residual-confirmed-static | medium | residual/stale-carried-forward |
| `STS-101` | model picker catalog/settings synchronization and reconnect generation | **fail** | residual-confirmed-static | high | residual/stale-carried-forward |
| `STS-102` | session/selectModel reasoningEffort wire shape / model selection synchronization | **fail** | residual-confirmed-static | high | residual/stale-carried-forward |
| `STS-103` | settings/document-updated event routing / model catalog and plugin invalidation | **fail** | residual-confirmed-static | high | new-in-fleet55 regression now stale/carried forward |
| `STS-104` | live desktop Models settings page multi-client invalidation | **fail** | residual-confirmed-static | high | residual/stale-carried-forward |
| `STS-105` | timed user-question foreground claim / event synchronization | **fail** | residual-confirmed-static | high | new-in-fleet55 defect now stale/carried forward |
| `STS-005` | terminal close/create ordering | **pass** | fixed-still-passing-static | high | fixed |
| `RUNTIME` | fresh binary runtime measurement | **blocked** | runtime lock remained owned by other fleet60 lanes throughout the serialized driver wait; no lock was stolen and no app process was launched | info |  |

## Active defects

### STS-001 — critical — session event synchronization / stale client — residual-confirmed-static

Fleet45 overlap: `residual/stale-carried-forward`.

Rust: `rust/apps/dsh-gpui/src/remote.rs:681-705,749-865,868-956; rust/crates/api/session-controller/src/units/u003/session.rs:672-710,980-1005,1680-1699; rust/crates/api/session-controller/src/units/u003/manager.rs:879-907`.
Oracle: `packages/api/gateway/src/client/remote-stream.ts:1-170; packages/api/gateway/src/client/journal-stream.ts:214-335`.

Per-session session/follow remains one physical websocket generation. Carrier disconnect/end completes startup/error state and exits the task; the stored StreamFailureListener is never invoked, no reconnect chain is installed, dispose aborts without awaiting quiescence, and session/control handle_connected refreshes list/projection state without resynchronizing already-open per-session streams.

Reproduction:
1. Open a native session and wait for the session/follow snapshot.
1. Restart the Host or close that session/follow websocket after startup.
1. Append events from another client.
1. The native follow task has exited; no failure surface or replacement generation appears, so the native client remains stale.

fleet58→fleet60 assessment: still residual at d6e23593: the direct implicated non-main Rust blobs are byte-identical to fleet58; the 725e33f2→d6e23593 added-line scan has zero hits for resetConnected/resetGeneration, attachWait, approval/request in GPUI, session/follow repair, terminal synchronization repair, or settings-event forwarding; main.rs hunks are Browser workspace-storage/test/presentation changes and do not overlap the implicated synchronization regions; remote.rs is byte-identical and still never invokes the stored StreamFailureListener or installs a reconnect chain
Evidence: `excerpts/rust-remote-session-event-stream.txt`, `excerpts/rust-session-control-rebaseline.txt`, `excerpts/rust-session-manager-connected.txt`, `excerpts/oracle-remote-stream-reconnect.txt`, `excerpts/oracle-journal-stream-restart-dispose-repair.txt`, `negative-positive-grep-evidence.txt`, `source-object-hashes.json`, `post-fleet58-feature-overlap.json`, `post-fleet58-diff-line-overlap.json`, `relevant-region-diff-overlap.json`, `exact-candidate-tree-grep.txt`, `post-fleet58-commit-log.txt`

### STS-002R — critical — session follow restart/rebaseline generation — residual-confirmed-static

Fleet45 overlap: `residual regression/stale-carried-forward`.

Rust: `rust/apps/dsh-gpui/src/remote.rs:790-793,900-927; rust/crates/api/session-controller/src/units/u003/session.rs:1308-1315`.
Oracle: `packages/api/gateway/src/client/remote-stream.ts:34-160; packages/api/gateway/src/client/journal-stream.ts:214-267`.

restart() writes true into the original immutable stop watch, creates a fresh false channel and discards it, does not directly abort the old task, and passes self.stop.subscribe()—already true—to the replacement. The replacement drops its first websocket message before parsing, so the Rebaseline repair path can never install its snapshot.

Reproduction:
1. Open session/follow with assistant streaming.
1. Drop or reorder one assistant chunk so accept_frame returns Rebaseline.
1. publish_assistant_entry calls stream.restart().
1. The replacement task observes stop=true on its first message and exits before applying the repair snapshot.

fleet58→fleet60 assessment: still residual at d6e23593: the direct implicated non-main Rust blobs are byte-identical to fleet58; the 725e33f2→d6e23593 added-line scan has zero hits for resetConnected/resetGeneration, attachWait, approval/request in GPUI, session/follow repair, terminal synchronization repair, or settings-event forwarding; main.rs hunks are Browser workspace-storage/test/presentation changes and do not overlap the implicated synchronization regions; remote.rs/session.rs are byte-identical, so restart() still discards the fresh stop channel and the replacement starts with stop=true
Evidence: `excerpts/rust-remote-session-event-stream.txt`, `excerpts/rust-session-control-rebaseline.txt`, `excerpts/oracle-remote-stream-reconnect.txt`, `source-object-hashes.json`, `post-fleet58-feature-overlap.json`, `post-fleet58-diff-line-overlap.json`, `relevant-region-diff-overlap.json`, `exact-candidate-tree-grep.txt`, `post-fleet58-commit-log.txt`

### STS-003 — critical — session journal ordering, transport repair, assistant stream — residual-confirmed-static

Fleet45 overlap: `residual/stale-carried-forward`.

Rust: `rust/apps/dsh-gpui/src/remote.rs:809-834,894-898; rust/crates/api/session-controller/src/units/u003/session.rs:1081-1118,1308-1315; rust/crates/api/session-controller/src/units/u003/assistant_stream.rs:121-245; rust/crates/api/session-controller/src/units/u003/wire.rs:830-940`.
Oracle: `packages/api/session-controller/src/client/transport.ts:190-285; packages/api/gateway/src/client/journal-stream.ts:313-450`.

The native transport publishes snapshot/event/assistant frames directly without oracle-equivalent durable duplicate/overlap/gap/cursor validation or bounded page repair. wire.rs decodes assistant revision but assistant_stream.rs has no revision use or cross-frame revision fence; only intra-attempt chunk indexes are checked. buffer_older remains a no-op while the object layer forwards older entries into it. STS-002R makes the partial Rebaseline escape ineffective.

Reproduction:
1. Drop, duplicate, reorder, or partially overlap one durable websocket event; native appends it without oracle continuity rejection or repair.
1. Skip one assistant-stream revision; no transport revision failure occurs.
1. Trim older history and scroll upward; entries passed to buffer_older are discarded.

fleet58→fleet60 assessment: still residual at d6e23593: the direct implicated non-main Rust blobs are byte-identical to fleet58; the 725e33f2→d6e23593 added-line scan has zero hits for resetConnected/resetGeneration, attachWait, approval/request in GPUI, session/follow repair, terminal synchronization repair, or settings-event forwarding; main.rs hunks are Browser workspace-storage/test/presentation changes and do not overlap the implicated synchronization regions; u003 session/assistant_stream/wire/events are byte-identical; no durable cursor validation, page repair, revision fence, buffer_older implementation, or working rebaseline generation was added
Evidence: `excerpts/rust-remote-session-event-stream.txt`, `excerpts/rust-assistant-stream-fold.txt`, `excerpts/rust-assistant-wire-revisions.txt`, `excerpts/rust-session-control-rebaseline.txt`, `excerpts/oracle-session-transport-revision-buffer.txt`, `excerpts/oracle-journal-stream-restart-dispose-repair.txt`, `negative-positive-grep-evidence.txt`, `source-object-hashes.json`, `post-fleet58-feature-overlap.json`, `post-fleet58-diff-line-overlap.json`, `relevant-region-diff-overlap.json`, `excerpts/rust-event-window-incremental-update.txt`, `excerpts/rust-main-incremental-transcript-update.txt`, `diff-fleet58-to-candidate-event-window.txt`, `exact-candidate-tree-grep.txt`, `post-fleet58-commit-log.txt`

### STS-004 — high — forwarded remote events / multi-client waterfall behavior — residual-confirmed-static

Fleet45 overlap: `residual but changed from the fleet45 blanket-missing behavior`.

Rust: `rust/apps/dsh-gpui/src/main.rs:3435-3510,7139-7145; rust/apps/dsh-gpui/src/questions.rs:46-128; rust/crates/client/ui-core/src/interaction.rs:49-132`.
Oracle: `packages/api/gateway/src/client/remote-events.ts:72-125,130-260; packages/api/gateway/src/index.ts:630-704`.

The candidate retains parse_remote_event_downlink plus a hardcoded user-questions answerer, so the fleet45 blanket statement that every waterfall is ignored remains obsolete. There is still no oracle-equivalent owner event registry, Agent-context resolution, cancellation-aware generic waterfall dispatch, or listener result validation. Every non-user-questions waterfall—including approval/request—is immediately settled as outcome next rather than surfaced for a native decision; the adjacent Rust Web client explicitly handles approval/request and userQuestions/attachWait, while GPUI has no approval/request implementation. GPUI therefore cannot supply approval decisions when it is the expected client.

Reproduction:
1. Open a session in GPUI and trigger a tool approval waterfall.
1. The Host forwards approval/request over $events.
1. GPUI questions.rs takes the non-user-questions branch and posts outcome next without rendering an approval control.
1. If no other client owns an approval listener, the request cannot receive the native decision the oracle UI would supply.

fleet58→fleet60 assessment: still residual at d6e23593: questions.rs and ui-core interaction.rs are byte-identical; the post-fleet58 permission/runtime-context commit changed worker/agent-plane plumbing, not GPUI waterfall dispatch, and the mechanical added-line scan contains no GPUI approval/request implementation; non-user-questions waterfalls are still settled as next
Evidence: `excerpts/rust-main-host-event-listener.txt`, `excerpts/rust-questions-waterfall.txt`, `excerpts/rust-remote-event-downlink-parser.txt`, `excerpts/rust-web-client-approval-question-comparison.txt`, `excerpts/oracle-remote-events-waterfall-result.txt`, `excerpts/oracle-gateway-waterfall-delivery-settlement.txt`, `negative-positive-grep-evidence.txt`, `relevant-region-diff-overlap.json`, `exact-candidate-tree-grep.txt`, `source-object-hashes.json`, `post-fleet58-feature-overlap.json`, `post-fleet58-diff-line-overlap.json`, `post-fleet58-commit-log.txt`

### STS-006 — high — terminal stale-client cleanup — residual-confirmed-static

Fleet45 overlap: `residual/stale-carried-forward`.

Rust: `rust/crates/api/terminal-controller/src/units/u004c/model.rs:692-766`.
Oracle: `packages/api/terminal-controller/src/client/model.ts:304-345`.

dispose() aborts lifetime/connector/attachment work and returns without awaiting connector, stream iterator, detached stream cleanup, or input-pump quiescence. detach() cancels pieces but does not track or join cleanup, unlike the oracle’s active plus previously detached cleanup await.

Reproduction:
1. Open a terminal, attach it, and leave input/output work in flight.
1. Dispose the client view or unload the plugin.
1. Rust returns immediately after aborting pieces; downstream cleanup can still race a replacement attachment or Host generation.
1. The oracle only returns after active and previously detached stream iterators have closed.

fleet58→fleet60 assessment: still residual at d6e23593: the direct implicated non-main Rust blobs are byte-identical to fleet58; the 725e33f2→d6e23593 added-line scan has zero hits for resetConnected/resetGeneration, attachWait, approval/request in GPUI, session/follow repair, terminal synchronization repair, or settings-event forwarding; main.rs hunks are Browser workspace-storage/test/presentation changes and do not overlap the implicated synchronization regions; u004c/model.rs is byte-identical; post-fleet58 terminal-owner changes are test-harness ownership in desktop_remote.rs and shell ordering in u004b/shells.rs, not dispose/detach quiescence repair
Evidence: `excerpts/rust-terminal-create-close-dispose.txt`, `excerpts/oracle-terminal-close-dispose.txt`, `source-object-hashes.json`, `post-fleet58-feature-overlap.json`, `post-fleet58-diff-line-overlap.json`, `relevant-region-diff-overlap.json`, `exact-candidate-tree-grep.txt`, `post-fleet58-commit-log.txt`

### STS-007 — medium — terminal input-control broadcast on attachment drop — residual-confirmed-static

Fleet45 overlap: `residual/stale-carried-forward`.

Rust: `rust/crates/api/terminal-controller/src/units/u004b/terminal.rs:787-849`.
Oracle: `packages/api/terminal-controller/src/terminal.ts:93-125`.

Explicit async detach() broadcasts state when controlling input is removed, but TerminalAttachment Drop clears controller without broadcast_state(). Other clients can retain stale writable/controller state because dropping the attachment is part of the public Rust contract.

Reproduction:
1. Attach a controlling client and a second follower to one terminal.
1. Drop the controlling TerminalAttachment without calling detach().await.
1. The controller is cleared in Drop but no state frame is broadcast, so the surviving follower is not told that writability/control changed.

fleet58→fleet60 assessment: still residual at d6e23593: the direct implicated non-main Rust blobs are byte-identical to fleet58; the 725e33f2→d6e23593 added-line scan has zero hits for resetConnected/resetGeneration, attachWait, approval/request in GPUI, session/follow repair, terminal synchronization repair, or settings-event forwarding; main.rs hunks are Browser workspace-storage/test/presentation changes and do not overlap the implicated synchronization regions; u004b/terminal.rs is byte-identical; u004b/shells.rs changed only shell discovery ordering/tests and does not broadcast control state from TerminalAttachment Drop
Evidence: `excerpts/rust-terminal-attachment-detach-drop.txt`, `excerpts/oracle-terminal-attachment-finally.txt`, `source-object-hashes.json`, `post-fleet58-feature-overlap.json`, `post-fleet58-diff-line-overlap.json`, `relevant-region-diff-overlap.json`, `exact-candidate-tree-grep.txt`, `post-fleet58-commit-log.txt`

### STS-101 — high — model picker catalog/settings synchronization and reconnect generation — residual-confirmed-static

Fleet45 overlap: `residual/stale-carried-forward`.

Rust: `rust/apps/dsh-gpui/src/main.rs:3435-3510,6868-6960,7139-7229`.
Oracle: `packages/client/ui-model-selection/src/client/service.ts:43-75; packages/client/ui-model-selection/src/client/catalog.ts:43-107; packages/client/ui-model-selection/src/client/directory.ts:85-150`.

connection/reset still only notifies the goal activation bus. It does not resetGeneration the shared picker catalog or resetConnected/invalidate in-flight selection generations. model_selection_generation changes only when a new selection starts, so a selection RPC from the prior Host/event generation can still clear pending and write success/error state after reconnect. The catalog is not cleared/reloaded as a replacement Host generation boundary either. Exact grep finds no resetConnected/resetGeneration equivalent.

Reproduction:
1. Open the model picker and begin a selection RPC.
1. Restart/replace the Host or remote event generation before the RPC settles.
1. The GPUI connection/reset branch does not invalidate that selection generation or reset the catalog.
1. The stale pre-reset RPC can settle into the new generation and the picker can retain prior-Host catalog state.

fleet58→fleet60 assessment: still residual at d6e23593: the direct implicated non-main Rust blobs are byte-identical to fleet58; the 725e33f2→d6e23593 added-line scan has zero hits for resetConnected/resetGeneration, attachWait, approval/request in GPUI, session/follow repair, terminal synchronization repair, or settings-event forwarding; main.rs hunks are Browser workspace-storage/test/presentation changes and do not overlap the implicated synchronization regions; catalog credential-gating evidence in desktop_remote.rs is test/composition payload behavior, while main.rs still has no resetConnected/resetGeneration and the generation check is only against later local selections
Evidence: `excerpts/rust-main-host-event-listener.txt`, `excerpts/oracle-model-service-invalidation-reset.txt`, `excerpts/oracle-model-catalog-generation.txt`, `excerpts/oracle-model-directory-select-reset.txt`, `negative-positive-grep-evidence.txt`, `relevant-region-diff-overlap.json`, `exact-candidate-tree-grep.txt`, `source-object-hashes.json`, `post-fleet58-feature-overlap.json`, `post-fleet58-diff-line-overlap.json`, `post-fleet58-commit-log.txt`

### STS-102 — high — session/selectModel reasoningEffort wire shape / model selection synchronization — residual-confirmed-static

Fleet45 overlap: `residual/stale-carried-forward`.

Rust: `rust/apps/dsh-gpui/src/main.rs:6918-6958; rust/crates/client/ui-model-selection/src/units/u142b/mod.rs:653-707,2088-2135`.
Oracle: `packages/client/ui-model-selection/src/client/directory.ts:92-106; packages/client/ui-model-selection/src/client/ModelSelect.tsx:426-442; packages/llm/llm/src/index.ts:893-925`.

select_model still emits "reasoningEffort": selection.reasoning_effort through serde_json::json!. None therefore serializes as null, while both the oracle and Rust SelectModelRequest contract omit the property when absent. Host reasoning validation treats null as an explicit unsupported effort for non-reasoning models, so provider-default/non-reasoning selection can be rejected or lose dynamic-default semantics.

Reproduction:
1. Select a non-reasoning model or choose provider/default effort in GPUI.
1. The wire body contains reasoningEffort:null instead of omitting the key.
1. The Host validates null as an explicit effort and can reject the selection even though the oracle omits the property and uses the provider default.

fleet58→fleet60 assessment: still residual at d6e23593: the direct implicated non-main Rust blobs are byte-identical to fleet58; the 725e33f2→d6e23593 added-line scan has zero hits for resetConnected/resetGeneration, attachWait, approval/request in GPUI, session/follow repair, terminal synchronization repair, or settings-event forwarding; main.rs hunks are Browser workspace-storage/test/presentation changes and do not overlap the implicated synchronization regions; main.rs and u142b still construct reasoningEffort through serde_json::json!, so None serializes as null instead of omitting the key
Evidence: `excerpts/rust-main-host-event-listener.txt`, `excerpts/rust-select-model-wire-contract.txt`, `excerpts/oracle-model-select-effort-omit.txt`, `excerpts/oracle-model-directory-select-reset.txt`, `excerpts/oracle-llm-reasoning-null-validation.txt`, `relevant-region-diff-overlap.json`, `source-object-hashes.json`, `post-fleet58-feature-overlap.json`, `post-fleet58-diff-line-overlap.json`, `exact-candidate-tree-grep.txt`, `post-fleet58-commit-log.txt`

### STS-103 — high — settings/document-updated event routing / model catalog and plugin invalidation — residual-confirmed-static

Fleet45 overlap: `new-in-fleet55 regression now stale/carried forward`.

Rust: `rust/apps/dsh-gpui/src/main.rs:3435-3510,7139-7229,7312-7328`.
Oracle: `packages/client/ui-model-selection/src/client/service.ts:54-58; packages/client/ui-settings-models/src/client/index.ts:123-139`.

The consolidated host_event_generation intercepts settings/document-updated into a dedicated HostEvent method and does not also forward it as a $events emit. Consequently the $events consumer predicate that explicitly includes settings/document-updated for refresh_model_catalog, and the plugin-manager subagent catalog predicate that includes the same event, are unreachable for that event. The dedicated branch only runs request_settings_describe.

Reproduction:
1. Open the native model picker or a plugin/subagent surface whose catalog depends on provider settings.
1. Change provider/model settings from another client so the Host emits settings/document-updated.
1. GPUI coalesces the frame into the dedicated settings/document-updated method and refreshes only settings describe.
1. The $events branch never receives the emit, so refresh_model_catalog and plugin_manager_surface.subagent_catalog_changed do not run; picker/plugin surfaces remain stale until another invalidation or reconnect.

fleet58→fleet60 assessment: still residual at d6e23593: the direct implicated non-main Rust blobs are byte-identical to fleet58; the 725e33f2→d6e23593 added-line scan has zero hits for resetConnected/resetGeneration, attachWait, approval/request in GPUI, session/follow repair, terminal synchronization repair, or settings-event forwarding; main.rs hunks are Browser workspace-storage/test/presentation changes and do not overlap the implicated synchronization regions; settings concurrent-write work is web-backend test coverage; main.rs still intercepts settings/document-updated before `$events`, so refresh_model_catalog and plugin invalidation predicates remain unreachable for that event
Evidence: `excerpts/rust-main-host-event-listener.txt`, `relevant-region-diff-overlap.json`, `excerpts/oracle-settings-models-invalidation.txt`, `excerpts/oracle-model-service-invalidation-reset.txt`, `source-object-hashes.json`, `post-fleet58-feature-overlap.json`, `post-fleet58-diff-line-overlap.json`, `exact-candidate-tree-grep.txt`, `post-fleet58-commit-log.txt`

### STS-104 — high — live desktop Models settings page multi-client invalidation — residual-confirmed-static

Fleet45 overlap: `residual/stale-carried-forward`.

Rust: `rust/apps/dsh-gpui/src/models_settings.rs:2478-2570,2788-2820; rust/apps/dsh-gpui/src/main.rs:5657-5664,8922-8941; rust/apps/dsh-gpui/src/models_host.rs:237-357,497-516`.
Oracle: `packages/client/ui-settings-models/src/client/index.ts:58-64,123-139`.

NativeModelsSection loads its provider/settings snapshot when first opened and after its own edits, but the live section itself has no settings/document-updated, credentials/record-updated, credentials/reference-updated, llm/adapters-updated, or connection/reset subscription. main.rs separately constructs ModelsSettingsStore with NativeModelsHost::new and NativeModelsSection::new; it never calls models_host::build_models_store, the only construction path that would spawn the invalidation bridge. Exact tree grep finds build_models_store only at its definition (migration overlap text aside), so the apparently oracle-like bridge in models_host.rs is dead product wiring for the live desktop Models page. ensure_loaded returns unless status is Idle, so revisiting the section does not resynchronize it. The oracle explicitly refreshes an already loaded Models store on all those pushed invalidations/reset.

Reproduction:
1. Open Settings → Models in GPUI and let the provider snapshot load.
1. From another client, change a provider credential or provider settings document (or reconnect the Host).
1. Keep or revisit the GPUI Models section without making a local edit.
1. Its status remains Ready, so ensure_loaded/load does not fetch the changed snapshot; stale rows/credentials/provider state remain visible.

fleet58→fleet60 assessment: still residual at d6e23593: models_settings.rs/models_host.rs are byte-identical; ui-settings-models section changes are the Account signed-in visual indicator, main.rs still directly calls ModelsSettingsStore::new/NativeModelsHost::new, exact grep shows build_models_store only at its definition/commentary, and the live section still has no invalidation subscription
Evidence: `excerpts/rust-models-settings-loading.txt`, `excerpts/rust-main-models-loading.txt`, `excerpts/rust-main-host-event-listener.txt`, `excerpts/oracle-settings-models-invalidation.txt`, `source-object-hashes.json`, `post-fleet58-feature-overlap.json`, `excerpts/rust-models-host-invalidation-bridge.txt`, `build-models-store-usage.txt`, `post-fleet58-diff-line-overlap.json`, `relevant-region-diff-overlap.json`, `exact-candidate-tree-grep.txt`, `post-fleet58-commit-log.txt`

### STS-105 — high — timed user-question foreground claim / event synchronization — residual-confirmed-static

Fleet45 overlap: `new-in-fleet55 defect now stale/carried forward`.

Rust: `rust/apps/dsh-gpui/src/questions.rs:52-90; rust/apps/dsh-gpui/src/main.rs:3435-3510; rust/crates/client/ui-user-questions/src/units/u123c/contract.rs:342-435,821-849`.
Oracle: `packages/client/ui-user-questions/src/client/index.ts:213-281; packages/interaction/user-questions/src/types.ts:147-169`.

The GPUI user-question answerer reads event.request["callId"] even though the wire contract places the tool identity at request.wait.callId, ignores wait.timed entirely, and never opens userQuestions/attachWait. It creates the waterfall with no Host-computed deadline or cancellation lifetime and forces dismissal to Cancel. For timed ask_user_question calls the Host countdown therefore continues as if no answer UI holds the wait, the card is keyed/dismissed as a non-tool question, and reconnect/cancellation behavior cannot match the oracle. Exact grep finds no attachWait/attach_wait use anywhere in GPUI questions.rs, while the adjacent Rust Web client implements userQuestions/attachWait. The candidate u123c countdown/test edits do not touch the constructor or attach_waterfall semantics.

Reproduction:
1. Trigger a timed ask_user_question in a session visible to the native GPUI client.
1. Observe the forwarded waterfall request carries wait.callId and wait.timed.
1. GPUI looks only at top-level request["callId"], receives None, never calls userQuestions/attachWait, and starts a local waterfall without the Host remaining deadline.
1. The Host timed wait continues counting down as unclaimed; the native card can expire or lose synchronized cancellation/delegation state even while the user is answering.

fleet58→fleet60 assessment: still residual at d6e23593: questions.rs is byte-identical despite the docs ask-question progress claim; exact grep finds no attachWait/timed in GPUI questions.rs, and the code still reads top-level request["callId"] rather than request.wait.callId
Evidence: `excerpts/rust-questions-waterfall.txt`, `excerpts/rust-question-waterfall-contract.txt`, `excerpts/oracle-user-questions-wait-claim.txt`, `excerpts/oracle-user-questions-wait-contract.txt`, `excerpts/rust-web-client-approval-question-comparison.txt`, `negative-positive-grep-evidence.txt`, `relevant-region-diff-overlap.json`, `exact-candidate-tree-grep.txt`, `source-object-hashes.json`, `post-fleet58-feature-overlap.json`, `post-fleet58-diff-line-overlap.json`, `post-fleet58-commit-log.txt`

## Fixed overlap still passing

- `STS-005`: close() joins operation_lock before remote.close, matching oracle await-this-creation ordering. u004c/model.rs is byte-identical from fleet58 to d6e23593 and the post-fleet58 terminal changes do not regress this ordering. Assessment: still passing at d6e23593: terminal client model blob is byte-identical to fleet58 and close() still joins operation_lock before remote.close Evidence: `excerpts/rust-terminal-create-close-dispose.txt`, `excerpts/oracle-terminal-close-dispose.txt`, `source-object-hashes.json`, `post-fleet58-feature-overlap.json`, `post-fleet58-diff-line-overlap.json`, `relevant-region-diff-overlap.json`, `exact-candidate-tree-grep.txt`, `post-fleet58-commit-log.txt`

## Exact oracle/reference index

Important oracle references: `packages/api/gateway/src/client/remote-stream.ts:1-170`, `packages/api/gateway/src/client/journal-stream.ts:214-450`, `packages/api/session-controller/src/client/transport.ts:190-285`, `packages/api/gateway/src/client/remote-events.ts:72-260`, `packages/api/terminal-controller/src/client/model.ts:304-345`, `packages/api/terminal-controller/src/terminal.ts:93-125`, `packages/client/ui-model-selection/src/client/service.ts:43-75`, `packages/client/ui-settings-models/src/client/index.ts:58-139`, `packages/client/ui-user-questions/src/client/index.ts:213-281`. Numbered excerpts with exact line prefixes are under `excerpts/`; each Rust excerpt header names candidate `d6e23593aa48c69ef4e823a842eaddb61d2ad200`.

## Commands and logs

Exact command forms are in `commands.txt`; additional artifact-generation commands are embedded in `generate_static.py`, `write_results60.py`, and `write_evidence60.py`. Static stdout/stderr are `static-generation.stdout.json` and `static-generation.stderr.log`; result stderr/stdout are `write-results.stdout.json` and `write-results.stderr.log`. Runtime stdout/stderr are `run-validation.stdout.log` and `run-validation.stderr.log`; lock waiting evidence is `logs/runtime-actions.jsonl`. No product source was edited, no commit/push/PR action was taken, and no large runtime state was copied into artifacts.
