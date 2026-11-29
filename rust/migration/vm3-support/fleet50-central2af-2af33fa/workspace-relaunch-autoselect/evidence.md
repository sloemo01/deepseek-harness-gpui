# workspace-relaunch-autoselect validation evidence

Lane: `workspace-relaunch-autoselect`  
Exact candidate commit: `2af33fae601a4cfcadca2582fa313f4737286564`  
TypeScript oracle checkout used for line references: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Artifact finalized: 2026-11-29T09:02:28.309085Z  
Result: **FAIL** — 11 exact lane-scope defects/parity gaps.

## Runtime evidence summary

- manifest: `/Users/devin/dsh-fleet50-runtime/build-manifest.json` (copied to `logs/build-manifest-copy.json`)
- binary: `/Users/devin/dsh-fleet50-runtime/dsh-gpui`
- binary built at: `2026-11-29T08:54:13.563823+00:00`
- sha256: `80f54590a62bf7b1de56a4bc7c7ec55eb0a0d49597e6c73cc76faaa569e3f08f`; size `59251584`; manifest mtime match `True`
- verification time: see `logs/binary-verification.txt`; round1 launch `2026-11-29T09:00:30.818563Z`, backend ready `2026-11-29T09:00:31.226759Z`; round2 launch `2026-11-29T09:00:40.744642Z`, backend ready `2026-11-29T09:00:40.952219Z`
- lock: `/tmp/dsh50-runtime-lock`, serialized through mkdir; exact owner/wait/acquire/release events are in `logs/runtime-actions.jsonl`
- runtime state removed: `True`

Round 1 used isolated lane-owned HOME/profile state and the deterministic prompt `fleet50 relaunch hydration probe alpha`. Durable-log summary `logs/round1-after-quit-session-catalog.json` shows prompt presence `True`. Natural round-1 `client-local-storage.json` existence was `False`. Because the candidate did not naturally write `dsh.sessions.current`, the driver then seeded the exact oracle-compatible key for the round-1 session (`session-2407bf20-58d3-4887-bc78-d2a24a25ef2a`) before round 2. This isolates the read/restore half rather than crediting the seed as a candidate write.

Round 2 session ids: round1 `['session-2407bf20-58d3-4887-bc78-d2a24a25ef2a']`; round2 `['session-2407bf20-58d3-4887-bc78-d2a24a25ef2a', 'session-7ba72b65-49ca-4d7c-be28-02b6f1122cee']`; new ids created in round2 `['session-7ba72b65-49ca-4d7c-be28-02b6f1122cee']`. A new round-2 id despite the seeded nonblank selection proves the startup path ignored the persisted selection and manufactured/reused workspace startup state instead of restoring the prior transcript. Screenshots:

- `screenshots/01-round1-ready.png` captured 2026-11-29T09:00:32.426378Z sha256 `310fe736d601878641573c8a03f4c749d4ebfda28c753e757499df2dc166f701` bytes 73373
- `screenshots/02a-round1-after-type.png` captured 2026-11-29T09:00:33.904876Z sha256 `0b7db06bc4e152da21a4d80b75b22f79318e5f4fee45e28f99d7486f29669760` bytes 72746
- `screenshots/02-round1-after-submit.png` captured 2026-11-29T09:00:40.241578Z sha256 `1b6f1e1cb31a3dc910a58094e7490824c1d187af656bb4aa958ade776c891ec2` bytes 70758
- `screenshots/03-round2-at-backend-ready.png` captured 2026-11-29T09:00:41.224897Z sha256 `f16df79e71f0cf3cee7a15e238dc5abb8269d520df414938f186812a380c7a66` bytes 63564
- `screenshots/04-round2-hydrated-early.png` captured 2026-11-29T09:00:42.476554Z sha256 `f16df79e71f0cf3cee7a15e238dc5abb8269d520df414938f186812a380c7a66` bytes 63564
- `screenshots/05-round2-hydrated-settled.png` captured 2026-11-29T09:00:47.725265Z sha256 `f16df79e71f0cf3cee7a15e238dc5abb8269d520df414938f186812a380c7a66` bytes 63564
- `screenshots/06-round2-manual-first-row.png` captured 2026-11-29T09:00:50.616317Z sha256 `f16df79e71f0cf3cee7a15e238dc5abb8269d520df414938f186812a380c7a66` bytes 63564
- `screenshots/07-round2-manual-second-row-early.png` captured 2026-11-29T09:00:52.802856Z sha256 `3b2cb72a6c59a0993943180e307c79f0dbf866a547d532511efbbf1cbdc880fe` bytes 73761
- `screenshots/08-round2-manual-second-row-settled.png` captured 2026-11-29T09:00:56.567545Z sha256 `3b2cb72a6c59a0993943180e307c79f0dbf866a547d532511efbbf1cbdc880fe` bytes 73761

