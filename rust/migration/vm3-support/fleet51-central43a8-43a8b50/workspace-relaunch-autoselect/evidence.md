# workspace-relaunch-autoselect validation evidence

Lane: `workspace-relaunch-autoselect`  
Exact candidate commit: `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0` (direct central `gpui-rust-rewrite` snapshot)  
TypeScript oracle checkout used for line references: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Artifact timestamp: 2026-11-29T09:35:19Z  
Result: **FAIL** — 7 counted defects. The former transcript-replay hydration behavior is materially improved when a session is manually reselected, but automatic relaunch restoration regressed: the candidate never persists/reads the main selection, creates a new blank on relaunch, and therefore cannot auto-hydrate the prior session.

## Runtime evidence summary

Manifest and binary freshness passed before any launch:

- manifest: `/Users/devin/dsh-fleet51-runtime/build-manifest.json` (`logs/build-manifest-copy.json`)
- candidate commit: `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0`
- binary: `/Users/devin/dsh-fleet51-runtime/dsh-gpui`
- binary built at: `2026-11-29T09:24:01.185045+00:00`
- binary mtime in manifest: `2026-11-29T09:24:01.073174+00:00`
- sha256 verified before launch: `cf5f032354012adb096204fa55e91c0b5eb1c6f6888c5e52fa1d6a26abd49a67`
- size verified: `59335840`
- verification evidence: `logs/binary-verification.txt`, `binary-sha256-check.txt`, `binary-mtime-check.txt`, `runtime-summary.json`

GUI execution was serialized through `/tmp/dsh51-runtime-lock` without stealing another lane's lock:

- this lane waited while `memory-payload-node-attribution` owned the lock (`09:30:47.827772Z` through `09:31:37.831345Z` wait log entries)
- lock acquired by this lane: `2026-11-29T09:31:38.756689Z`, pid `24210`
- round 1 launched: `2026-11-29T09:31:38.761491Z`, backend ready `2026-11-29T09:31:39.166107Z`
- round 2 launched: `2026-11-29T09:31:49.051616Z`, backend ready `2026-11-29T09:31:49.247402Z`
- lock released: `2026-11-29T09:32:00.320781Z`
- isolated runtime state removed: `true` (`/tmp/dsh51-workspace-relaunch-autoselect-runtime` absent after teardown)

Round 1 typed and submitted `fleet51 relaunch hydration probe alpha`. The durable original session was:

- `session-bcf928c5-188e-4085-8a85-56c6a24f1cbe`
- compressed log size `1363` bytes
- decoded log contains the exact prompt
- event types include `turn/start`, `user/message`, `session/title`, `assistant/attempt`, `step/end`, and `turn/end`
- evidence: `logs/round1-after-quit-session-log-summary.json`

No selection record existed after clean quit: `round1_selection_before_quit` is `{ "exists": false }`, and no `client-local-storage.json` was copied because the file did not exist.

Round 2 launched with no input. It did **not** restore `session-bcf928c5`. Instead it created:

- `session-12d2e686-8799-41b6-babc-7bc276552bf7`
- compressed log size `181` bytes
- one decoded `session` event only
- does not contain the prompt
- evidence: `logs/round2-before-quit-session-log-summary.json`, `runtime-summary.json`

Round 2 automatic frames `screenshots/04`, `05`, and `06` are byte-identical sha256 `051bf86b978813ea1ccdeb9b21746d18ff74ec61fc1161a99172c0066acb167c`, captured at +0.277s, +1.520s, and +6.767s after backend ready. They show the top newly created session row selected and an empty transcript viewport. Because both rows have the same truncated title, the file/event evidence above is the discriminating proof that the selected startup row is a new blank rather than restored history.

