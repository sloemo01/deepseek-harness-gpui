# workspace-relaunch-autoselect validation evidence

Lane: `workspace-relaunch-autoselect`  
Candidate commit: `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1`  
Artifact timestamp: 2026-11-29T05:37:01.341261Z  
Result: **FAIL** — 9 defects.

## Runtime evidence summary

The runtime manifest was present and exact. `/Users/devin/dsh-fleet44-runtime/dsh-gpui` was verified before launch:

- manifest `built_at`: `2026-11-29T05:19:43.209565+00:00`
- sha256: `da3cb785c40331299c8a8946dd4fb9fe34004e8a8d6d500fda4733c1130b88f8`
- size: `57649424`
- verification result: `true` in `runtime-summary.json`

The GUI was serialized through `/tmp/dsh44-runtime-lock`:

- lock acquired: `2026-11-29T05:32:24.332919Z`, pid `49931`
- round 1 launched: `2026-11-29T05:32:24.353843Z`, backend ready `2026-11-29T05:32:24.708981Z`
- round 2 launched: `2026-11-29T05:32:33.287314Z`, backend ready `2026-11-29T05:32:33.643856Z`
- lock released: `2026-11-29T05:32:41.408355Z`
- isolated runtime state removed: `True`

Round 1 opened `default-workspace` hero (`screenshots/01-round1-ready.png`). The deterministic prompt `fleet44 relaunch hydration probe alpha` was typed and submitted. By `screenshots/02-round1-after-submit.png` the session was nonblank by visible shell evidence: the sidebar `Untitled` row was selected, the composer had moved to docked mode, and the bottom status read `1 turns 1 steps`. The durable session file existed at 2608 bytes in `logs/round1-after-quit-state-summary.json`; the persisted selection was `session-85e84d51-f772-4737-8698-725adcb58251`.

Round 2 structurally auto-selected the same workspace/session without any click: the same id remained in `logs/round2-before-quit-client-local-storage.json`, and screenshots show `default-workspace` with `Untitled` selected immediately. **Visible hydration failed**: `screenshots/03-round2-at-backend-ready.png`, `04-round2-hydrated-early.png`, and `05-round2-hydrated-settled.png` are byte-identical (`sha256 d9c0ad3c...`) and identical to the post-submit round-1 frame. Even 7.1 seconds after round-2 backend ready, the transcript viewport is blank while the nonblank status `1 turns 1 steps` remains visible.

The empty fake-provider request list is not evidence of a blank session: provider interaction is not required for the user prompt/turn shell evidence visible in the screenshots, and the test intentionally avoids real credentials/network.

## Pass/fail matrix

Machine-readable matrix: `pass-fail-matrix.json`. Summary:

| Surface | Result |
|---|---|
| exact binary freshness/hash | PASS |
| runtime lock serialization | PASS |
| initial default workspace/session open | PASS |
| persisted session id across quit/relaunch | PASS |
| workspace/session auto-selection on relaunch | PASS |
| visible transcript hydration | FAIL — WRA-D1 |
| catalog-aware hero/settling hydration phase | FAIL — WRA-D2 |
| startup navigation cancellation | FAIL — WRA-D3 |
| subagent address restoration | FAIL — WRA-D4 |
| no implicit creation with existing history | FAIL — WRA-D5 |
| transient restore retry | FAIL — WRA-D6 |
| blank workspace affinity | FAIL — WRA-D7 |
| declined blank projection refresh | FAIL — WRA-D8 |
| default workspace failure semantics | FAIL — WRA-D9 |

## Defects

### WRA-D1-visible-history-blank-after-relaunch (critical, new)

**Persisted nonblank session auto-selects but its transcript never visibly hydrates**

- Oracle: `packages/client/ui-conversation/src/client/skeleton/ConversationContent.tsx:203-218 renders the session Views/transcript plus docked composer inside one scroll body for a non-hero active session; ConversationMainPanel.tsx:32-35 resolves nonblank/loaded sessions away from hero.`
- Candidate/evidence: Runtime evidence at exact commit; screenshots 02/03/04/05 are byte-identical sha256 d9c0ad3c9c04c5aec36bd6337fed6c1ccf47cc05752de1531360f701ba7973ec.
- Evidence: Round 1 submitted the deterministic prompt and the UI reached a nonblank state: sidebar row Untitled selected, bottom status reads “1 turns 1 steps”, and composer docked. The transcript viewport is nevertheless empty. After quitting and relaunching, the identical sessionId session-85e84d51-f772-4737-8698-725adcb58251 is persisted/restored; backend ready at 2026-11-29T05:32:33.643856Z; screenshots at +0.32s, +1.74s, and +7.10s are pixel-identical and still show an empty transcript with “1 turns 1 steps”.
- Reproduction:
  1. Use isolated HOME and the exact manifest dsh-gpui binary.
  1. Round 1: let default workspace/session open, type `fleet44 relaunch hydration probe alpha`, press Enter, wait about six seconds.
  1. Quit cleanly; verify dsh.sessions.current contains the same sessionId and a non-empty session.v4.jsonl.zstd exists.
  1. Relaunch with the same HOME. Do not click anything.
  1. Observed: workspace/session is selected automatically, but no user prompt or transcript row becomes visible even after seven seconds.

