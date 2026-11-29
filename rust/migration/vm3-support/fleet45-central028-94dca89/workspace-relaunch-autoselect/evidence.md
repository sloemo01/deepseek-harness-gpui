# workspace-relaunch-autoselect validation evidence

Lane: `workspace-relaunch-autoselect`  
Exact candidate commit: `94dca89161d346718661593dcac0d0b06be36273` (`devin/vm3-central6eebbc-ui-validation`, central028 integration; manifest short central marker `028c2cb85`)  
TypeScript oracle checkout used for line references: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Artifact timestamp: 2026-11-29T06:10:45Z  
Result: **FAIL** — 9 defects, all classified **residual from fleet44** after direct revalidation at the exact candidate.

## Runtime evidence summary

The runtime manifest was present, exact, and fresh:

- manifest: `/Users/devin/dsh-fleet45-runtime/build-manifest.json`
- candidate commit: `94dca89161d346718661593dcac0d0b06be36273`
- binary: `/Users/devin/dsh-fleet45-runtime/dsh-gpui`
- binary built at: `2026-11-29T06:01:22.763363+00:00`
- binary mtime in manifest: `2026-11-29T06:01:22.634499+00:00`
- sha256 verified before launch: `5311fb821a3df62232ba7e1f7a9a9fd6367cd1ceb189e460af456ce3c76c9c8f`
- size verified: `58362464`
- verification evidence: `logs/binary-verification.txt`, `logs/build-manifest-copy.json`, `runtime-summary.json`

The GUI was serialized through `/tmp/dsh45-runtime-lock` without stealing another lane's lock:

- first wait observed another owner at `2026-11-29T06:09:40.849716Z`
- lock acquired by this lane: `2026-11-29T06:09:44.365528Z`, pid `4636`
- round 1 launched: `2026-11-29T06:09:44.369639Z`, backend ready `2026-11-29T06:09:44.590141Z`
- round 2 launched: `2026-11-29T06:09:54.069355Z`, backend ready `2026-11-29T06:09:54.467865Z`
- lock released: `2026-11-29T06:10:02.427971Z`
- isolated runtime state removed: `true`

Round 1 opened the `default-workspace` hero (`screenshots/01-round1-ready.png`). The deterministic prompt `fleet45 relaunch hydration probe alpha` was typed at `2026-11-29T06:09:46.893502Z` and submitted at `2026-11-29T06:09:47.202931Z`. By `screenshots/02-round1-after-submit.png` the session had nonblank shell evidence: the sidebar `Untitled` row was selected, the composer had moved to docked mode, and the bottom status read `1 turns 1 steps`. The durable session file existed at 2612 bytes in `logs/round1-after-quit-state-summary.json`; the persisted selection was `session-4c9cf3de-dec8-4756-99bc-4b053770ddb7`.

Round 2 structurally auto-selected the same workspace/session without any click: the same id remained in `logs/round2-before-quit-client-local-storage.json`, and screenshots show `default-workspace` with `Untitled` selected immediately. **Visible hydration failed**: `screenshots/03-round2-at-backend-ready.png`, `04-round2-hydrated-early.png`, and `05-round2-hydrated-settled.png` are byte-identical (`sha256 df3a6106dcceffff3864125422f238d72cd20967cda7108e1c1d634fa6cd4aa5`) and also byte-identical to the post-submit round-1 frame. Even 7.116 seconds after round-2 backend ready, the transcript viewport is blank while the nonblank status `1 turns 1 steps` remains visible.

The empty fake-provider request list is not evidence of a blank session: provider interaction is not required for the user prompt/turn shell evidence visible in the screenshots, and the test intentionally avoids real credentials/network.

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

- Oracle: `packages/client/ui-conversation/src/client/skeleton/ConversationContent.tsx:203-218` renders the session `Views`/transcript plus docked composer inside one scroll body for a non-hero active session; `ConversationMainPanel.tsx:32-35` resolves nonblank/loaded sessions away from hero.
- Candidate/evidence: exact-binary runtime evidence. `screenshots/02-round1-after-submit.png`, `03-round2-at-backend-ready.png`, `04-round2-hydrated-early.png`, and `05-round2-hydrated-settled.png` are byte-identical sha256 `df3a6106dcceffff3864125422f238d72cd20967cda7108e1c1d634fa6cd4aa5`.
- Evidence: round 1 submitted the prompt and reached nonblank shell evidence (`1 turns 1 steps`); round 2 restored `session-4c9cf3de-dec8-4756-99bc-4b053770ddb7` automatically, but screenshots at +0.325s, +1.633s, and +7.116s after backend ready still show no user prompt or transcript row.
- Reproduction:
  1. Use isolated HOME and the exact manifest dsh-gpui binary.
  1. Round 1: let default workspace/session open, type `fleet45 relaunch hydration probe alpha`, press Enter, wait about six seconds.
  1. Quit cleanly; verify `dsh.sessions.current` contains the same sessionId and a non-empty `session.v4.jsonl.zstd` exists.
  1. Relaunch with the same HOME. Do not click anything.
  1. Observed: workspace/session is selected automatically, but no user prompt or transcript row becomes visible even after seven seconds.

