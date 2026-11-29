# fleet50 sync-terminal-settings-residual evidence
## Scope and provenance
- Lane: `sync-terminal-settings-residual`
- Exact Rust candidate: `2af33fae601a4cfcadca2582fa313f4737286564` (`2af33fae`); all Rust file/line citations are from `git show` at that object, not the mutable parent checkout.
- TypeScript oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.
- Target: multi-client terminal/settings/event synchronization, reconnect/stale-client behavior.
- Validation mode: evidence-only static oracle comparison plus freshness verification. No product source edits, commits, pushes, PRs, branch switches, cargo builds, dependency installs, broad suites, or extra worktrees.
- Exact source object hashes and extraction commands: `source-object-hashes.json`; principal commands: `commands.log`; mechanical greps: `logs/mechanical-grep-evidence.txt`.

## Runtime freshness status and smoke evidence
- At the initial checks `/Users/devin/dsh-fleet50-runtime/build-manifest.json` was absent (`manifest-poll.jsonl`); polling continued while static oracle comparison proceeded. No fleet49 or older binary was used.
- The exact manifest later appeared with `candidate_commit` exactly `2af33fae601a4cfcadca2582fa313f4737286564`. The prelaunch manifest snapshot used by the probe had `built_at` / binary publication time `2026-11-29T08:54:13.563823+00:00`.
- Under mkdir lock `/tmp/dsh50-runtime-lock` (owner written, never stolen), `freshness.json` and `runtime-summary.json` record sha256, size, and mtime matches for both binaries immediately before launch. `dsh --version` exited 0 with `0.2.3-alpha.2`.
- `dsh-gpui` pid 60453 launched at `2026-11-29T09:02:41.921385Z`; backend readiness was observed at `09:02:43.793242Z`; first window screenshot was `09:02:42.410603Z`. The process stayed alive without panic through the probe and was then SIGTERMED as cleanup.
- Runtime smoke: `screenshots/07-terminal-before-kill.png` shows a bash terminal and output marker `FLEET50_SYNC_BEFORE_KILL`, confirming terminal create/attach/input/output in the exact binary. After SIGKILLing supervised `dsh desktop-host` pid 60463 at `09:02:53.697838Z`, `screenshots/08-after-backend-kill-1s.png` through `11-terminal-after-restart-type.png` show `Disconnected` plus a manual `Reconnect` control. Stderr records the initial websocket reset and repeated session-control generation failures while the backend stayed dead.
- Runtime scope limitation: killing the whole supervised backend matches the oracle backend-controller manual-retry model and does not prove websocket-only terminal replacement reconnect, session journal repair, forwarded waterfall replies, or model/settings multi-client synchronization. Static defects below therefore remain decisive. Runtime state `/tmp/dsh50-sync-terminal-settings-residual` was removed and the lock released.

## Executive result
**FAIL — 8 synchronization defects remain or regressed at exact candidate `2af33fae`.** Terminal close/create ordering (`STS-005`) is fixed, terminal physical carrier reconnect is substantially improved, and ordinary `settings/document-updated` invalidation is implemented in static shape, but the session event transport, forwarded remote event waterfalls, terminal stale-client cleanup, model catalog reconnect generation, and select-model wire contract still diverge from the oracle.

## Fleet45 classification matrix
- `STS-001`: **residual-unchanged**
- `STS-002`: **regressed-at-2af33fa** — fleet45 found the restart repair fixed; exact diff shows the fresh receiver/task abort regressed in this candidate
- `STS-003`: **residual-changed** — assistant revision fields/baseline folding changed, but transport continuity/repair/buffering remains absent
- `STS-004`: **residual-unchanged** — reusable Rust client-event machinery exists elsewhere, but GPUI still does not integrate it
- `STS-005`: **fixed-at-2af33fa** — close() now joins operation_lock before terminal/close, matching oracle creation ordering
- `STS-006`: **residual-unchanged**
- `STS-007`: **residual-unchanged**
- `STS-101`: **residual-changed** — main.rs now observes all named invalidation emits including llm/models-updated, but open picker reload/generation fencing/resetConnected remain wrong and models_host still omits llm/models-updated
- `STS-102`: **residual-unchanged**

