# fleet56 workspace-relaunch-autoselect evidence

Lane: `workspace-relaunch-autoselect`  
Exact central candidate: `71192adb8480ad4c6102f808a241edc620829e61`  
TypeScript oracle checkout: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Verdict: **fail**. Fresh exact-binary runtime proves the oracle-shaped persisted selection is still ignored on relaunch, and exact-source comparison proves no production selection persistence seam exists. Visible hydration of the seeded persisted user message remains **fixed/passing** when the correct nonblank row is manually selected.

The fleet55 artifacts were used only as the immediate baseline and harness template. Every runtime fact below was re-measured at exact central `71192adb8480ad4c6102f808a241edc620829e61`; every relevant static fact was re-extracted with `git show` at that exact commit.

## Runtime freshness and serialization

Runtime manifest: `/Users/devin/dsh-fleet56-runtime/build-manifest.json`

- manifest `candidate_commit`: `71192adb8480ad4c6102f808a241edc620829e61`
- manifest `built_at`: `2026-11-29T13:05:31.842708+00:00`
- `/Users/devin/dsh-fleet56-runtime/dsh`: sha256 `961d514e8566d7b3ce23bbfd620fd6f387cc508b1f831e2dbfd3e5719191c649`, size 60,550,000, exact manifest match
- `/Users/devin/dsh-fleet56-runtime/dsh-gpui`: sha256 `965e85259f389591618204ccfee23d5094fd0c920e309c7a8c6d54995f8f1461`, size 60,595,824, exact manifest match
- local mtimes: `2026-11-29 05:05:31 -0800`, corresponding to the manifest build time

Full verification: `binary-verification.txt`.

The runtime driver started at `2026-11-29T13:08:44.550438Z`, acquired `/tmp/dsh56-runtime-lock` at `2026-11-29T13:09:08.668975Z` after another lane finished, wrote lane/pid ownership, killed its process trees, removed `/tmp/dsh56-workspace-relaunch-rpc-runtime`, and released the lock at `2026-11-29T13:10:07.416836Z` after 58.748 s. No existing lock was removed or stolen.

Primary runtime artifacts:

- machine summary: `runtime-rpc-summary.json`
- concise derived observations: `runtime-observations.json`
- concise event log: `logs/runtime-rpc-key-events.json`
- driver source: `relaunch_runtime_rpc.py`
- full action stream: `logs/runtime-rpc-actions.jsonl`

Runtime timestamps:

- round1 launch / backend Ready: `2026-11-29T13:09:32.605342Z` / `2026-11-29T13:09:34.567375Z`
- round2 launch / backend Ready: `2026-11-29T13:09:43.796094Z` / `2026-11-29T13:09:45.760539Z`
- round2 seeded screenshots: `13:09:46.019988Z`, `13:09:47.536856Z`, `13:09:54.811817Z`
- round2 manual-row click / screenshot: `13:09:54.986161Z` / `13:10:02.844417Z` (7.858 s later)
- finished / runtime state removed: `2026-11-29T13:10:07.416214Z` / `true`

## Deterministic runtime reproduction

`relaunch_runtime_rpc.py` uses only the manifest-described binaries and the exact read-only candidate checkout `/Users/devin/dsh-central-baea` (HEAD `71192adb8480ad4c6102f808a241edc620829e61`) as the install anchor. It:

1. starts exact candidate `dsh desktop-host` in isolated temp project/home state;
2. creates workspace `9067fac6-eac2-402f-9752-f3d23839b84b` through `workspace/create`;
3. creates session `session-e6b2a3e5-9c4a-46bc-a71c-6f8bad348877` through `session/create`;
4. renames it to `fleet56 relaunch probe row`;
5. submits `fleet56 relaunch hydration probe alpha` through `session/prompt` with `accepted: true` success;
6. verifies the durable zstd session log before launching GPUI;
7. launches round1 without a selection file;
8. relaunches round2 after writing the exact oracle-shaped selection file.

The target durable log had **16 event lines**, size **13,207**, sha256 `d8bb6fa451e9e5607e0c647164df3ba7e26600d7cd98bf0bcdf6987477248c11`, and `contains_probe=true`; `logs/round2-before-click-rpc-state.json` includes the durable user inbox event carrying `fleet56 relaunch hydration probe alpha`.

### Round1: no saved selection

`screenshots/11-round1-unseeded-settled.png` shows the fallback workspace blank hero while the saved nonblank row remains in the sidebar. After the round:

- target session still had 16 lines and the probe text;
- one additional blank session `session-db6522a7-feb8-4a07-8453-267f98810d6c` existed (four header/preset events);
- `$DSH_DESKTOP_INSTANCE_DIR/client-local-storage.json` did **not** exist.

Evidence: `logs/round1-after-quit-rpc-state.json`.

As in fleet55, the round1 click landed on the already-active workspace blank rather than proving a nonblank-selection write. The absent write defect is proven by exact production-source absence and corroborated by the missing file, not overstated as a successful nonblank-write runtime test. Workspace-local blank creation in this round is oracle-conformant fallback because a workspace target existed.

### Round2: exact oracle-shaped saved selection seeded

Before round2 the probe wrote exactly:

```json
{"dsh.sessions.current":"{\"sessionId\":\"session-e6b2a3e5-9c4a-46bc-a71c-6f8bad348877\"}"}
```

to the isolated instance's `client-local-storage.json`. `logs/round2-before-click-rpc-state.json` confirms the file existed and parsed to the target session.

Screenshots `14-round2-seeded-early.png` and `15-round2-seeded-settled.png` are byte-identical:

