# workspace-relaunch-autoselect validation evidence

Lane: `workspace-relaunch-autoselect`  
Exact candidate commit: `a70f8725f89a66a9ba425bb05e98adaf4003fe28` (`devin/vm3-central6eebbc-ui-validation` / centraleb integration; manifest central marker `eb495ec39`)  
TypeScript oracle checkout used for line references: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Artifact timestamp: 2026-11-29T07:05:30Z  
Result: **FAIL** — 9 defects. Every fleet45 workspace-relaunch finding was directly revalidated and remains **residual**; none is fixed, none is merely stale, and no additional lane-scope defect is counted.

## Runtime evidence summary

The runtime manifest was present, exact, and fresh:

- manifest: `/Users/devin/dsh-fleet47-runtime/build-manifest.json`
- candidate commit: `a70f8725f89a66a9ba425bb05e98adaf4003fe28`
- binary: `/Users/devin/dsh-fleet47-runtime/dsh-gpui`
- binary built at: `2026-11-29T06:54:46.166035+00:00`
- binary mtime in manifest: `2026-11-29T06:54:46.046031+00:00`
- sha256 verified before launch: `4bf12c2cc894d0799ae1e714ffb08db3d1e0f704b3b8e6ef501511ad12af679d`
- size verified: `59187744`
- verification evidence: `logs/binary-verification.txt`, `logs/build-manifest-copy.json`, `runtime-summary.json`

The GUI was serialized through `/tmp/dsh47-runtime-lock` without stealing another lane's lock:

- this lane first waited while `right-sidebar-start-cards-residual` owned the lock (`2026-11-29T07:03:36.839669Z` through `07:04:06.841958Z`)
- lock acquired by this lane: `2026-11-29T07:04:14.775046Z`, pid `45150`
- round 1 launched: `2026-11-29T07:04:14.778547Z`, backend ready `2026-11-29T07:04:15.198144Z`
- round 2 launched: `2026-11-29T07:04:24.122732Z`, backend ready `2026-11-29T07:04:24.299724Z`
- lock released: `2026-11-29T07:04:31.856303Z`
- isolated runtime state removed: `true` (`/tmp/dsh47-workspace-relaunch-autoselect-runtime` absent after teardown)

Round 1 opened the `default-workspace` hero (`screenshots/01-round1-ready.png`). The deterministic prompt `fleet47 relaunch hydration probe alpha` was typed at `2026-11-29T07:04:16.477032Z` and submitted at `2026-11-29T07:04:17.331214Z`. The typed text is visible before submission in `screenshots/02a-round1-after-type.png`, and the prompt-derived title is visible in the sidebar/header in `screenshots/02-round1-after-submit.png`. The durable session file existed at 2946 bytes in `logs/round1-after-quit-state-summary.json`; `logs/round1-after-quit-session-log-summary.json` verifies that the decompressed durable log contains the exact prompt text and includes `turn/start` and `user/message` event types. Persisted selection was `session-16d963f5-d542-43c8-9f68-eb95768d7dfd`.

Round 2 structurally auto-selected the same workspace/session without any click: the same id remained in `logs/round2-before-quit-client-local-storage.json`, and screenshots show `default-workspace` with the prompt-derived session row selected immediately. **Visible hydration still failed.** `screenshots/03-round2-at-backend-ready.png`, `04-round2-hydrated-early.png`, and `05-round2-hydrated-settled.png` are byte-identical (`sha256 ae128f301c16a15d6c8d2df9d6d1ef387220c196850aa0999950427658159868`). They were captured at +0.298s, +1.568s, and +6.841s after round-2 backend ready. In the settled frame the title and bottom status `1 turns 1 steps` are visible, but the chat viewport contains no user prompt or transcript row.

One peripheral change relative to fleet45 is visible: round 2 is no longer byte-identical to round 1 because the prompt-derived title/status metadata has propagated further (`runtime-analysis.json`). That does not fix the oracle-visible transcript: the restored transcript viewport remains blank in every round-2 frame. The empty fake-provider request list is not evidence of a blank session; the session title, exact prompt text in the durable session log summary, `turn/start`/`user/message` event types, and `1 turns 1 steps` status establish nonblank session evidence, and the probe intentionally avoids real credentials/network.

## Pass/fail matrix

Machine-readable matrix: `pass-fail-matrix.json`. Summary:

