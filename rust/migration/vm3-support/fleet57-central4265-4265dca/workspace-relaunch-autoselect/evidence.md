# fleet57 workspace-relaunch-autoselect evidence

Lane: `workspace-relaunch-autoselect`  
Exact central candidate: `4265dcaee0524760e053106a80a1dab890e3831f`  
Immediate baseline: fleet56 central `71192adb8480ad4c6102f808a241edc620829e61`  
TypeScript oracle checkout: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Verdict: **fail**. Fresh exact-binary runtime proves the oracle-shaped persisted selection is still ignored on relaunch; exact-source comparison proves no production selection persistence seam exists. Visible hydration of the seeded persisted user message remains **fixed/passing** when the correct nonblank row is manually selected.

The fleet56 artifacts were used only as the immediate baseline and harness template. Every runtime fact below was re-measured at exact central `4265dcaee0524760e053106a80a1dab890e3831f`; every relevant static fact was re-extracted with `git show` at that exact commit or from the read-only exact checkout `/Users/devin/dsh-central-baea` (HEAD verified as the same commit).

## Runtime freshness and serialization

Runtime manifest: `/Users/devin/dsh-fleet57-runtime/build-manifest.json`

- manifest `candidate_commit`: `4265dcaee0524760e053106a80a1dab890e3831f`
- manifest `built_at`: `2026-11-29T13:44:49.602918+00:00`
- `/Users/devin/dsh-fleet57-runtime/dsh`: sha256 `09e54515931bff0ff1ce0f12511218d4191d5ef0063a95c0cbfc488d37eae6f5`, size 60,634,464, exact manifest match
- `/Users/devin/dsh-fleet57-runtime/dsh-gpui`: sha256 `7363318b4b0651c3a75243ad614fdfac1519ca85cbd73e592d3a0ef60690a1a0`, size 60,595,840, exact manifest match
- local mtimes: `Nov 29 05:44:49 2026`, corresponding to the manifest build time

Full verification: `binary-verification.txt`.

The final measurement driver started at `2026-11-29T13:53:55.652942Z`, acquired `/tmp/dsh57-runtime-lock` at `2026-11-29T13:55:02.816572Z` after earlier fleet lanes released it, wrote lane/pid ownership, killed its process trees, removed `/tmp/dsh57-workspace-relaunch-rpc-runtime`, and released the lock at `2026-11-29T13:55:56.984973Z` after 54.168 s. No existing lock was removed or stolen. Earlier waiting instances of the same driver were stopped before they acquired the lock or launched any process so the round1 click could be corrected; they produced no measurement state.

Primary runtime artifacts:

- machine summary: `runtime-rpc-summary.json`
- concise derived observations: `runtime-observations.json`
- concise event log: `logs/runtime-rpc-key-events.json`
- driver source: `relaunch_runtime_rpc.py`
- full action stream: `logs/runtime-rpc-actions.jsonl`

Runtime timestamps:

- round1 launch / backend Ready: `2026-11-29T13:55:25.686711Z` / `2026-11-29T13:55:27.430128Z`
- round2 launch / backend Ready: `2026-11-29T13:55:33.845356Z` / `2026-11-29T13:55:35.587788Z`
- round2 seeded screenshots: `13:55:36.515220Z`, `13:55:37.981646Z`, `13:55:45.264521Z`
- round2 manual-row click / screenshot: `13:55:45.437804Z` / `13:55:53.323013Z` (7.885 s later)
- finished / runtime state removed: `2026-11-29T13:55:56.984303Z` / `true`

## Deterministic runtime reproduction

`relaunch_runtime_rpc.py` uses only the manifest-described binaries and the exact read-only candidate checkout `/Users/devin/dsh-central-baea` as the install anchor. It:

1. starts exact candidate `dsh desktop-host` in isolated temp project/home state;
2. creates workspace `89cbfb8f-fb29-4376-856d-19c0a59626be` through `workspace/create`;
3. creates session `session-4ba06c79-0915-492d-b6a3-258a6c86b6a0` through `session/create`;
4. renames it to `fleet57 relaunch probe row`;
5. submits `fleet57 relaunch hydration probe alpha` through `session/prompt` with `accepted: true` success;
6. verifies the durable zstd session log before launching GPUI;
7. launches round1 without a selection file, clicks the correct nonblank row, and checks for a selection write;
8. relaunches round2 after writing the exact oracle-shaped selection file.

The target durable log had **16 event lines**, size **13,425**, sha256 `da4705ebb4a2d4275c4645451a2def8eaa1f9acb93237b99a75e09c3fc79782d`, and `contains_probe=true`; `logs/round2-before-click-rpc-state.json` includes the durable user inbox event carrying `fleet57 relaunch hydration probe alpha`.

### Round1: no saved selection, correct nonblank-row click

`screenshots/11-round1-unseeded-settled.png` shows the fallback workspace blank hero while the nonblank row remains in the sidebar. At `2026-11-29T13:55:30.122887Z` the driver clicked the correct target row at window-relative coordinate `(0.105,0.458)` / screen coordinate `(294,566)`. `screenshots/12-round1-manual-nonblank-hydration.png` was captured 3.331 s later and visibly shows the correct target session.