### WRA-D2-nonblank-restored-session-forced-blank-hero (high, residual)

**Workspace hint forces restored nonblank sessions to catalog-blank, causing hero instead of settling during replay**

- Oracle: `packages/client/ui-conversation/src/client/skeleton/ConversationMainPanel.tsx:21-35` uses the real catalog `summaryBlank`; loading nonblank sessions are settling, and only `summaryBlank===true`/open blank sessions are hero.
- Candidate/evidence: exact candidate `rust/apps/dsh-gpui/src/main.rs:2141-2149` sets `active_session_blank=Some(true)` whenever `workspace_hint.is_some()`; lines `1051-1066` then choose `Hero` because `selected_session_blank==Some(true)`. `active_session_blank` is assigned nowhere else (grep evidence in `logs/static-grep-evidence.txt` plus exact excerpt).
- Evidence: saved workspace sessions are passed through `hint_for_workspace_session` at `main.rs:21358-21364`, so even a nonblank restored session carries a hint. This mechanically diverges from the oracle and can flash the centered hero during startup replay.
- Reproduction: persist a nonblank workspace-owned session, relaunch, and observe the binding/replay window; candidate treats it as blank purely because the hint exists.

### WRA-D3-startup-restoration-not-navigation-cancelable (high, residual)

**Startup restoration is not superseded/cancelled by later user navigation**

- Oracle: `packages/client/ui-workspace/src/client/navigation.ts:487-503` creates an AbortSignal from `layout.beginNavigation()`, stores `restorationNavigation`, and only `replaceMain` if not aborted; oracle test `workspaces-service.client.spec.ts:1371-1392` requires this behavior.
- Candidate/evidence: exact candidate `rust/apps/dsh-gpui/src/main.rs:21351-21428` performs restore/connect/create with no navigation token/generation check; lines `21497-21506` unconditionally install whichever startup result arrives.
- Evidence: no `beginNavigation`/AbortSignal equivalent exists in the candidate startup path; stale startup work can overwrite a user-selected workspace/session/panel.
- Reproduction: launch with a slow persisted workspace restore, click another session/workspace or open another main panel before completion, and observe the late startup completion still install its stale target.

### WRA-D4-subagent-address-restoration-missing (high, residual)

**Persisted subagentAddress is ignored at startup**

- Oracle: `navigation.ts:475-479` restores `saved.subagentAddress` before consulting the parent session catalog; oracle test `workspaces-service.client.spec.ts:1534-1548` expects direct retain of the address without a parent catalog.
- Candidate/evidence: exact candidate `rust/apps/dsh-gpui/src/main.rs:2648-2649` immediately requires `saved.session_id` and a catalog summary; `startup_saved_selection` has no `subagent_address` branch. `logs/static-grep-evidence.txt` shows the only main.rs uses are persistence/helper plumbing, not startup restoration.
- Evidence: a persisted subagent-only selection falls through as if no selection exists and can initialize/connect/create an unrelated session instead of restoring the subagent.
- Reproduction: persist `dsh.sessions.current` with `subagentAddress` plus no catalog parent, relaunch, and observe that startup never uses the address.

### WRA-D5-unrequested-session-create-with-existing-history (high, residual)

**Startup creates a new ungrouped session when session history exists but no workspace target**

- Oracle: `navigation.ts:494-500` initializes a default workspace only when workspaces/items and sessions.ids are both empty and connects only when `target!==undefined`; oracle test `workspaces-service.client.spec.ts:359-364` expects no create when startup Session list already contains history.
- Candidate/evidence: exact candidate `main.rs:21398-21411` creates a new `workspace_id=None` session whenever `recent_workspace_id` returns None.
- Evidence: existing ungrouped history therefore causes an extra new session and selection replacement instead of requiring explicit user selection.
- Reproduction: have at least one existing ungrouped session but no valid saved current summary/workspace target, relaunch, and observe `sessions.create` with `workspace_id None`.

### WRA-D6-restore-failure-has-no-retry-loop (medium, residual)

**Initial restoration failure is terminal rather than retried on later ready projections**

- Oracle: `navigation.ts:440-461` resets `initial` to waiting after `restoreSelection` failure, so the next workspace/session projection notification retries.
- Candidate/evidence: exact candidate `main.rs:21508-21512` merely writes `runtime.error`; the startup select loop ends and no subscription-driven retry exists.
- Evidence: a transient Host/catalog failure leaves startup without the oracle recovery path.
- Reproduction: make workspace/session projection ready but fail initial retain/connect/create once, relaunch, and compare oracle retry behavior with candidate terminal error.

### WRA-D7-ineligible-blank-loses-workspace-affinity (medium, residual)

**Ineligible saved blank restoration targets the global recent workspace instead of the blank’s own workspace**