Manual observation: Round-2 no-click frames 03/04/05 are byte-identical and show a selected new blank composer with two Untitled workspace rows; the durable round-1 prompt is not visible. Manual row-click controls 06/07/08 are geometrically invalid/inconclusive because the computed click coordinates were below the sidebar session rows; they are retained only as controls, not as hydration evidence.

## Pass/fail matrix

Machine-readable matrix: `pass-fail-matrix.json`.

| Surface | Result |
|---|---|
| exact binary freshness/hash/mtime | PASS |
| runtime lock serialization | PASS |
| initial default workspace/session open | PASS |
| round1 prompt becomes durable nonblank session | PASS |
| natural persisted selection write across quit | FAIL |
| seeded oracle-compatible workspace/session auto-selection on relaunch | FAIL |
| visible transcript hydration after relaunch | FAIL |
| WRA-D10-persisted-selection-restart-restoration-removed | FAIL |
| WRA-D1-visible-history-blank-after-relaunch | FAIL |
| WRA-D2-nonblank-restored-session-forced-blank-hero | FAIL |
| WRA-D3-startup-restoration-not-navigation-cancelable | FAIL |
| WRA-D4-subagent-address-restoration-missing | FAIL |
| WRA-D5-unrequested-session-create-with-existing-history | FAIL |
| WRA-D6-restore-failure-has-no-retry-loop | FAIL |
| WRA-D7-ineligible-blank-loses-workspace-affinity | FAIL |
| WRA-D8-declined-blank-projection-refresh-missing | FAIL |
| WRA-D9-default-workspace-failure-not-oracle-notification | FAIL |
| WRA-D11-startup-fixed-grace-period-proceeds-before-catalog-ready | FAIL |

## Defects

### WRA-D10-persisted-selection-restart-restoration-removed (critical, new/changed at direct central 2af33fae relative to fleet45/fleet47 runtime behavior (not a linear descendant regression: later validation fixes are absent from this divergent direct-central lineage))

**The native startup path neither reads nor writes dsh.sessions.current and never attempts persisted selection restoration**

- Oracle: packages/client/ui-workspace/src/client/navigation.ts:175-177 persists MainSelection under dsh.sessions.current; navigation.ts:474-503 restores subagent/session/blank selections at startup; navigation.ts:533-555 writes the selection whenever main changes.
- Candidate/evidence: rust/apps/dsh-gpui/src/main.rs:21163-21221 waits for catalogs then unconditionally chooses recent_workspace_id/connect_workspace_session or creates an ungrouped session; no saved-selection read exists. exact-candidate grep for dsh.sessions.current/restoreSelection/restorationNavigation in main.rs exits 1. ui-core has a planner at rust/crates/client/ui-core/src/workspace/navigation.rs:327-369 but exact-candidate grep shows UiWorkspaceNavigator/RestorationPlan only inside that module/tests, not integrated into dsh-gpui.
- Evidence: Static exact-candidate/oracle comparison; runtime evidence is appended after serialized GUI measurement.
- Reproduction:
  1. Round 1: open the app in an isolated profile, submit a unique prompt in the default workspace session, quit cleanly.
  1. Round 2: relaunch the same profile and do not click.
  1. Oracle expectation: restore the persisted nonblank session with preserve semantics.
  1. Candidate: startup ignores the persisted selection and connects/creates a workspace blank instead.