A supplemental manual probe then clicked the older/original row at `2026-11-29T09:31:56.398594Z`, after all no-input evidence was captured. `screenshots/07-round2-after-manual-original-click.png` at `09:31:59.653366Z` shows the original user prompt, the `Failed` row, and footer `1 turns 1 steps`. This is positive evidence that direct reselection transcript hydration now works; the remaining lane failure is automatic persisted-session restoration/selection, not transcript assembly alone.

## Pass/fail matrix

Machine-readable matrix: `pass-fail-matrix.json`. Summary:

| Surface | Result |
|---|---|
| exact binary freshness/hash | PASS |
| runtime lock serialization | PASS |
| round1 prompt becomes durable nonblank session | PASS |
| selection persistence across quit | FAIL — WRA-D10 new |
| persisted workspace/session auto-selection | FAIL — WRA-D10 new |
| automatic visible transcript hydration after relaunch | FAIL — caused by WRA-D10; former WRA-D1 changed/subsumed |
| direct manual reselection transcript hydration | PASS |
| startup navigation cancellation | FAIL — WRA-D3 residual |
| subagent address restoration | FAIL — WRA-D4 residual |
| no implicit creation with existing history | FAIL — WRA-D5 residual |
| transient startup restore retry | FAIL — WRA-D6 residual |
| declined blank projection refresh | FAIL — WRA-D8 residual |
| default workspace failure semantics | FAIL — WRA-D9 residual |

## Defect findings

Seven findings are counted as independent current defects. WRA-D1 is documented inline as a changed overlap rather than an independent current defect.

### WRA-D10-persisted-selection-store-missing (critical, new)

**Main session/subagent selection is never persisted or restored on relaunch**

- Oracle: `packages/client/ui-workspace/src/client/navigation.ts:175-177` creates the selection store with `persist: { name: 'dsh.sessions.current' }`; `navigation.ts:474-485` reads it at startup; `navigation.ts:551-554` writes `sessionId`/`subagentAddress` whenever main selection changes.
- Candidate: exact-candidate `git grep` finds no production `rust/apps`/`rust/crates` use of `dsh.sessions.current` or `client-local-storage` (`logs/static-grep-evidence.txt`). Startup instead derives only `recent_workspace_id` and calls connect/create at `rust/apps/dsh-gpui/src/main.rs:21394-21427`, then unconditionally installs that result at `main.rs:21512-21519`.
- The nominally correct policy module starts with `MainSelection::default()` at `rust/crates/client/ui-core/src/workspace/navigation.rs:173-180`; it has no durable load path and is not consumed by the GPUI production startup path.
- Runtime: selection file absent after round 1 and round 2. Round 2 created `session-12d2e686` instead of restoring `session-bcf928c5`.
- Reproduction:
  1. Launch the exact binary with isolated HOME.
  2. Submit a prompt in the default workspace and quit cleanly.
  3. Observe that no instance/client-local-storage selection record exists.
  4. Relaunch with the same HOME.
  5. Observed: a new blank is created/selected rather than the previous nonblank session.

### WRA-D1-visible-history-blank-after-relaunch (critical overlap, changed/subsumed, not counted)

**Automatic relaunch still leaves the visible transcript empty, now because the original session is not restored**

- Oracle: `packages/client/ui-conversation/src/client/skeleton/ConversationMainPanel.tsx:21-35` distinguishes catalog-proven blank hero, loading nonblank settling, and active sessions; `ConversationContent.tsx:203-218` renders `Views` plus the composer in the scroll body.
- Candidate/runtime: round 2 no-input screenshots 04/05/06 are byte-identical and transcript-empty. Unlike fleet45/fleet47, the selected session is the newly created blank (`session-12d2e686`, one `session` event), not the original nonblank session.
- Positive changed evidence: manual selection of the original row hydrates the prompt and footer in `screenshots/07` within 3.255 seconds. This part of the former WRA-D1 hydration mechanism is fixed or substantially remediated.
- Reproduction:
  1. Create a nonblank workspace session and quit.
  2. Relaunch without input.
  3. Observed: automatic selection is a new blank and the prior transcript is not visible.
  4. Click the older row manually.
  5. Observed: original transcript hydrates, isolating the defect to automatic restoration/selection.

