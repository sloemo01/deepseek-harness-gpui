# fleet52 workspace-relaunch-autoselect evidence

Lane: `workspace-relaunch-autoselect`  
Exact central candidate: `c9ff5b7565c004d124b2c523119c712b01256938`  
TypeScript oracle checkout: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Verdict: **fail**. Persisted workspace/session auto-selection is not implemented in the shipped GPUI startup path, and visible transcript hydration is still broken even when the correct nonblank sidebar row is selected manually.

## Runtime freshness and serialization

Runtime manifest: `/Users/devin/dsh-fleet52-runtime/build-manifest.json`

- manifest `candidate_commit`: `c9ff5b7565c004d124b2c523119c712b01256938`
- manifest `built_at`: `2026-11-29T09:59:45.796335+00:00`
- `/Users/devin/dsh-fleet52-runtime/dsh`: sha256 `696a3b4f4feb43f4f23c468dbd2679fda328a9908a416c3d4ee13eeb6cc47f40`, size 58,411,904, exact manifest match
- `/Users/devin/dsh-fleet52-runtime/dsh-gpui`: sha256 `a4e46b5376732fe9624fa790c14389fb3770b159a9058bd7489ee1ba08215746`, size 59,335,840, exact manifest match

The runtime probe acquired `/tmp/dsh52-runtime-lock`, wrote its owner/pid there, killed its process trees, removed its temp root, and released the lock. The measured process trees were serialized; no stale binary was used.

Primary runtime artifact: `runtime-rpc-summary.json`  
Concise extracted event/state log: `logs/runtime-rpc-key-events.json`  
Driver source: `relaunch_runtime_rpc.py`

Runtime timestamps from the final completed RPC-seeded probe:

- seed Host ready: `http://127.0.0.1:56551`
- round1 launch: `2026-11-29T10:30:04.600267Z`
- round1 backend Ready: `2026-11-29T10:30:04.813146Z`
- round2 launch: `2026-11-29T10:30:11.966338Z`
- round2 backend Ready: `2026-11-29T10:30:12.174276Z`
- round2 screenshots: `10:30:12.463249Z`, `10:30:13.947832Z`, `10:30:21.234464Z`
- round2 manual-row screenshot: `10:30:29.798905Z`
- finished and runtime state removed: `2026-11-29T10:30:30.212599Z` / `true`

## Deterministic runtime reproduction

The clipboard-driven first probe was superseded because it did not create a nonblank session. The verdict uses the deterministic RPC-seeded probe instead.

`relaunch_runtime_rpc.py`:

1. starts the exact candidate `dsh desktop-host` in an isolated temp root;
2. creates a workspace through `workspace/create`;
3. creates one session through `session/create`;
4. renames it to `fleet52 relaunch probe row`;
5. submits the exact text `fleet52 relaunch hydration probe alpha` through `session/prompt`;
6. verifies the durable zstd session log before launching GPUI;
7. launches round1 without a selection file;
8. relaunches round2 after writing the exact oracle-shaped selection file.

Seeded target:

- workspace: `94e26dde-ea1e-4998-89f8-cb59ea0639f3`
- target session: `session-c5f89c6b-2dcb-41ce-91a6-5247e25b2319`
- target durable log before GPUI: 12 event lines, size 1390, sha256 `52f0934c9adb252143b6fe2058faedbc6871a99b83eed64e43e070aac2551945`
- `contains_probe`: `true` (`logs/seeded-rpc-state.json`)

### Round1: no saved selection

`screenshots/11-round1-unseeded-settled.png` shows existing workspace/history rows but the hero blank composer. After startup, state inspection shows:

- target session still present with 12 lines and the probe text;
- a new one-event blank session `session-2f435371-becf-4ad7-b4ec-4fd526274aa6` appeared;
- `$DSH_DESKTOP_INSTANCE_DIR/client-local-storage.json` did **not** exist even after interacting with the session row.

Evidence: `logs/round1-after-quit-rpc-state.json`.

This proves both sides of the startup mismatch:

1. existing history does not prevent creation of an unrequested durable blank on first startup; and
2. the candidate never writes the oracle's persisted main selection key.

### Round2: exact oracle-shaped saved selection seeded

Before round2 the probe wrote:

```json
{"dsh.sessions.current":"{\"sessionId\":\"session-c5f89c6b-2dcb-41ce-91a6-5247e25b2319\"}"}
```

to the isolated instance's `client-local-storage.json`. `logs/round2-before-click-rpc-state.json` confirms the file existed and parsed to the target session.

Screenshots `13-round2-seeded-at-ready.png`, `14-round2-seeded-early.png`, and `15-round2-seeded-settled.png` are byte-identical:

- sha256 `1539572fdcf663dc864c47a2b798af9a1972bd418ada20711abc38d5ee720368`
- captured at backend Ready + about 0.3 s, +1.7 s, and +9.0 s
- all show the hero `New Session` composer with the saved nonblank row still below it

Thus the exact oracle selection payload is ignored; the saved nonblank session is neither auto-selected nor visibly hydrated.

Round2 did not create another blank session: the one-event blank created in round1 was reused. That is a real blank-reuse improvement relative to the older forced-new-blank behavior, but it does not fix selection restoration.