| Surface | Result |
|---|---|
| exact binary freshness/hash | PASS |
| runtime lock serialization | PASS |
| initial default workspace/session open | PASS |
| round1 prompt becomes nonblank session | PASS |
| persisted session id across quit/relaunch | PASS |
| workspace/session auto-selection on relaunch | PASS |
| visible transcript hydration | FAIL — WRA-D1 residual |
| catalog-aware hero/settling hydration phase | FAIL — WRA-D2 residual |
| startup navigation cancellation | FAIL — WRA-D3 residual |
| subagent address restoration | FAIL — WRA-D4 residual |
| no implicit creation with existing history | FAIL — WRA-D5 residual |
| transient restore retry | FAIL — WRA-D6 residual |
| blank workspace affinity | FAIL — WRA-D7 residual |
| declined blank projection refresh | FAIL — WRA-D8 residual |
| default workspace failure semantics | FAIL — WRA-D9 residual |

## Defects

### WRA-D1-visible-history-blank-after-relaunch (critical, residual)

**Persisted nonblank session auto-selects but its transcript never visibly hydrates**

- Oracle: `packages/client/ui-conversation/src/client/skeleton/ConversationContent.tsx:203-218` renders the session `Views`/transcript plus docked composer inside one scroll body for a non-hero active session; `ConversationMainPanel.tsx:21-35` resolves nonblank/loaded sessions away from hero.
- Candidate/evidence: exact-binary runtime evidence. Round-2 screenshots 03/04/05 are byte-identical sha256 `ae128f301c16a15d6c8d2df9d6d1ef387220c196850aa0999950427658159868`.
- Evidence: round 1 submitted the prompt and produced nonblank durable/shell evidence; round 2 restored `session-16d963f5-d542-43c8-9f68-eb95768d7dfd` automatically. Even 6.841 seconds after backend ready, the transcript viewport is blank while title and `1 turns 1 steps` remain visible.
- Reproduction:
  1. Use isolated HOME and the exact manifest dsh-gpui binary.
  1. Round 1: let default workspace/session open, type `fleet47 relaunch hydration probe alpha`, press Enter, wait about six seconds.
  1. Quit cleanly; verify `dsh.sessions.current` contains the same sessionId and a non-empty `session.v4.jsonl.zstd` exists.
  1. Relaunch with the same HOME. Do not click anything.
  1. Observed: workspace/session is selected automatically, but no user prompt or transcript row becomes visible even after more than six seconds.

### WRA-D2-nonblank-restored-session-forced-blank-hero (high, residual)

**Workspace hint forces restored nonblank sessions to catalog-blank, causing hero instead of settling during replay**

- Oracle: `packages/client/ui-conversation/src/client/skeleton/ConversationMainPanel.tsx:21-35` uses the real catalog `summaryBlank`; loading nonblank sessions are settling, and only `summaryBlank===true`/open blank sessions are hero.
- Candidate/evidence: exact candidate `rust/apps/dsh-gpui/src/main.rs:2148-2156` sets `active_session_blank=Some(true)` whenever `workspace_hint.is_some()`; lines `1055-1073` then choose `Hero` because `selected_session_blank==Some(true)`. `active_session_blank` is assigned nowhere else (`logs/static-grep-evidence.txt`).
- Evidence: saved workspace sessions are passed through `hint_for_workspace_session` at `main.rs:21573-21581`, so even a nonblank restored session carries a hint. This mechanically diverges from the oracle and can flash the centered hero during startup replay.
- Reproduction: persist a nonblank workspace-owned session, relaunch, and observe the binding/replay window; candidate treats it as blank purely because the hint exists.

### WRA-D3-startup-restoration-not-navigation-cancelable (high, residual)

**Startup restoration is not superseded/cancelled by later user navigation**

- Oracle: `packages/client/ui-workspace/src/client/navigation.ts:487-503` creates an AbortSignal from `layout.beginNavigation()`, stores `restorationNavigation`, and only `replaceMain` if not aborted; oracle test `packages/client/ui-workspace/tests/workspaces-service.client.spec.ts:1371-1392` requires this behavior.
- Candidate/evidence: exact candidate `rust/apps/dsh-gpui/src/main.rs:21568-21644` performs restore/connect/create with no navigation token/generation check; lines `21714-21723` unconditionally install whichever startup result arrives.
- Evidence: no `beginNavigation`/AbortSignal equivalent exists in the candidate startup path; stale startup work can overwrite a user-selected workspace/session/panel.
- Reproduction: launch with a slow persisted workspace restore, click another session/workspace or open another main panel before completion, and observe the late startup completion still install its stale target.