## Pass/fail matrix
- **pass** — exact candidate source and oracle identification. Evidence: source-object-hashes.json; commands.log; oracle HEAD 4b399c39a6d1479cd84ca591b4d7c88e24d38a96
- **pass** — fleet45 target drift re-measured rather than copied. Evidence: logs/diff-central028-to-2af33fa.txt; targeted files materially changed
- **pass-static-caveated** — ordinary settings/document-updated invalidation resync. Evidence: main.rs:3436-3588 reconnecting permission/settings $events listener; main.rs:6485-6518 generation/rerun settings/describe; main.rs:7249-7268 invalidation settlement; oracle-settings-mirror-invalidation.txt. Caveated by no runtime exercise and by STS-004.
- **pass-static-caveated** — terminal physical carrier reconnect/stale input policy. Evidence: u004c/model.rs:375-460 supervises replacement generations; u004c/reconnect.rs:8-21 carrier classification/retry; remote.rs:1040-1215 marks websocket loss gateway/carrier-lost; matches oracle-terminal-model.txt. Caveated by STS-006/STS-007 and no runtime exercise.
- **pass-static** — terminal close/create ordering (`STS-005`). Evidence: u004c/model.rs:693-722 close now joins operation_lock before terminal/close; logs/terminal-close-fix-diff.txt; oracle terminal model.ts:308-320
- **fail** — session/follow automatic reconnect and stale-client notification (`STS-001`). Evidence: excerpts/rust-remote-session-event-stream-2af33fa.txt; oracle-remote-stream-reconnect.txt
- **fail** — assistant/session stream restart repair generation (`STS-002R`). Evidence: remote.rs:900-927; logs/restart-regression-diff.txt
- **fail** — journal ordering, durable continuity, bounded repair, assistant revision validation, older buffering (`STS-003`). Evidence: excerpts/rust-assistant-stream-fold-2af33fa.txt; excerpts/oracle-session-transport-revision-buffer.txt; excerpts/oracle-journal-stream-repair.txt; logs/mechanical-grep-evidence.txt
- **fail** — forwarded remote waterfall/cancel/result behavior (`STS-004`). Evidence: main.rs:3273-3276 and models_host.rs:292-311 accept ready/emit only; no waterfall or $events/result integration in rust/apps/dsh-gpui; oracle-remote-events-waterfall-result.txt
- **fail** — terminal dispose/detach quiescence (`STS-006`). Evidence: u004c/model.rs:728-762 returns after aborts; remote.rs:994-1010 hides stream JoinHandle; oracle terminal model.ts:323-343 awaits detaching
- **fail** — terminal attachment Drop controller-state broadcast (`STS-007`). Evidence: terminal.rs:788-824 vs 835-847; rust-web-terminal-attachment-stream-2af33fa.txt; oracle terminal.ts:108-120
- **fail** — model catalog/settings invalidation and reconnect generation reset (`STS-101`). Evidence: main.rs:6826-6904,7090-7125; models_host.rs:245-252; oracle-model-service-invalidation-reset.txt; oracle-model-catalog-generation.txt; oracle-model-directory-select-reset.txt
- **fail** — session/selectModel optional reasoningEffort omission (`STS-102`). Evidence: main.rs:6876-6884 emits reasoningEffort selection.reasoning_effort; rust-select-model-wire-contract-2af33fa.txt requires skip_serializing_if; oracle-model-select-effort-omit.txt
- **not-run-static-only** — runtime interaction/reconnect experiment. Evidence: manifest-poll.jsonl; /Users/devin/dsh-fleet50-runtime/build-manifest.json absent at checks; no runtime lock acquired and no binary launched

## Defects with exact reproduction
### STS-001 — session event synchronization / stale client (critical, residual-confirmed-static)
- Rust exact-candidate refs: `rust/apps/dsh-gpui/src/remote.rs:687-697,749-865,866-935,1678-1800; rust/crates/api/session-controller/src/units/u003/session.rs:676-705,981-1005,1681-1698; rust/crates/api/session-controller/src/units/u003/manager.rs:880-907`
- Oracle refs: `packages/api/gateway/src/client/remote-stream.ts:34-160; packages/api/gateway/src/client/journal-stream.ts:222-241,243-267,277-410`
- Divergence: A per-session session/follow stream is still one physical websocket generation with no automatic reconnect chain. follow() publishes frames until carrier end, sends at most the startup ready result, and never invokes the stored StreamFailureListener. dispose() aborts without quiescence. The separate reconnecting session/control stream refreshes list/projection state but handle_connected() does not resynchronize already-open per-session event streams, so the Session can remain apparently Open while its journal is stale.
- Reproduction:
  1. Open a native session and wait for session/follow snapshot.
  - Restart the Host or close only that websocket after startup.
  - Append events from another client.
  - The native follow loop exits without failure notification or replacement; control-stream recovery does not reopen the per-session journal stream.