### Manual nonblank-row selection and visible hydration

The correct target row was clicked at window-relative coordinate `(0.105, 0.458)`. `screenshots/16-round2-manual-nonblank-hydration.png` was captured about 7.3 s later. It shows session chrome (`fleet52 relaunch probe row`, Chat/Trajectory tabs, composer), but the transcript body is completely empty.

The target log already contained the probe text and 12 events before GPUI launched, so this is not a missing-backend-history fixture artifact. Within the measured runtime window, the candidate does not visibly hydrate the persisted transcript.

## Exact-source static comparison

Static inspection used exact `git show c9ff5b7565c004d124b2c523119c712b01256938:path` / exact-tree grep only, not the mutable parent checkout. Machine-readable output: `static-analysis.json` and `logs/static-grep-evidence.json`.

### Oracle contract

Key oracle references in `/Users/devin/repos/deepseek-harness`:

- `packages/client/ui-workspace/src/client/navigation.ts:175-176` — `MainSelection` persisted as `dsh.sessions.current`
- `navigation.ts:440-512` — startup watcher and `restoreSelection`
- `navigation.ts:454-460` — failed transient restoration resets to `waiting` so a later ready snapshot retries
- `navigation.ts:475-478` — direct-parent subagent address restored first
- `navigation.ts:480-493` — saved nonblank restored directly; saved blank restored only with workspace membership/cwd/non-archived affinity
- `navigation.ts:487-503` — restoration participates in `beginNavigation()` cancellation and checks `navigation.aborted` before `replaceMain`
- `navigation.ts:495` — default workspace initialization only when both workspaces and sessions are empty
- `navigation.ts:506-512` — default initialization failure produces `defaultWorkspaceFailed` and remains recoverable
- `navigation.ts:533-565` — `replaceMain` retains the target with conversation facet and writes selection at `:551-554`
- `navigation.ts:261-279` — declined named blank projections are reloaded before reuse decisions
- `packages/client/ui-conversation/src/client/skeleton/ConversationContent.tsx:203-224` — selected conversation content is rendered in the chat region

### Candidate implementation gaps

Key exact-candidate references in `/Users/devin/repos/deepseek-harness-gpui`:

- exact-tree grep found **no production Rust match** for `dsh.sessions.current` or `client-local-storage`
- `rust/crates/client/ui-core/src/workspace/navigation.rs:19-27` defines a serde `MainSelection`, but only as an in-memory/data shape
- `rust/crates/client/ui-core/src/workspace/navigation.rs:326-370` implements a good oracle-like `restoration_plan`, including subagent, nonblank, blank affinity, recent workspace, and default initialization decisions
- exact-tree references to `UiWorkspaceNavigator` and `restoration_plan` are confined to that ui-core file/tests; the shipped GPUI app does not call them
- `rust/apps/dsh-gpui/src/main.rs:21380-21445` waits for workspace/session readiness, initializes a default only if both lists are empty, picks a recent workspace, connects it, or creates a session with `workspace_id: None`; it never reads persisted selection
- `rust/apps/dsh-gpui/src/main.rs:21451-21535` unconditionally installs the startup result and stores errors terminally; there is no cancellation token, restoration retry, or oracle notification
- `rust/apps/dsh-gpui/src/main.rs:2374-2426` reuses a cached blank summary but performs no declined-blank projection refresh
- `rust/apps/dsh-gpui/src/main.rs:1914-1922` still forces `active_session_blank = Some(true)` whenever a workspace hint exists, although the startup path now often avoids that hint
- `rust/apps/dsh-gpui/src/main.rs:1941-2038` contains the new hydration plumbing: ready reference, initial `event_source.snapshot()`, `replace_window`, and subscription-driven updates
- `rust/apps/dsh-gpui/src/main.rs:22653-22710` and `:22761-22920` are useful retention/shell-phase tests, but they did not translate into visible transcript rows in the shipped runtime probe

## Fleet45/fleet52 classification

Fail rows and reproduction details are in `pass-fail-matrix.json`. Counted defects: **10**.

Highlights:

- **New/critical:** no write of `dsh.sessions.current`
- **New/critical:** no read/startup consumption of exact oracle-shaped `dsh.sessions.current`
- **Residual/critical:** visible hydration of a persisted nonblank session remains absent
- **Residual/high:** first startup with existing history creates an unrequested durable blank
- **Residual/static:** cancellation, subagent restore, transient retry, blank affinity, declined-blank projection refresh, and default-failure recovery are still absent or unwired
- **Changed/partial:** blank reuse improved; round2 reused the round1 blank instead of creating another one

## Artifact notes

- No product source was edited; no commits/pushes/PRs; no cargo builds, dependency installs, broad suites, or extra worktrees were run.
- Runtime temp state under `/tmp/dsh52-workspace-relaunch-rpc-runtime` was removed (`runtime_state_removed=true`).
- The verbose final-run action stream is preserved in `logs/runtime-rpc-actions.jsonl`; concise machine-readable state is in `runtime-rpc-summary.json`, per-round state JSON files, driver stdout/stderr, screenshots, and `logs/runtime-rpc-key-events.json`.
- `crosslane/` contains only small supplemental screenshots/results copied from the exact same fleet52 binary generation; the verdict above does not depend on them.