### WRA-D4-subagent-address-restoration-missing (high, residual)

**Persisted subagentAddress is ignored at startup**

- Oracle: `navigation.ts:475-479` restores `saved.subagentAddress` before consulting the parent session catalog; oracle test `packages/client/ui-workspace/tests/workspaces-service.client.spec.ts:1534-1548` expects direct retain of the address without a parent catalog.
- Candidate/evidence: exact candidate `rust/apps/dsh-gpui/src/main.rs:2655-2656` immediately requires `saved.session_id` and a catalog summary; `startup_saved_selection` has no `subagent_address` branch. `logs/static-grep-evidence.txt` shows the only main.rs uses are persistence/helper plumbing, not startup restoration.
- Evidence: a persisted subagent-only selection falls through as if no selection exists and can initialize/connect/create an unrelated session instead of restoring the subagent.
- Reproduction: persist `dsh.sessions.current` with `subagentAddress` plus no catalog parent, relaunch, and observe that startup never uses the address.

### WRA-D5-unrequested-session-create-with-existing-history (high, residual)

**Startup creates a new ungrouped session when session history exists but no workspace target**

- Oracle: `navigation.ts:494-500` initializes a default workspace only when workspaces/items and sessions.ids are both empty and connects only when `target!==undefined`; oracle test `packages/client/ui-workspace/tests/workspaces-service.client.spec.ts:359-364` expects no create when startup Session list already contains history.
- Candidate/evidence: exact candidate `main.rs:21616-21628` creates a new `workspace_id=None` session whenever `recent_workspace_id` returns None.
- Evidence: existing ungrouped history therefore causes an extra new session and selection replacement instead of requiring explicit user selection.
- Reproduction: have at least one existing ungrouped session but no valid saved current summary/workspace target, relaunch, and observe `sessions.create` with `workspace_id None`.

### WRA-D6-restore-failure-has-no-retry-loop (medium, residual)

**Initial restoration failure is terminal rather than retried on later ready projections**

- Oracle: `navigation.ts:440-461` resets `initial` to waiting after `restoreSelection` failure, so the next workspace/session projection notification retries.
- Candidate/evidence: exact candidate `main.rs:21725-21729` merely writes `runtime.error`; the startup select loop ends and no subscription-driven retry exists. The invalidation subscription installed at `main.rs:21669-21713` only repaints after successful startup; it does not rerun restoration.
- Evidence: a transient Host/catalog failure leaves startup without the oracle recovery path.
- Reproduction: make workspace/session projection ready but fail initial retain/connect/create once, relaunch, and compare oracle retry behavior with candidate terminal error.

### WRA-D7-ineligible-blank-loses-workspace-affinity (medium, residual)

**Ineligible saved blank restoration targets the global recent workspace instead of the blank’s own workspace**

- Oracle: `navigation.ts:480-500` derives `workspace` as the workspace whose `sessionIds` includes the saved summary and uses `workspace?.workspaceId ?? recentWorkspace(...)`; test `packages/client/ui-workspace/tests/workspaces-service.client.spec.ts:1142-1155` expects creation in that owning workspace.
- Candidate/evidence: exact candidate `main.rs:2663-2678` returns `None` for an ineligible blank without carrying its owning workspace; `main.rs:21605-21628` then uses only global `recent_workspace_id` or creates ungrouped.
- Evidence: the replacement blank can be created in an unrelated recent workspace.
- Reproduction: persist a blank in workspace A, make it ineligible (cwd mismatch/archive), make workspace B globally more recent, relaunch, and compare target workspace A (oracle) with B (candidate).

### WRA-D8-declined-blank-projection-refresh-missing (medium, residual)

**Host-declined named blanks are not projection-refreshed**