- Evidence artifacts: `excerpts/rust-remote-session-event-stream-2af33fa.txt`, `excerpts/rust-session-open-buffer-fail-2af33fa.txt`, `excerpts/rust-session-manager-connected-2af33fa.txt`, `excerpts/oracle-remote-stream-reconnect.txt`, `excerpts/oracle-journal-stream-repair.txt`

### STS-002R — assistant/session stream restart repair generation (critical, new-regression-confirmed-static)
- Rust exact-candidate refs: `rust/apps/dsh-gpui/src/remote.rs:900-927; rust/crates/api/session-controller/src/units/u003/session.rs:476-483`
- Oracle refs: `packages/api/gateway/src/client/remote-stream.ts:64-69,98-160; packages/api/gateway/src/client/journal-stream.ts:222-225`
- Divergence: restart() regressed. At central028 it aborted the old task, replaced the stop watch channel, and passed a fresh false receiver. At 2af33fa it sends true into the original immutable stop channel, creates a fresh channel only to discard it, does not abort the old task, and passes self.stop.subscribe()—already true—to the replacement. The first websocket message reaches the loop and is dropped by the stop check before parsing, so the rebaseline generation can never install; the old generation can also linger if quiet. This disables the only repair path used when ClientAssistantStream returns Rebaseline.
- Reproduction:
  1. Open session/follow with assistant streaming.
  - Drop or reorder one assistant chunk so accept_frame returns Rebaseline.
  - publish_assistant_entry calls stream.restart().
  - The replacement follow task subscribes to a watch already containing true and exits on its first message instead of applying the snapshot; no repaired baseline follows.
- Evidence artifacts: `excerpts/rust-remote-session-event-stream-2af33fa.txt`, `excerpts/rust-assistant-stream-fold-2af33fa.txt`, `logs/restart-regression-diff.txt`

### STS-003 — session journal ordering, repair, assistant stream (critical, residual-changed-confirmed-static)
- Rust exact-candidate refs: `rust/apps/dsh-gpui/src/remote.rs:749-865,894-898; rust/crates/api/session-controller/src/units/u003/session.rs:1082-1110,1174-1224; rust/crates/api/session-controller/src/units/u003/assistant_stream.rs:121-255; rust/crates/api/session-controller/src/units/u003/wire.rs:923-937`
- Oracle refs: `packages/api/session-controller/src/client/transport.ts:199-254; packages/api/gateway/src/client/journal-stream.ts:277-410`
- Divergence: The transport still performs no oracle-equivalent journal continuity validation or bounded page repair. A snapshot may omit the opted-in assistant baseline because the wire field is Optional and accepted; durable event duplicate/overlap/gap/cursor ordering is unchecked; assistant frame revision is decoded but never compared with the opening baseline revision; a missing assistant Start still makes chunks inert rather than forcing carrier failure/repair; replacement snapshots are not cursor-validated. The object layer now calls buffer_older, but the Remote implementation remains a no-op, so buffered older entries cannot be restored locally. Revision fields and settlement-aware folding changed, but they are presentation folding rather than the oracle transport continuity/repair layer.
- Reproduction:
  1. Drop, duplicate, reorder, or partially overlap one durable websocket event; the native client appends it without transport continuity checks or repair.
  - Skip one assistant Start or one assistant-stream revision; chunks can be ignored or folded without the required revision failure.
  - Trim older history and scroll upward; Session.buffer_older forwards entries into a stream method whose implementation discards them.
- Evidence artifacts: `excerpts/rust-remote-session-event-stream-2af33fa.txt`, `excerpts/rust-assistant-stream-fold-2af33fa.txt`, `excerpts/rust-assistant-wire-revisions-2af33fa.txt`, `excerpts/rust-session-open-buffer-fail-2af33fa.txt`, `excerpts/oracle-session-transport-revision-buffer.txt`, `excerpts/oracle-journal-stream-repair.txt`, `logs/mechanical-grep-evidence.txt`