### WRA-D2-nonblank-restored-session-forced-blank-hero (high, new)

**Workspace hint forces restored nonblank sessions to catalog-blank, causing hero instead of settling during replay**

- Oracle: `packages/client/ui-conversation/src/client/skeleton/ConversationMainPanel.tsx:21-35 uses the real catalog summaryBlank; loading nonblank sessions are settling, and only summaryBlank===true/open blank sessions are hero.`
- Candidate/evidence: rust/apps/dsh-gpui/src/main.rs:2135-2143 sets active_session_blank=Some(true) whenever workspace_hint.is_some(); lines 1055-1063 then choose Hero because selected_session_blank==Some(true). active_session_blank is assigned nowhere else.
- Evidence: Saved workspace sessions are passed through hint_for_workspace_session at main.rs:21192-21198, so even a nonblank restored session carries a hint. This mechanically diverges from the oracle and can flash the centered hero during startup replay.
- Reproduction:
  1. Persist a nonblank session owned by a workspace.
  1. Relaunch.
  1. During binding/history replay the candidate treats it as blank purely because workspace_hint exists, so the shell phase is Hero instead of Settling.

### WRA-D3-startup-restoration-not-navigation-cancelable (high, new)

**Startup restoration is not superseded/cancelled by later user navigation**

- Oracle: `packages/client/ui-workspace/src/client/navigation.ts:487-503 creates an AbortSignal from layout.beginNavigation(), stores restorationNavigation, and only replaceMain if not aborted; oracle tests workspaces-service.client.spec.ts:1371-1392 require this behavior.`
- Candidate/evidence: rust/apps/dsh-gpui/src/main.rs:21185-21247 performs restore/connect/create with no navigation token/generation check; lines 21331-21340 unconditionally install whichever startup result arrives.
- Evidence: No beginNavigation/AbortSignal equivalent exists in the candidate startup path; stale startup work can overwrite a user-selected workspace/session/panel.
- Reproduction:
  1. Launch with a slow persisted workspace restore.
  1. Before it completes, click another session/workspace or open another main panel.
  1. The late startup completion still calls install_session_runtime for its stale target.

### WRA-D4-subagent-address-restoration-missing (high, new)

**Persisted subagentAddress is ignored at startup**

- Oracle: `navigation.ts:475-479 restores saved.subagentAddress before consulting the parent session catalog; oracle test workspaces-service.client.spec.ts:1534-1548 expects direct retain of the address without a parent catalog.`
- Candidate/evidence: rust/apps/dsh-gpui/src/main.rs:2642-2643 startup_saved_selection immediately reads saved.session_id and has no subagent_address branch.
- Evidence: A persisted subagent-only selection falls through as if no selection exists and can initialize/connect/create an unrelated session instead of restoring the subagent.
- Reproduction:
  1. Persist dsh.sessions.current with subagentAddress only or with subagentAddress plus no catalog parent.
  1. Relaunch.
  1. Candidate never uses subagentAddress in startup_saved_selection.

### WRA-D5-unrequested-session-create-with-existing-history (high, new)

**Startup creates a new ungrouped session when session history exists but no workspace target**

- Oracle: `navigation.ts:494-500 initializes a default workspace only when workspaces/items and sessions.ids are both empty and connects only when target!==undefined; oracle test workspaces-service.client.spec.ts:359-364 expects no create when startup Session list already contains history.`
- Candidate/evidence: main.rs:21232-21245 creates a new workspace_id=None session whenever recent_workspace_id returns None.
- Evidence: Existing ungrouped history therefore causes an extra new session and selection replacement instead of requiring explicit user selection.
- Reproduction:
  1. Have at least one existing ungrouped session but no valid saved current summary/workspace target.
  1. Relaunch.
  1. Candidate calls sessions.create with workspace_id None; oracle creates nothing.

### WRA-D6-restore-failure-has-no-retry-loop (medium, new)

**Initial restoration failure is terminal rather than retried on later ready projections**

- Oracle: `navigation.ts:440-461 resets initial to waiting after restoreSelection failure, so the next workspace/session projection notification retries.`
- Candidate/evidence: main.rs:21342-21346 merely writes runtime.error and the startup select loop ends; no subscription-driven retry exists.
- Evidence: A transient Host/catalog failure leaves startup without the oracle recovery path.
- Reproduction:
  1. Make workspace/session projection ready but fail initial retain/connect/create once.
  1. Relaunch.
  1. Oracle retries after subsequent projection notifications; candidate stays in runtime.error.