### WRA-D1-visible-history-blank-after-relaunch (critical, changed at central 2af33fae (no longer the fleet45 hydration-only failure; auto-selection itself is now missing))

**Prior nonblank transcript is absent after relaunch**

- Oracle: packages/client/ui-conversation/src/client/skeleton/ConversationMainPanel.tsx:21-35 derives settling/hero/active from real catalog blankness; ConversationContent.tsx:203-218 renders Views plus composer in the scroll body for an active session.
- Candidate/evidence: The exact startup path never restores the persisted nonblank session in the first place (main.rs:21163-21221), so the relaunch frame is a new/reused blank rather than a transcript that can hydrate.
- Evidence: Fleet45 showed structural auto-selection with blank hydration. At 2af33fae the failure mode mechanically changes: no prior session is selected. Runtime screenshots/session-id comparison determine the exact visible result.
- Reproduction:
  1. Create a nonblank session and quit.
  1. Relaunch with the same profile without clicking.
  1. Observe that the previous transcript is not visible; inspect whether the session id is restored or a new blank is installed.

### WRA-D2-nonblank-restored-session-forced-blank-hero (high, changed/latent at central 2af33fae (same wrong mechanism remains, but startup no longer reaches saved nonblank restoration))

**Workspace hint still forces a session with a hint to catalog-blank during binding**

- Oracle: ConversationMainPanel.tsx:21-35 uses real catalog summaryBlank; a loading nonblank session is settling, not hero.
- Candidate/evidence: rust/apps/dsh-gpui/src/main.rs:1835-1843 sets active_session_blank=Some(true) whenever workspace_hint.is_some(); main.rs:1083-1088 turns selected_session_blank==Some(true) into Hero rather than Settling.
- Evidence: Exact source mechanism persists. Because 2af33fae startup no longer restores nonblank sessions, the original user-visible path is latent rather than independently reproducible in this lane.
- Reproduction:
  1. If a nonblank workspace-backed session is ever installed with a WorkspaceSessionHint, relaunch/replay begins with selected_session_blank=true.
  1. The shell chooses Hero during the binding/replay window instead of Settling.

### WRA-D3-startup-restoration-not-navigation-cancelable (high, residual from fleet45 at exact candidate)

**Startup connection/creation is not superseded or cancelled by later user navigation**

- Oracle: navigation.ts:487-503 combines layout.beginNavigation() with the service lifetime and only replaceMain when not aborted; tests/workspaces-service.client.spec.ts:1371-1392 covers workspace/panel supersession.
- Candidate/evidence: main.rs:21125-21224 performs startup connect/create without a navigation token/generation check; main.rs:21294-21303 unconditionally installs whichever startup result arrives.
- Evidence: No beginNavigation/AbortSignal or startup generation equivalent exists in the dsh-gpui path.
- Reproduction:
  1. Launch with a slow workspace/session startup connect.
  1. Before it completes, select another session/workspace or panel.
  1. The late startup completion still installs its stale target.

### WRA-D4-subagent-address-restoration-missing (high, changed/subsumed at central 2af33fae (still absent, now because all persisted selection restoration is absent))

**Persisted subagentAddress is ignored at startup**

- Oracle: navigation.ts:475-479 restores saved.subagentAddress before consulting the parent catalog; tests/workspaces-service.client.spec.ts:1534-1548 expects direct retain without a parent catalog.
- Candidate/evidence: main.rs contains no startup restoration branch for subagent_address; grep hits only recent-view helper plumbing at main.rs:1784 and API lookup at 3046-3049. The correct branch exists only in unused ui-core navigation.rs:332-334.
- Evidence: A persisted subagent-only selection cannot be restored because the native app never reads the selection at all.
- Reproduction:
  1. Persist dsh.sessions.current with subagentAddress and no catalog parent.
  1. Relaunch.
  1. Candidate never consumes subagentAddress in startup.

### WRA-D5-unrequested-session-create-with-existing-history (high, residual from fleet45 at exact candidate)

**Startup creates a new ungrouped session when session history exists but no workspace target**