### STS-004 — forwarded remote events / multi-client waterfall behavior (critical, residual-confirmed-static)
- Rust exact-candidate refs: `rust/apps/dsh-gpui/src/main.rs:3202-3285,3436-3588; rust/apps/dsh-gpui/src/models_host.rs:255-348`
- Oracle refs: `packages/api/gateway/src/client/remote-events.ts:122-184,186-228; packages/api/gateway/src/index.ts:511-573,1219-1226`
- Divergence: The GPUI shell still opens independent $events streams but handles only ready/emit frames. waterfall and cancel frames fall through, and rust/apps/dsh-gpui contains no waterfall/RemoteEventDownlink/client_events/$events/result integration even though reusable Rust gateway client-event code now exists elsewhere. Owner streams therefore cannot answer scoped Host waterfalls or cancel deliveries; pending Host waterfalls can remain unanswered and first-result/delegation semantics diverge across clients.
- Reproduction:
  1. Start the native shell so its owner $events streams connect.
  - Trigger a scoped forwarded waterfall visible to owner clients.
  - The GPUI stream readers ignore the waterfall frame and never POST $events/result; cancel frames are ignored too.
  - The Host waterfall remains pending for those owner client generations or is settled by another client with different semantics.
- Evidence artifacts: `excerpts/rust-main-events-settings-model-2af33fa.txt`, `excerpts/rust-models-host-events-2af33fa.txt`, `excerpts/oracle-remote-events-waterfall-result.txt`, `logs/mechanical-grep-evidence.txt`, `logs/grep-waterfall-model-events.txt`

### STS-006 — terminal stale-client cleanup (high, residual-confirmed-static)
- Rust exact-candidate refs: `rust/crates/api/terminal-controller/src/units/u004c/model.rs:728-762; rust/apps/dsh-gpui/src/remote.rs:994-1010,1040-1201`
- Oracle refs: `packages/api/terminal-controller/src/client/model.ts:323-343`
- Divergence: dispose() still returns after mounted=false, lifetime abort, and detach() signals. detach() aborts the connection/connector/attachment cancellation and clears pending render state but never awaits the connector task, stream iterator, physical mux stream task, or input pump. NativeTerminalRemote.open_stream hides its JoinHandle in a fire-and-forget spawn, so callers cannot join websocket cancellation/close. Late frames or input completion can occur after unload, unlike the oracle which tracks and awaits all detaching stream cleanup.
- Reproduction:
  1. Mount a terminal with active output or input.
  - Dispose/unload the view while the attachment is active.
  - dispose returns immediately after cancellation signals; the physical stream task and consumer are not joined before the caller proceeds.
- Evidence artifacts: `excerpts/rust-terminal-model-lifecycle-2af33fa.txt`, `excerpts/rust-remote-terminal-stream-2af33fa.txt`, `excerpts/oracle-terminal-model.txt`

### STS-007 — terminal input-control broadcast on attachment drop (medium, residual-confirmed-static)
- Rust exact-candidate refs: `rust/crates/api/terminal-controller/src/units/u004b/terminal.rs:788-824,835-847; rust/apps/web/src/backend.rs:3209-3232`
- Oracle refs: `packages/api/terminal-controller/src/terminal.ts:108-120`
- Divergence: Explicit async detach() broadcasts state when the controlling attachment detaches, but TerminalAttachment Drop still clears controller without broadcast_state(). This is production-reachable: the web attach stream only reaches attachment.detach().await on natural stream termination; cancellation/drop of the Rust stream drops the attachment without executing that asynchronous tail. Other clients can retain stale writable/controller state.
- Reproduction:
  1. Attach two clients so the newer attachment owns input.
  - Cancel or drop the controlling terminal/attach stream before natural end.
  - TerminalAttachment Drop removes the follower/controller but emits no state frame; remaining clients keep stale writability/controller state.
- Evidence artifacts: `excerpts/rust-terminal-attachment-detach-drop-2af33fa.txt`, `excerpts/rust-web-terminal-attachment-stream-2af33fa.txt`, `excerpts/oracle-terminal-attachment-finally.txt`