### WRA-D7-ineligible-blank-loses-workspace-affinity (medium, new)

**Ineligible saved blank restoration targets the global recent workspace instead of the blank’s own workspace**

- Oracle: `navigation.ts:480-494 derives `workspace` as the workspace whose sessionIds includes the saved summary and uses `workspace?.workspaceId ?? recentWorkspace(...)`; test workspaces-service.client.spec.ts:1142-1155 expects creation in that owning workspace.`
- Candidate/evidence: main.rs:21222-21231 uses only recent_workspace_id after restore/reuse failure or ineligibility.
- Evidence: The replacement blank can be created in an unrelated recent workspace.
- Reproduction:
  1. Persist a blank in workspace A, make it ineligible (cwd mismatch/archive), and make workspace B globally more recent.
  1. Relaunch.
  1. Oracle connects/creates in A; candidate chooses B.

### WRA-D8-declined-blank-projection-refresh-missing (medium, new)

**Host-declined named blanks are not projection-refreshed**

- Oracle: `navigation.ts:261-279 reloads projections when create returns a different Session id than the requested named blank; test workspaces-service.client.spec.ts:1208-1218 covers it.`
- Candidate/evidence: main.rs:21204-21211 delegates to restore_workspace_blank_session but no caller-side declined-id projection refresh exists there; correct logic exists only in unused ui-core navigation.rs:277-288.
- Evidence: A stale cached blank can continue to hide Host refusal/nonblank log metadata in the session tree and startup decisions.
- Reproduction:
  1. Request reuse of a named blank that the Host declines by returning another id.
  1. Observe whether projections for the named id are reloaded. Candidate does not implement the oracle cleanup read in the dsh-gpui startup path.

### WRA-D9-default-workspace-failure-not-oracle-notification (low, new)

**Default workspace initialization failure becomes terminal runtime.error, not oracle defaultWorkspaceFailed notification semantics**

- Oracle: `navigation.ts:506-512 catches initializeDefault failure and notifies {kind:"defaultWorkspaceFailed"} while allowing startup recovery semantics.`
- Candidate/evidence: main.rs:21215-21220 converts failure to Err and main.rs:21342-21346 sets runtime.error.
- Evidence: The user-facing failure mode and recovery path diverge from oracle behavior.
- Reproduction:
  1. Force workspaces.initialize_default to fail on a completely empty install.
  1. Relaunch.
  1. Candidate reports startup runtime error; oracle emits defaultWorkspaceFailed and returns undefined without replacing selection.

## Exact source excerpts

Small line-numbered excerpts are in `excerpts/`:

- `rust-main-startup-selection.txt`
- `rust-conversation-hydration.txt`
- `rust-ui-core-unused-navigation-planner.txt`
- `oracle-navigation-startup-selection.txt`
- `oracle-conversation-main-panel.txt`
- `oracle-startup-tests.txt`

A mechanically correct planner already exists in exact candidate `rust/crates/client/ui-core/src/workspace/navigation.rs:277-288` and `326-369` (declined blank refresh, subagent restore, workspace affinity, no-create semantics), but exact-candidate `rust/apps/dsh-gpui/src/main.rs` does not use it; grep found no `RestorationPlan`/`UiWorkspaceNavigator` consumer outside that planner module.

## Fleet40 overlap classification

I searched `fleet40-b94d86436/fleet40-defect-register.md` and the fleet40 artifact directory for direct workspace relaunch/autoselect/hydration findings. There was no direct lane or matching defect to confirm as fixed/residual. Fleet40 artifacts were therefore used only as potentially stale harness context; all nine findings here are classified **new at exact candidate** rather than copied conclusions.

## Files

- `result.json` — machine-readable lane result
- `pass-fail-matrix.json` — matrix and defect details/reproduction
- `runtime-summary.json` — runtime timestamps, hashes, persisted ids, state summaries
- `logs/runtime-actions.jsonl` — ordered action log with exact UTC timestamps
- `logs/binary-verification.txt`, `logs/build-manifest-copy.json`
- `screenshots/01..05` — runtime visual evidence
- `logs/dsh-gpui-round*.stderr.log` — process output
- `commands.txt` — exact command/operation record
- `relaunch_runtime.py`, `macgui.py`, `find-window.swift` — small runtime harness scripts

No product source was edited. No commits/pushes/PRs. No cargo builds, dependency installs, broad test suites, branch switches, or extra worktrees. No binaries, node_modules, target dirs, extraction trees, or isolated runtime payload caches were copied into artifacts. The temporary runtime root was removed by the driver and the lock was released.