Immediately before quit, `$DSH_DESKTOP_INSTANCE_DIR/client-local-storage.json` still did **not** exist. The oracle's `replaceMain` selection write is synchronous, so this correct-click check is direct runtime corroboration. Exact production-source absence of any writer is the decisive proof; the probe did not need to rely on a post-quit filesystem inference.

After the round:

- target session still had 16 lines and the probe text;
- one additional blank session `session-0f46b5e1-1c83-40fd-96f4-ebb4190c9229` existed (four header/preset events);
- `client-local-storage.json` did not exist.

Evidence: `logs/round1-after-quit-rpc-state.json` (despite the historical filename, it is the pre-quit state capture) and `runtime-rpc-summary.json`.

Workspace-local blank creation in this round is oracle-conformant fallback because a workspace target existed.

### Round2: exact oracle-shaped saved selection seeded

Before round2 the probe wrote exactly:

```json
{"dsh.sessions.current":"{\"sessionId\":\"session-4ba06c79-0915-492d-b6a3-258a6c86b6a0\"}"}
```

to the isolated instance's `client-local-storage.json`. `logs/round2-before-click-rpc-state.json` confirms the file existed and parsed to the target session.

Screenshots `14-round2-seeded-early.png` and `15-round2-seeded-settled.png` are byte-identical:

- sha256 `6e16f9c4e6fb0474fd36a6dd2d644beeab9e8d8dcbabcf9a74ae2beaa5fe2e3b`
- backend Ready +2.394 s and +9.677 s
- both keep the hero `New Session` composer for `workspace-target` active; the saved nonblank row remains visible in the sidebar but is not the active session

Thus the exact oracle selection payload is still ignored; the saved nonblank session is not auto-selected on relaunch. Round2 did not create another blank session: the blank created in round1 was reused. That blank reuse is a partial non-fix only.

### Manual nonblank-row selection and visible hydration: fixed/passing again

The correct target row was clicked at window-relative coordinate `(0.105,0.458)` / screen coordinate `(294,566)`. `screenshots/16-round2-manual-nonblank-hydration.png` was captured 7.885 s later. It shows the correct session chrome (`fleet57 relaunch probe row`, `Standard mode`, Chat/Trajectory tabs, docked composer) **and visibly contains the persisted user bubble `fleet57 relaunch hydration probe alpha` plus a `Failed` row**. Round1 screenshot 12 is byte-identical to round2 screenshot 16 (sha256 `a99b053ca2a673a846b02008d3b586091ae07b2bcdd892cd360d486f57865006`) and shows the same hydration 3.331 s after the correct row click.

This directly re-tests fleet56/fleet54 rather than copying them. The fleet54 empty-transcript defect still does **not** reproduce at this exact candidate for the seeded persisted user-message case. The user-visible hydration row is therefore classified fixed/passing, while all persistence/startup-restoration defects remain.

## Exact-source static comparison

Static inspection used exact `git show 4265dcaee0524760e053106a80a1dab890e3831f:path` from `/Users/devin/repos/deepseek-harness-gpui` plus grep in the clean read-only exact checkout `/Users/devin/dsh-central-baea`; the mutable parent checkout is later `57a22bc1c...` and was not authority. Machine-readable output: `static-analysis.json`, `relevant-file-identity.json`, `candidate-broad-selection-scan.txt`; small excerpts: `candidate-main-excerpts.txt`, `candidate-line-references.txt`, `candidate-navigation-excerpts.txt`, `candidate-grep-evidence.txt`, `file-key-value-storage-excerpt.txt`, and oracle excerpts.

### Mechanical candidate/fleet56 identity

`relevant-file-identity.json` records exact whole-file byte identity between fleet56 `71192adb8480ad4c6102f808a241edc620829e61` and this candidate for:

- `rust/apps/dsh-gpui/src/main.rs`: sha256 `b257e3dfda079b454972b232f0f27f16f9810d1aea01fafba791b5e468426b50`
- `rust/crates/client/ui-core/src/workspace/navigation.rs`: sha256 `7a153f3ea6ade26f255565e68d603f2c0cc4d8ddec0cf71ada4e772050f923e5`
- `rust/apps/dsh-gpui/src/terminal.rs`: sha256 `dea1cb83d37f235093abff2e9ba5fff89ed9e959ffd0d1a3fdf4d6ec1806e9ba`

`static-analysis.json` additionally records exact identity for `install_session_runtime`, `recent_workspace_id`, `connect_workspace_session`, the startup readiness/default/recent-selection block, and the navigation file.

The nine fleet56-to-candidate commits are listed in `fleet56-to-candidate-commits.txt` (Web failed-turn context/error layout, browser time zone, injected-context disclosures, Bash schema, live subagent tool descriptions, rooted sidebar file paths, native remote pairing/status, standalone file sandbox approvals, and the shipped session-title projection expectation). None changed `rust/apps/dsh-gpui/src/main.rs`, `rust/apps/dsh-gpui/src/terminal.rs`, or `rust/crates/client/ui-core/src/workspace/navigation.rs`; the lane-relevant native navigation/persistence seam is therefore exactly the fleet56 seam, while runtime hydration was still re-measured because other backend/projection files changed in the range.