### WRA-D3-startup-restoration-not-navigation-cancelable (high, residual)

**Startup session creation/restoration is not superseded by later user navigation**

- Oracle: `navigation.ts:487-503` creates an AbortSignal from `layout.beginNavigation()`, stores `restorationNavigation`, and replaces main only when not aborted. Tests `workspaces-service.client.spec.ts:1371-1392` and `378-392` require supersession behavior.
- Candidate: `main.rs:21342-21443` starts one async startup connect/create with no navigation token/generation check; `main.rs:21511-21519` unconditionally installs the result.
- Reproduction: make startup connect/create slow, select another session/workspace/panel before completion, then let startup finish. Code inspection shows the stale startup result overwrites the user's navigation.

### WRA-D4-subagent-address-restoration-missing (high, residual)

**Persisted subagentAddress is ignored at startup**

- Oracle: `navigation.ts:475-479` restores `saved.subagentAddress` before consulting the parent catalog; test `workspaces-service.client.spec.ts:1534-1549` expects direct retain without a parent catalog.
- Candidate: production `install_session_runtime` always retains `SessionTarget::Session` at `main.rs:1880-1885`; startup has no subagent branch at `main.rs:21394-21427`. Exact-candidate production grep finds no `subagentAddress` restoration path (`logs/static-grep-evidence.txt`). The correct planner arm exists only in unused `rust/crates/client/ui-core/src/workspace/navigation.rs:331-334`.
- Reproduction: persist an oracle-format selection containing `subagentAddress`, relaunch, and observe that the address is never read or retained.

### WRA-D5-unrequested-session-create-with-existing-history (high, residual)

**Startup creates a new unrequested replacement session even though history exists**

- Oracle: `navigation.ts:494-503` initializes a default workspace only when both workspaces/items and sessions.ids are empty and connects only when a target exists; test `workspaces-service.client.spec.ts:359-364` requires explicit selection when startup Session history exists.
- Candidate: `main.rs:21394-21427` always connects a recent workspace when one exists or creates an ungrouped session when no target exists; it does not use existing history as a reason to require explicit selection.
- Runtime: round 2 added blank `session-12d2e686` (181 bytes, no prompt) beside existing nonblank `session-bcf928c5` (1363 bytes, prompt present).
- Reproduction: have existing history but no valid selected target — now every relaunch because selection is not persisted — then relaunch. Observed: a new blank is created/selected.

### WRA-D6-restore-failure-has-no-retry-loop (medium, residual)

**Startup restoration/connect failure is terminal rather than retried on later catalog projections**

- Oracle: `navigation.ts:440-461` resets initial restoration to waiting after failure, so a later workspace/session projection retries. Tests `workspaces-service.client.spec.ts:1423-1440` and `1570-1591` cover retry.
- Candidate: `main.rs:21342-21443` sets `connecting` once; failure reaches `main.rs:21522-21525` and only writes `runtime.error`. Workspace/session invalidation listeners are installed only in the successful branch (`main.rs:21466-21510`) and repaint rather than rerunning restoration.
- Reproduction: fail initial connect/create after projections are ready, publish a later projection, and observe no retry.

### WRA-D8-declined-blank-projection-refresh-missing (medium, residual)

**Host-declined named blanks are not projection-refreshed in the production GPUI path**

- Oracle: `navigation.ts:261-279` compares the created id with the requested named blank and reloads projections when the Host declines; test `workspaces-service.client.spec.ts:1208-1218` covers it.
- Candidate: production `connect_workspace_session` passes `session_id: blank.cloned()` at `main.rs:2412-2418` and returns the created id at `main.rs:2421-2425` without comparison or refresh. Correct logic exists in unused `rust/crates/client/ui-core/src/workspace/navigation.rs:277-288`; exact-candidate grep shows no production `UiWorkspaceNavigator`/`RestorationPlan` consumer.
- Reproduction: make the Host return a different id for a named blank; production never refreshes the stale blank's projections.