- sha256 `e5ca7f9fc1a9c8eff08502c87e1e8203d8c0899dc9e651dc859977adc2e783f6`
- backend Ready +1.776 s and +9.051 s
- both show the hero `New Session` composer for `workspace-target` with the saved nonblank row still unselected

Thus the exact oracle selection payload is still ignored; the saved nonblank session is not auto-selected on relaunch. Round2 did not create another blank session: the blank created in round1 was reused. That blank reuse is a partial non-fix only.

### Manual nonblank-row selection and visible hydration: fixed/passing again

The correct target row was clicked at window-relative coordinate `(0.105, 0.458)`. `screenshots/16-round2-manual-nonblank-hydration.png` was captured 7.858 s later. It shows the correct session chrome (`fleet56 relaunch probe row`, `Standard mode`, Chat/Trajectory tabs, docked composer) **and visibly contains the persisted user bubble `fleet56 relaunch hydration probe alpha` plus a `Failed` row**.

This directly re-tests fleet55/fleet54 rather than copying them. The fleet54 empty-transcript defect still does **not** reproduce at this exact candidate for the seeded persisted user-message case. The user-visible hydration row is therefore classified fixed/passing, while all persistence/startup-restoration defects remain.

## Exact-source static comparison

Static inspection used exact `git show 71192adb8480ad4c6102f808a241edc620829e61:path` from `/Users/devin/repos/deepseek-harness-gpui` plus grep in the clean read-only exact checkout `/Users/devin/dsh-central-baea`; the mutable parent checkout is later `57a22bc1c...` and was not authority. Machine-readable output: `static-analysis.json`; small excerpts: `candidate-main-excerpts.txt`, `candidate-line-references.txt`, `candidate-grep-evidence.txt`, and oracle excerpts.

### Mechanical candidate/fleet55 identity

`static-analysis.json` records exact byte-identity between fleet55 `973e20525b92dc7cd03d9f693c4dac30531dc9eb` and this candidate for these relevant functions/blocks:

- `install_session_runtime`: identical
- `recent_workspace_id`: identical
- `connect_workspace_session`: identical
- startup readiness/default/recent-selection block: identical
- `rust/crates/client/ui-core/src/workspace/navigation.rs`: exact file equality

Therefore the post-fleet55 live Models/profile/feedback/Think/shortcuts/context/Plugins/preset/transaction/prompt presentation edits did **not** wire this lane's navigation or persistence seam.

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
- the browser-localStorage-like `FileKeyValueStorage` at `rust/apps/dsh-gpui/src/terminal.rs:32-62` is instantiated only as `terminal-client.json` for terminals at `rust/apps/dsh-gpui/src/main.rs:21371-21373`; it is not a workspace-selection seam
- `rust/crates/client/ui-core/src/workspace/navigation.rs:19-26` defines serde `MainSelection`, but only as in-memory/data shape
- `navigation.rs:327-370` implements an oracle-like `restoration_plan`; references to `UiWorkspaceNavigator`/`restoration_plan` are confined to that ui-core file/tests, with no shipped GPUI caller
- `rust/apps/dsh-gpui/src/main.rs:21381-21428` waits for workspace/session readiness, initializes a default only if both lists are empty, picks a recent workspace, connects it, or creates a session with `workspace_id: None`; it never reads persisted selection
- `main.rs:21512-21521` unconditionally installs the startup result and `main.rs:21523-21527` stores errors terminally; there is no cancellation token, restoration retry, or oracle notification
- `main.rs:11956-11961` manual row selection only calls `install_session_runtime`; it writes no selection
- `main.rs:1828-1835` still forces `active_session_blank = Some(true)` whenever a workspace hint exists; consumers around `main.rs:991-1021` and `19309` use that in shell-phase decisions
- `main.rs:2288-2340` reuses a cached blank summary but performs no declined-blank projection refresh
- `main.rs:1786-1972` contains hydration plumbing (ready reference, initial `event_source.snapshot()`, `replace_window`, subscriptions); exact runtime shows that plumbing visibly hydrating the persisted probe user message after manual selection

## Defect classification

`pass-fail-matrix.json` is the machine-readable matrix. Counted defects: **10**.

Highlights:

- **Residual regression relative to fleet45 / unchanged relevant path since fleet54/fleet55:** no write of `dsh.sessions.current`
- **Residual regression relative to fleet45 / unchanged relevant path since fleet54/fleet55:** no read/startup consumption of exact oracle-shaped `dsh.sessions.current`
- **Fixed/passing since fleet55:** visible hydration of the persisted nonblank session user message is present after correct manual row selection
- **Residual static defects:** forced blankness during workspace-hint loading, cancellation, subagent restore, ungrouped-history creation, transient retry, blank affinity, declined-blank projection refresh, and default-failure recovery
- **Changed/partial non-defect:** blank reuse still occurs; round2 reused the round1 blank instead of creating another one

## Artifact and process notes

- No product source was edited; no commits/pushes/PRs; no branch switches in the parent checkout.
- No cargo builds, dependency installs, broad suites, or extra worktrees were run.
- Runtime temp state `/tmp/dsh56-workspace-relaunch-rpc-runtime` is removed.
- No binaries, node_modules, payload caches, target dirs, or large runtime state were copied here. Artifacts are screenshots, logs, JSON, small excerpts, and the validation driver only.
- `dsh-gpui` stderr in both rounds ends with the expected shutdown WebSocket reset after the driver requests quit; both processes exited 0. See `logs/dsh-gpui-rpc-round*.stderr.log`.