- Oracle: navigation.ts:494-500 initializes default only when workspaces/items and sessions.ids are both empty and connects only when target!==undefined; tests/workspaces-service.client.spec.ts:359-364 requires explicit selection with existing history.
- Candidate/evidence: main.rs:21186-21210 creates a workspace_id=None session whenever recent_workspace_id returns None.
- Evidence: Existing ungrouped history therefore causes an extra new session and selection replacement instead of requiring explicit user selection.
- Reproduction:
  1. Have at least one existing ungrouped session but no valid workspace target.
  1. Relaunch.
  1. Candidate calls sessions.create with workspace_id None; oracle creates nothing.

### WRA-D6-restore-failure-has-no-retry-loop (medium, residual from fleet45 at exact candidate)

**Initial startup failure is terminal rather than retried on later ready projections**

- Oracle: navigation.ts:440-461 resets initial to waiting after restoreSelection failure, so the next workspace/session projection notification retries.
- Candidate/evidence: main.rs:21305-21309 writes runtime.error once. Later invalidations only cx.notify at main.rs:21272-21293; they do not rerun startup connect/create.
- Evidence: A transient Host/catalog/creation failure leaves startup without the oracle recovery path.
- Reproduction:
  1. Make workspace/session projection ready but fail initial connect/create once.
  1. Relaunch.
  1. Oracle retries after subsequent projection notifications; candidate stays in runtime.error.

### WRA-D7-ineligible-blank-loses-workspace-affinity (medium, changed/subsumed at central 2af33fae (specific saved-blank path removed with all selection restoration))

**Ineligible saved blank restoration does not preserve the blank’s owning workspace**

- Oracle: navigation.ts:480-500 derives workspace as the workspace whose sessionIds includes the saved summary and uses workspace?.workspaceId ?? recentWorkspace; tests/workspaces-service.client.spec.ts:1142-1155 expects creation in that owning workspace.
- Candidate/evidence: dsh-gpui startup has no saved summary lookup or owning-workspace derivation at all; it directly chooses global recent_workspace_id at main.rs:21186-21195.
- Evidence: The old ineligible-blank fallback is no longer separately reachable, but the oracle-required affinity remains unimplemented.
- Reproduction:
  1. Persist a blank in workspace A, make it ineligible, and make workspace B globally more recent.
  1. Relaunch.
  1. Oracle connects/creates in A; candidate never considers A ownership.

### WRA-D8-declined-blank-projection-refresh-missing (medium, residual from fleet45 at exact candidate)

**Host-declined named blanks are not projection-refreshed in the integrated dsh-gpui path**

- Oracle: navigation.ts:261-279 reloads projections when create returns a different Session id than the requested named blank; tests/workspaces-service.client.spec.ts:1208-1218 covers it.
- Candidate/evidence: main.rs:2333-2346 passes session_id: blank.cloned() but never compares the returned id with the requested id or refreshes the requested id after a decline. Correct logic exists only in unused ui-core navigation.rs:277-288.
- Evidence: A stale cached blank can continue to hide Host refusal/nonblank log metadata in the session tree and startup decisions.
- Reproduction:
  1. Request reuse of a named blank that the Host declines by returning another id.
  1. Observe that projections for the named id are not reloaded in the dsh-gpui path.

### WRA-D9-default-workspace-failure-not-oracle-notification (low, residual from fleet45 at exact candidate)

**Default workspace initialization failure becomes terminal runtime.error, not oracle defaultWorkspaceFailed notification semantics**

- Oracle: navigation.ts:506-512 catches initializeDefault failure and notifies {kind:"defaultWorkspaceFailed"}; tests/workspaces-service.client.spec.ts:366-374 covers notification/no-create behavior.
- Candidate/evidence: main.rs:21179-21183 converts initialize_default failure to Err and main.rs:21305-21309 exposes it as runtime.error.
- Evidence: The user-facing failure mode and recovery path diverge from oracle behavior.
- Reproduction:
  1. Force workspaces.initialize_default to fail on a completely empty install.
  1. Relaunch.
  1. Candidate reports startup runtime error; oracle emits defaultWorkspaceFailed and returns undefined without replacing selection.