### WRA-D9-default-workspace-failure-not-oracle-notification (low, residual)

**Default workspace initialization failure becomes terminal runtime.error, not oracle notification semantics**

- Oracle: `navigation.ts:506-512` catches `initializeDefault` failure and notifies `{kind:"defaultWorkspaceFailed"}` while returning undefined; test `workspaces-service.client.spec.ts:366-375` covers it.
- Candidate: `main.rs:21396-21400` converts failure to `Err`; `main.rs:21522-21525` writes terminal `runtime.error`.
- Reproduction: force `initialize_default` failure on an empty install and relaunch; candidate reports startup error rather than oracle notification/recovery behavior.

## Fleet45/fleet47 overlap classification

Older fleet45/fleet46/fleet47/fleet48 evidence was treated as stale input only and rechecked against exact commit `43a8b500`.

- **New:** WRA-D10 selection persistence missing. Earlier candidates had a visible `dsh.sessions.current` record; exact candidate production source has no persisted-selection implementation at all.
- **Changed:** WRA-D1. Automatic relaunch is still transcript-empty, but the mechanism changed: the original session is not selected. Manual reselection now visibly hydrates, so transcript assembly/replay itself is no longer the primary failure.
- **Changed/subsumed, not counted:** WRA-D2. The suspicious `active_session_blank=Some(true)` assignment remains at `main.rs:1914-1922`, but the fleet45 nonblank-restored-with-workspace-hint startup path no longer exists because no persisted nonblank session is restored. Direct reselection hydration works. This is subsumed by WRA-D10 rather than counted as an independent current startup defect.
- **Changed/subsumed, not counted:** WRA-D7. There is no production saved-blank restoration branch, so the prior wrong-owner fallback cannot be reproduced. Correct affinity logic exists only in the unused planner (`ui-core/navigation.rs:351-369`); the missing restoration itself is WRA-D10.
- **Residual:** WRA-D3, WRA-D4, WRA-D5, WRA-D6, WRA-D8, WRA-D9.
- **Fixed subbehavior:** direct visible hydration after manual selection of a nonblank session, proven by `screenshots/07-round2-after-manual-original-click.png`.

## Exact source excerpts

Small line-numbered excerpts are in `excerpts/`:

- `rust-main-startup-restore.txt`
- `rust-conversation-shell-phase.txt`
- `rust-ui-core-unused-navigation-planner.txt`
- `oracle-navigation.txt`
- `oracle-conversation-main-panel.txt`
- `oracle-conversation-content.txt`
- `oracle-workspaces-service-tests.txt`

## Files

- `result.json` — machine-readable lane result
- `pass-fail-matrix.json` — pass/fail matrix plus defect details/reproduction
- `static-defects.json` — static exact-source defect evidence
- `runtime-summary.json` — runtime timestamps, hashes, state summaries, session ids
- `runtime-analysis.json` — focused interpretation of auto/manual visual evidence
- `logs/runtime-actions.jsonl` — ordered action log with exact UTC timestamps
- `logs/binary-verification.txt`, `logs/build-manifest-copy.json`, `logs/static-grep-evidence.txt`
- `logs/round*-session-log-summary.json` — tiny non-payload decoded-log summaries
- `logs/dsh-gpui-round*.stderr.log` — process output
- `screenshots/01..07` — runtime visual evidence
- `commands.txt` — command/operation record
- `relaunch_runtime.py`, `macgui.py`, `find-window.swift` — small runtime harness scripts

No product source was edited. No commits/pushes/PRs. No cargo builds, dependency installs, broad test suites, branch switches, or extra worktrees. No binaries, node_modules, target dirs, extraction trees, or isolated runtime payload caches were copied into artifacts. The temporary runtime root was removed by the driver and the runtime lock was released.