- Oracle: `navigation.ts:261-279` reloads projections when create returns a different Session id than the requested named blank; test `packages/client/ui-workspace/tests/workspaces-service.client.spec.ts:1208-1218` covers it.
- Candidate/evidence: exact candidate `main.rs:2721-2742` and `2788-2796` pass `session_id: Some(...)` but never compare the returned id with the requested id or refresh the requested id after a decline. Correct logic exists only in unused `rust/crates/client/ui-core/src/workspace/navigation.rs:277-288`; exact-candidate grep found no `RestorationPlan`/`UiWorkspaceNavigator` consumer outside that planner module (`logs/static-grep-evidence.txt`).
- Evidence: a stale cached blank can continue to hide Host refusal/nonblank log metadata in the session tree and startup decisions.
- Reproduction: request reuse of a named blank that the Host declines by returning another id and observe that projections for the named id are not reloaded in the dsh-gpui startup path.

### WRA-D9-default-workspace-failure-not-oracle-notification (low, residual)

**Default workspace initialization failure becomes terminal runtime.error, not oracle defaultWorkspaceFailed notification semantics**

- Oracle: `navigation.ts:506-512` catches `initializeDefault` failure and notifies `{kind:"defaultWorkspaceFailed"}` while allowing startup recovery semantics; `packages/client/ui-workspace/tests/workspaces-service.client.spec.ts:366-370` covers notification.
- Candidate/evidence: exact candidate `main.rs:21598-21603` converts failure to `Err` and `main.rs:21725-21729` sets terminal `runtime.error`.
- Evidence: the user-facing failure mode and recovery path diverge from oracle behavior.
- Reproduction: force `workspaces.initialize_default` to fail on a completely empty install and relaunch; candidate reports startup runtime error, while oracle emits `defaultWorkspaceFailed` and returns undefined without replacing selection.

## Exact source excerpts

Small line-numbered excerpts are in `excerpts/`:

- `rust-conversation-shell-phase.txt`
- `rust-install-session-runtime.txt`
- `rust-replace-window-assembler.txt`
- `rust-startup-selection-helpers.txt`
- `rust-create-restore-connect-blank.txt`
- `rust-startup-async-flow.txt`
- `rust-startup-completion.txt`
- `rust-startup-tests.txt`
- `rust-ui-core-unused-navigation-planner.txt`
- `oracle-conversation-main-panel.txt`
- `oracle-conversation-content.txt`
- `oracle-navigation-create-restore-blank.txt`
- `oracle-navigation-startup-selection.txt`
- `oracle-test-*.txt`

The exact candidate still includes local startup tests at `main.rs:22130-22198`, but they cover only the narrow saved nonblank / workspace blank / ungrouped blank / ineligible fallback decisions. They do not cover oracle cancellation, subagent restoration, no-create-with-history, retry, workspace affinity, declined blank projection refresh, or default-workspace notification behavior.

## Fleet45 overlap classification

Fleet45 central028 artifacts were treated as potentially stale input only. Each finding above was rechecked against exact candidate source or rerun against the exact candidate binary. The runtime defect WRA-D1 reproduced at centraleb/a70f872 despite the later wave26/visual-parity work: metadata propagation changed slightly (title/status are visible), but the transcript itself remains blank, so it is **residual**, not copied. The eight static defects remain in exact candidate source with the same oracle divergence, so they are also **residual**. No fleet45 workspace-relaunch defect was found fixed; no fleet45 finding was discarded as stale; no additional new lane-scope defect is counted.

## Files

- `result.json` — machine-readable lane result
- `pass-fail-matrix.json` — matrix and defect details/reproduction
- `static-defects.json` — static exact-source defect evidence used to build the matrix
- `runtime-summary.json` — runtime timestamps, hashes, persisted ids, state summaries
- `runtime-analysis.json` — screenshot timing/hash comparison and auto-selection summary
- `logs/runtime-actions.jsonl` — ordered action log with exact UTC timestamps
- `logs/binary-verification.txt`, `logs/build-manifest-copy.json`, `logs/static-grep-evidence.txt`
- `screenshots/01..05` plus `02a-round1-after-type.png` — runtime visual evidence
- `logs/round*-session-log-summary.json` — tiny non-payload summaries proving durable prompt/user-message presence
- `logs/dsh-gpui-round*.stderr.log` — process output
- `commands.txt` — exact command/operation record
- `relaunch_runtime.py`, `macgui.py`, `find-window.swift` — small runtime harness scripts

No product source was edited. No commits/pushes/PRs. No cargo builds, dependency installs, broad test suites, branch switches, or extra worktrees. No binaries, node_modules, target dirs, extraction trees, or isolated runtime payload caches were copied into artifacts. The temporary runtime root was removed by the driver and the lock was released.