### STS-101 — model catalog/settings synchronization and reconnect generation (medium, residual-changed-confirmed-static)
- Rust exact-candidate refs: `rust/apps/dsh-gpui/src/main.rs:5927-5928,6348-6400,6768-6904,7090-7125; rust/apps/dsh-gpui/src/models_host.rs:245-252,293-308; rust/apps/dsh-gpui/src/model_picker.rs:415-480`
- Oracle refs: `packages/client/ui-model-selection/src/client/service.ts:46-59; packages/client/ui-model-selection/src/client/catalog.ts:47-106; packages/client/ui-model-selection/src/client/directory.ts:92-143`
- Divergence: Model invalidation handling improved but remains incorrect. The shell now notices llm/adapters-updated, llm/models-updated, settings/document-updated, and credential update emits in apply_host_event and clears both catalog fields, but it only reloads composer_model_catalog through ensure_model_catalog. It does not increment model_catalog_generation, invoke request_model_catalog for an open picker, project the picker, or clear/reload the picker catalog; a pre-invalidation request can therefore pass the unchanged generation fence and reinstall stale catalog data. connection/reset only notifies the goal bus and does not reset catalog or in-flight selection generations, unlike oracle resetGeneration/resetConnected. The separate ModelsSettingsStore invalidation listener still omits llm/models-updated. Picker catalog state and in-flight selection can remain stale after multi-client settings/credential/model changes or reconnect.
- Reproduction:
  1. Open the native model picker and start or complete a catalog load.
  - From another client change model settings/credentials or emit llm/models-updated.
  - The invalidation clears fields without fencing/reloading/projecting the open picker; a pre-change request can repopulate stale data and the visible picker does not receive the fresh catalog generation.
  - Alternatively start selectModel before a Host connection reset; no resetConnected equivalent fences the late settlement in the replacement generation.
- Evidence artifacts: `excerpts/rust-main-events-settings-model-2af33fa.txt`, `excerpts/rust-models-host-events-2af33fa.txt`, `excerpts/rust-model-picker-actions-2af33fa.txt`, `excerpts/oracle-model-service-invalidation-reset.txt`, `excerpts/oracle-model-catalog-generation.txt`, `excerpts/oracle-model-directory-select-reset.txt`, `logs/mechanical-grep-evidence.txt`

### STS-102 — session/selectModel wire shape / model selection synchronization (high, residual-confirmed-static)
- Rust exact-candidate refs: `rust/apps/dsh-gpui/src/main.rs:6866-6904; rust/crates/client/ui-model-selection/src/units/u142b/mod.rs:681-704,2114-2132`
- Oracle refs: `packages/client/ui-model-selection/src/client/ModelSelect.tsx:426-438; packages/client/ui-model-selection/src/client/directory.ts:99-106; packages/llm/llm/src/index.ts:901-921`
- Divergence: The shell still hand-builds session/selectModel JSON with "reasoningEffort": selection.reasoning_effort. serde_json emits null when the Option is None. The oracle and the Rust ui-model-selection SelectModelRequest contract omit the key entirely when no explicit effort is selected. For a model without reasoning support, the Host oracle treats null as an explicit unsupported effort because null !== undefined and rejects selection; provider-default/non-reasoning selection can fail and the durable selection projection cannot synchronize as intended.
- Reproduction:
  1. Open the native picker in a session.
  - Choose a model row with no explicit reasoning effort, or choose the provider-default effort row so reasoning_effort is None.
  - The outbound request carries reasoningEffort:null instead of omitting the member.
  - The same selection in the oracle omits the member; Host validation can reject the native request for non-reasoning models.
- Evidence artifacts: `excerpts/rust-main-events-settings-model-2af33fa.txt`, `excerpts/rust-select-model-wire-contract-2af33fa.txt`, `excerpts/oracle-model-select-effort-omit.txt`, `excerpts/oracle-model-directory-select-reset.txt`, `excerpts/oracle-llm-reasoning-null-validation.txt`

## Static caveated passes / fixed checks
- `STS-005` is fixed: exact diff `logs/terminal-close-fix-diff.txt` shows `close()` now awaits the creation/refresh critical section before `terminal/close`, matching oracle `packages/api/terminal-controller/src/client/model.ts:308-320`.
- Terminal carrier reconnect is improved: `u004c/model.rs:375-460` replacement supervision plus `u004c/reconnect.rs:8-21` carrier classification broadly matches oracle replacement-generation policy. This is caveated by unproven runtime and residual cleanup defects `STS-006/STS-007`.
- Settings invalidation/resync shape is present: `main.rs:3436-3588` maintains a reconnecting `$events` generation, `main.rs:6485-6518` fences/reruns `settings/describe`, and `main.rs:7249-7268` settles `settings/document-updated`; this is a static caveated pass only and does not overcome `STS-004`/`STS-101`.

## Artifact discipline
Artifacts are small JSON/text/logs/source excerpts only. No binaries, node_modules, dependency caches, `.tmp` extraction payloads, target directories, or large runtime state were copied into this artifact directory. Temporary exact-source extraction `/tmp/fleet50-sync-exact-src` and runtime state `/tmp/dsh50-sync-terminal-settings-residual` were deleted before completion; no lane runtime processes remain.