### WRA-D11-startup-fixed-grace-period-proceeds-before-catalog-ready (high, new/changed at direct central 2af33fae relative to fleet45 central028 behavior (not a linear descendant regression: readiness fixes are absent from this divergent direct-central lineage))

**Startup proceeds after a fixed 1.6 second grace period even when workspace/session catalogs are not ready**

- Oracle: packages/client/ui-workspace/src/client/navigation.ts:446-449 returns without acting unless both workspace.phase and sessions.phase are ready; subscriptions at navigation.ts:464-466 reconcile again when either projection changes.
- Candidate/evidence: rust/apps/dsh-gpui/src/main.rs:21163-21176 loops only 16 times with 100ms sleeps, breaks early if ready, but then falls through to main.rs:21177-21221 regardless of whether either catalog reached Ready. The invalidation-driven subscriptions are created only after startup creation at main.rs:21249-21293.
- Evidence: Exact source regression. The fleet45 central028 implementation explicitly used workspace/session invalidations with the comment that no fixed grace interval may substitute for readiness; central 2af33fae replaced that with a bounded sleep loop.
- Reproduction:
  1. Delay either workspace or session catalog readiness beyond 1.6 seconds after backend Ready.
  1. Relaunch with existing workspace/session state.
  1. Candidate makes startup decisions from unready/partial catalogs and can initialize/create the wrong session before the real registry arrives.


## Exact source excerpts

Small line-numbered excerpts are in `excerpts/`:

- `rust-startup-flow.txt` — exact 2af33fae startup fixed wait, workspace connect/create, unconditional install, terminal error
- `rust-install-session-runtime.txt` — exact shell phase/runtime binding/blank-hint behavior
- `rust-connect-workspace.txt` — reusable blank creation without declined-blank projection refresh
- `rust-ui-core-navigation-planner.txt` — correct but unintegrated ui-core navigation/planner surface
- `fleet45-old-startup-readiness-selection.txt` — fleet45-era readiness/selection implementation used only for regression comparison
- `oracle-navigation-startup-selection.txt`, `oracle-navigation-create-restore-blank.txt`, `oracle-conversation-main-panel.txt`, `oracle-conversation-content.txt`, `oracle-tests.txt`

Negative integration evidence is in `logs/selection-key-whole-product-grep.txt`, `logs/selection-integration-grep.txt`, and `logs/static-grep-evidence.json`: exact-candidate product source has no `dsh.sessions.current` implementation under `rust/apps`/`rust/crates`, and `UiWorkspaceNavigator`/`RestorationPlan` have no consumer outside their own ui-core module/tests.

## Fleet45 overlap classification

Fleet45/fleet47 evidence was treated as stale input and every row was rechecked at exact `2af33fae`. WRA-D3, WRA-D5, WRA-D6, WRA-D8, and WRA-D9 remain direct residual source divergences. WRA-D1 changed because auto-selection itself is now absent rather than structurally present with blank hydration. WRA-D2 is a latent/changed blank-hint divergence. WRA-D4 and WRA-D7 are subsumed by the removal of all persisted selection restoration but remain oracle-required behaviors. WRA-D10 and WRA-D11 are new/changed central-2af startup regressions: persisted selection restoration/persistence is absent, and catalog startup readiness now falls through after a fixed 1.6s grace period.

## Files

- `result.json`, `pass-fail-matrix.json`, `static-defects.json`, `runtime-summary.json`, `runtime-analysis.json`
- `logs/runtime-actions.jsonl`, `logs/binary-verification.txt`, `logs/build-manifest-copy.json`, grep evidence, process stdout/stderr, tiny state/session summaries
- `screenshots/` runtime visual evidence
- `commands.txt`, `watch_and_run.sh`, `relaunch_runtime.py`, `analyze_runtime.py`, `macgui.py`, `find-window.swift`

No product source was edited. No commits/pushes/PRs. No cargo builds, dependency installs, broad test suites, branch switches, or extra worktrees. No binaries, node_modules, target dirs, extraction trees, or isolated runtime payload caches were copied into artifacts. Temporary runtime state was removed by the driver and the lock was released.