- Oracle: `navigation.ts:480-500` derives `workspace` as the workspace whose `sessionIds` includes the saved summary and uses `workspace?.workspaceId ?? recentWorkspace(...)`; test `workspaces-service.client.spec.ts:1142-1155` expects creation in that owning workspace.
- Candidate/evidence: exact candidate `main.rs:2660-2671` returns `None` for an ineligible blank without carrying its owning workspace; `main.rs:21388-21397` then uses only global `recent_workspace_id`.
- Evidence: the replacement blank can be created in an unrelated recent workspace.
- Reproduction: persist a blank in workspace A, make it ineligible (cwd mismatch/archive), make workspace B globally more recent, relaunch, and compare target workspace A (oracle) with B (candidate).

### WRA-D8-declined-blank-projection-refresh-missing (medium, residual)

**Host-declined named blanks are not projection-refreshed**

- Oracle: `navigation.ts:261-279` reloads projections when create returns a different Session id than the requested named blank; test `workspaces-service.client.spec.ts:1208-1218` covers it.
- Candidate/evidence: exact candidate `main.rs:2714-2740` always passes `session_id: Some(...)` but never compares the returned id with the requested id or refreshes the requested id after a decline. The correct logic exists only in unused `rust/crates/client/ui-core/src/workspace/navigation.rs:277-288`; exact-candidate grep found no `RestorationPlan`/`UiWorkspaceNavigator` consumer outside that planner module (`logs/static-grep-evidence.txt`).
- Evidence: a stale cached blank can continue to hide Host refusal/nonblank log metadata in the session tree and startup decisions.
- Reproduction: request reuse of a named blank that the Host declines by returning another id and observe that projections for the named id are not reloaded in the dsh-gpui startup path.

### WRA-D9-default-workspace-failure-not-oracle-notification (low, residual)

**Default workspace initialization failure becomes terminal runtime.error, not oracle defaultWorkspaceFailed notification semantics**

- Oracle: `navigation.ts:506-512` catches `initializeDefault` failure and notifies `{kind:"defaultWorkspaceFailed"}` while allowing startup recovery semantics.
- Candidate/evidence: exact candidate `main.rs:21381-21385` converts failure to `Err` and `main.rs:21508-21512` sets terminal `runtime.error`.
- Evidence: the user-facing failure mode and recovery path diverge from oracle behavior.
- Reproduction: force `workspaces.initialize_default` to fail on a completely empty install and relaunch; candidate reports startup runtime error, while oracle emits `defaultWorkspaceFailed` and returns undefined without replacing selection.

## Exact source excerpts

Small line-numbered excerpts are in `excerpts/`:

- `rust-conversation-shell-phase.txt`
- `rust-install-session-runtime.txt`
- `rust-startup-selection-helpers.txt`
- `rust-startup-async-flow.txt`
- `rust-startup-completion.txt`
- `rust-startup-tests.txt`
- `rust-ui-core-unused-navigation-planner.txt`
- `oracle-conversation-main-panel.txt`
- `oracle-conversation-content.txt`
- `oracle-navigation-create-restore-blank.txt`
- `oracle-navigation-startup-selection.txt`
- `oracle-test-*.txt`

The exact candidate does include local startup tests at `main.rs:21914-21977`, but they cover only the narrow saved nonblank / workspace blank / ungrouped blank / ineligible fallback decisions. They do not cover oracle cancellation, subagent restoration, no-create-with-history, retry, workspace affinity, declined blank projection refresh, or default-workspace notification behavior.

## Fleet44 overlap classification

Fleet44 artifacts were treated as stale input only. Each finding above was rechecked against exact candidate source or rerun against the exact candidate binary. The runtime defect WRA-D1 reproduced again at central028 despite the later visual-parity/assembler merge, so it is **residual**, not copied. The eight static defects remain in exact candidate source with the same oracle divergence, so they are also **residual**. No fleet44 workspace-relaunch defect was found fixed, and no additional new defect is counted in this lane.

## Files

- `result.json` — machine-readable lane result
- `pass-fail-matrix.json` — matrix and defect details/reproduction
- `static-defects.json` — static-exact-source defect evidence used to build the matrix
- `runtime-summary.json` — runtime timestamps, hashes, persisted ids, state summaries
- `logs/runtime-actions.jsonl` — ordered action log with exact UTC timestamps
- `logs/binary-verification.txt`, `logs/build-manifest-copy.json`, `logs/static-grep-evidence.txt`
- `screenshots/01..05` — runtime visual evidence
- `logs/dsh-gpui-round*.stderr.log` — process output
- `commands.txt` — exact command/operation record
- `relaunch_runtime.py`, `macgui.py`, `find-window.swift` — small runtime harness scripts

No product source was edited. No commits/pushes/PRs. No cargo builds, dependency installs, broad test suites, branch switches, or extra worktrees. No binaries, node_modules, target dirs, extraction trees, or isolated runtime payload caches were copied into artifacts. The temporary runtime root was removed by the driver and the lock was released.