### Oracle contract

Key oracle references (exact excerpts in `oracle-navigation-excerpt.txt` and `oracle-conversation-excerpt.txt`):

- `packages/client/store/src/index.ts:146-162` — snapshot store reads/writes whole-value JSON through localStorage
- `packages/client/ui-workspace/src/client/navigation.ts:175-176` — `MainSelection` persisted as `dsh.sessions.current`
- `navigation.ts:440-461` — startup watcher and transient-failure retry through `waiting`
- `navigation.ts:474-503` — `restoreSelection`: direct-parent subagent first, saved nonblank directly, saved blank only with workspace/cwd/non-archived affinity, then workspace fallback
- `navigation.ts:487-503` — restoration participates in `beginNavigation()` cancellation and checks `navigation.aborted` before `replaceMain`
- `navigation.ts:495` — default workspace initialization only when both workspaces and sessions are empty
- `navigation.ts:506-512` — default initialization failure produces `defaultWorkspaceFailed` and remains recoverable
- `navigation.ts:533-554` — `replaceMain` retains the target with conversation facet and writes selection
- `navigation.ts:261-279` — declined named blank projections are reloaded before reuse decisions
- `packages/client/ui-workspace/tests/workspaces-service.client.spec.ts:359-364` — existing startup history without a workspace target must not create
- `packages/client/ui-conversation/src/client/skeleton/ConversationMainPanel.tsx:23-35` — loading nonblank sessions settle rather than flashing hero
- `packages/client/ui-conversation/src/client/skeleton/ConversationContent.tsx:203-224` — selected conversation content renders in the chat region

### Candidate implementation gaps

Key exact-candidate references:

- exact production scan found **no Rust match** for `dsh.sessions.current` or `client-local-storage` under `rust/apps` or `rust/crates`
- the browser-localStorage-like `FileKeyValueStorage` at `rust/apps/dsh-gpui/src/terminal.rs:32-90` is instantiated only as `terminal-client.json` for terminals at `rust/apps/dsh-gpui/src/main.rs:21371-21373`; it is not a workspace-selection seam
- `rust/crates/client/ui-core/src/workspace/navigation.rs:19-26` defines serde `MainSelection`, but only as in-memory/data shape
- `navigation.rs:327-370` implements an oracle-like `restoration_plan`; references to `UiWorkspaceNavigator`/`restoration_plan` are confined to that ui-core file/tests, with no shipped GPUI caller
- `rust/apps/dsh-gpui/src/main.rs:21381-21428` waits for workspace/session readiness, initializes a default only if both lists are empty, picks a recent workspace, connects it, or creates a session with `workspace_id: None`; it never reads persisted selection
- `main.rs:21512-21521` unconditionally installs the startup result and `main.rs:21523-21527` stores errors terminally; there is no cancellation token, restoration retry, or oracle notification
- `main.rs:11942-11961` manual row selection only calls `install_session_runtime`; it writes no selection
- `main.rs:1828-1835` still forces `active_session_blank = Some(true)` whenever a workspace hint exists; consumers around `main.rs:991-1021` and `19309` use that in shell-phase decisions
- `main.rs:2288-2340` reuses a cached blank summary but performs no declined-blank projection refresh
- `main.rs:1786-1972` contains hydration plumbing (ready reference, initial `event_source.snapshot()`, `replace_window`, subscriptions); exact runtime shows that plumbing visibly hydrating the persisted probe user message after manual selection

## Defect classification

`pass-fail-matrix.json` is the machine-readable matrix. Counted defects: **10**.

Highlights:

- **Residual regression relative to fleet45 / unchanged relevant path since fleet54/fleet55/fleet56:** no write of `dsh.sessions.current`
- **Residual regression relative to fleet45 / unchanged relevant path since fleet54/fleet55/fleet56:** no read/startup consumption of exact oracle-shaped `dsh.sessions.current`
- **Fixed/passing since fleet55/fleet56 and re-proven at fleet57:** visible hydration of the persisted nonblank session user message is present after correct manual row selection
- **Residual static defects:** forced blankness during workspace-hint loading, cancellation, subagent restore, ungrouped-history creation, transient retry, blank affinity, declined-blank projection refresh, and default-failure recovery
- **Changed/partial non-defect:** blank reuse still occurs; round2 reused the round1 blank instead of creating another one
- **New lane-relevant defects:** none identified in the post-fleet56 range

## Artifact and process notes

- No product source was edited; no commits/pushes/PRs; no branch switches in the parent checkout.
- No cargo builds, dependency installs, broad suites, or extra worktrees were run.
- Runtime temp state `/tmp/dsh57-workspace-relaunch-rpc-runtime` is removed.
- No binaries, node_modules, payload caches, target dirs, or large runtime state were copied here. Artifacts are screenshots, logs, JSON, small excerpts, and the validation driver only.
- `dsh-gpui` stderr in both rounds ends with the expected shutdown WebSocket reset after the driver requests quit; both processes exited 0. See `logs/dsh-gpui-rpc-round*.stderr.log`.
