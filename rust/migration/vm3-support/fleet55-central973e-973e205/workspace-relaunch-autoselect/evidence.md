# fleet55 workspace-relaunch-autoselect evidence

Lane: `workspace-relaunch-autoselect`  
Exact central candidate: `973e20525b92dc7cd03d9f693c4dac30531dc9eb`  
TypeScript oracle checkout: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Verdict: **fail**. Fresh exact-binary runtime proves the oracle-shaped persisted selection is still ignored on relaunch, and exact-source comparison proves no production selection persistence seam exists. Unlike fleet54, visible hydration of the seeded persisted user message now **passes**: after correct manual row selection the user bubble is visible.

## Runtime freshness and serialization

Runtime manifest: `/Users/devin/dsh-fleet55-runtime/build-manifest.json`

- manifest `candidate_commit`: `973e20525b92dc7cd03d9f693c4dac30531dc9eb`
- manifest `built_at`: `2026-11-29T12:16:25.255056+00:00`
- `/Users/devin/dsh-fleet55-runtime/dsh`: sha256 `df5df4789881795a4d2ff9a0eea0d618965aaabd88ce3957586b0e0d2ef3097b`, size 60,532,864, exact manifest match
- `/Users/devin/dsh-fleet55-runtime/dsh-gpui`: sha256 `4376ae89b2c97ccebe54b06a84afb971749eeeeea830e8ae0d82308b58123f2a`, size 60,422,256, exact manifest match
- local mtimes: `2026-11-29T04:16:25-0800`, corresponding to the manifest build time

Full verification: `binary-verification.txt`.

The valid runtime driver started at `2026-11-29T12:22:27.094Z`, waited behind other lanes, acquired `/tmp/dsh55-runtime-lock` at `2026-11-29T12:23:46.143590Z`, wrote lane/pid ownership, killed its process trees, removed `/tmp/dsh55-workspace-relaunch-rpc-runtime`, and released the lock at `2026-11-29T12:24:42.226232Z` after 56.083 s. No existing lock was removed or stolen. An earlier copy of the same waiter was replaced before it acquired any lock or launched any measurement process, only to use a 10 ms mkdir retry inside the existing 1800 s wait bound; this is noted in `static-artifacts-timestamp.txt`.

Primary runtime artifacts:

- machine summary: `runtime-rpc-summary.json`
- concise derived observations: `runtime-observations.json`
- concise event log: `logs/runtime-rpc-key-events.json`
- driver source: `relaunch_runtime_rpc.py`
- full action stream: `logs/runtime-rpc-actions.jsonl`

Runtime timestamps:

- round1 launch / backend Ready: `2026-11-29T12:24:09.121691Z` / `2026-11-29T12:24:12.404435Z`
- round2 launch / backend Ready: `2026-11-29T12:24:19.258156Z` / `2026-11-29T12:24:21.244264Z`
- round2 seeded screenshots: `12:24:21.504328Z`, `12:24:22.985311Z`, `12:24:30.496156Z`
- round2 manual-row click / screenshot: `12:24:30.703050Z` / `12:24:38.595521Z` (7.892 s later)
- finished / runtime state removed: `2026-11-29T12:24:42.225606Z` / `true`

## Deterministic runtime reproduction

`relaunch_runtime_rpc.py` uses only the manifest-described binaries and the exact read-only candidate checkout `/Users/devin/dsh-central-baea` (HEAD `973e20525b92dc7cd03d9f693c4dac30531dc9eb`) as the install anchor. It:

1. starts exact candidate `dsh desktop-host` in isolated temp project/home state;
2. creates workspace `bf1e483c-9789-4f32-9ccb-9311597f3952` through `workspace/create`;
3. creates session `session-3fb14cd5-865e-4a32-9c87-84951cc894f9` through `session/create`;
4. renames it to `fleet55 relaunch probe row`;
5. submits `fleet55 relaunch hydration probe alpha` through `session/prompt` with `accepted/ok` success;
6. verifies the durable zstd session log before launching GPUI;
7. launches round1 without a selection file;
8. relaunches round2 after writing the exact oracle-shaped selection file.

The target durable log had **15 event lines**, size **13,085**, sha256 `64fece49490748bba43d1b6832d0731f73b9f48fba8c60596d328fa80098e40f`, and `contains_probe=true`; `logs/round2-before-click-rpc-state.json` includes the durable user inbox event carrying `fleet55 relaunch hydration probe alpha`. The larger event count than fleet54 reflects candidate session/preset events; it does not weaken the positive probe-text check.

### Round1: no saved selection

`screenshots/11-round1-unseeded-settled.png` shows the fallback workspace blank hero while the saved nonblank row remains in the sidebar. After the round:

- target session still had 15 lines and the probe text;
- one additional blank session `session-a36f20d9-ebac-42db-b523-9809f2f7e92c` existed (four header/preset events in this candidate);
- `$DSH_DESKTOP_INSTANCE_DIR/client-local-storage.json` did **not** exist.

Evidence: `logs/round1-after-quit-rpc-state.json`.

As in fleet54, the round1 click landed on the already-active workspace blank rather than proving a nonblank-selection write. The absent write defect is proven by exact production-source absence and corroborated by the missing file, not overstated as a successful nonblank-write runtime test. Workspace-local blank creation in this round is oracle-conformant fallback because a workspace target existed.

### Round2: exact oracle-shaped saved selection seeded

Before round2 the probe wrote exactly:

```json
{"dsh.sessions.current":"{\"sessionId\":\"session-3fb14cd5-865e-4a32-9c87-84951cc894f9\"}"}
```

to the isolated instance's `client-local-storage.json`. `logs/round2-before-click-rpc-state.json` confirms the file existed and parsed to the target session.

Screenshots `14-round2-seeded-early.png` and `15-round2-seeded-settled.png` are byte-identical:

- sha256 `3c304dd4911b52bc90022cf95d79fd20eb0be120dabf14ba0d5d45bef29b225c`
- backend Ready +1.741 s and +9.252 s
- both show the hero `New Session` composer with the saved nonblank row still unselected

Thus the exact oracle selection payload is still ignored; the saved nonblank session is not auto-selected on relaunch. Round2 did not create another blank session: the blank created in round1 was reused. That blank reuse is a partial non-fix only.

### Manual nonblank-row selection and visible hydration: changed/fixed

The correct target row was clicked at window-relative coordinate `(0.105, 0.458)`. `screenshots/16-round2-manual-nonblank-hydration.png` was captured 7.892 s later. It shows the correct session chrome (`fleet55 relaunch probe row`, `Standard mode`, Chat/Trajectory tabs, docked composer) **and visibly contains the persisted user bubble `fleet55 relaunch hydration probe alpha` plus a `Failed` row**.

This directly re-tests fleet54 rather than copying it. The fleet54 empty-transcript defect does **not** reproduce at this exact candidate for the seeded persisted user-message case. The user-visible hydration row is therefore classified fixed/changed, while all persistence/startup-restoration defects remain.

## Exact-source static comparison

Static inspection used exact `git show 973e20525b92dc7cd03d9f693c4dac30531dc9eb:path` and the clean read-only exact checkout `/Users/devin/dsh-central-baea`, not the mutable parent checkout (`/Users/devin/repos/deepseek-harness-gpui` is later `57a22bc1c...`). Machine-readable output: `static-analysis.json`; small excerpts: `candidate-main-excerpts.txt`, `candidate-navigation-excerpts.txt`, `candidate-grep-evidence.txt`, `candidate-broader-persistence-grep.txt`, and oracle excerpts.

### Mechanical candidate/fleet54 identity

`static-analysis.json` records exact byte-identity between fleet54 `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057` and this candidate for these relevant functions/blocks:

- `install_session_runtime`: sha256 `efd222052c232fc4a58a54a7a948e85ca31e702c3f6f93b8dcd7a6c96133ea82`
- `recent_workspace_id`: sha256 `d38d9bdff8570277c5a9caa01c1bf2a4ebe6634c51087c88a1897623f8b2f5f3`
- `connect_workspace_session`: sha256 `dc3da9b8f21725f915673e35ba7274b0cfddc985ab9aaac4bc8a7ff26728e161`
- startup readiness/default/recent-selection block: sha256 `40bb5806be4a74682dbe5f3e191e65c41e6be3edd2a08a2cfa95a6f3b38a4854`
- `rust/crates/client/ui-core/src/workspace/navigation.rs`: exact file equality

The post-fleet54 feature work elsewhere in central 973e2052 did not wire these seams into the shipped GPUI path.

### Oracle contract

Key oracle references:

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
- broader persistence scan (`candidate-broader-persistence-grep.txt`) found a browser-localStorage-like `FileKeyValueStorage` at `rust/apps/dsh-gpui/src/terminal.rs:32-62`, but exact startup instantiates it only as `terminal-client.json` for terminals at `rust/apps/dsh-gpui/src/main.rs:21323-21326`; it is not a workspace-selection seam
- `rust/crates/client/ui-core/src/workspace/navigation.rs:19-26` defines a serde `MainSelection`, but only as an in-memory/data shape
- `navigation.rs:327-370` implements an oracle-like `restoration_plan`; references to `UiWorkspaceNavigator`/`restoration_plan` are confined to that ui-core file/tests, with no shipped GPUI caller
- `rust/apps/dsh-gpui/src/main.rs:21333-21380` waits for workspace/session readiness, initializes a default only if both lists are empty, picks a recent workspace, connects it, or creates a session with `workspace_id: None`; it never reads persisted selection
- `main.rs:21464-21479` unconditionally installs the startup result and stores errors terminally; there is no cancellation token, restoration retry, or oracle notification
- `main.rs:11951-11958` manual row selection only calls `install_session_runtime`; it writes no selection
- `main.rs:1827-1835` still forces `active_session_blank = Some(true)` whenever a workspace hint exists; `main.rs:990-1021` and `19290-19300` consume that in shell-phase decisions
- `main.rs:2287-2340` reuses a cached blank summary but performs no declined-blank projection refresh
- `main.rs:1855-1950` contains hydration plumbing (ready reference, initial `event_source.snapshot()`, `replace_window`, subscriptions); exact runtime now shows that plumbing visibly hydrating the persisted probe user message after manual selection

## Defect classification

`pass-fail-matrix.json` is the machine-readable matrix. Counted defects: **10**.

Highlights:

- **Residual regression relative to fleet45 / unchanged relevant path since fleet54:** no write of `dsh.sessions.current`
- **Residual regression relative to fleet45 / unchanged relevant path since fleet54:** no read/startup consumption of exact oracle-shaped `dsh.sessions.current`
- **Fixed/changed since fleet54:** visible hydration of the persisted nonblank session user message is present after correct manual row selection
- **Residual static defects:** forced blankness during workspace-hint loading, cancellation, subagent restore, ungrouped-history creation, transient retry, blank affinity, declined-blank projection refresh, and default-failure recovery
- **Changed/partial non-defect:** blank reuse still occurs; round2 reused the round1 blank instead of creating another one

## Artifact and process notes

- No product source was edited; no commits/pushes/PRs; no branch switches in the parent checkout.
- No cargo builds, dependency installs, broad suites, or extra worktrees were run.
- Runtime temp state `/tmp/dsh55-workspace-relaunch-rpc-runtime` is removed.
- No binaries, node_modules, payload caches, target dirs, or large runtime state were copied here. Artifacts are screenshots, logs, JSON, small excerpts, and the validation driver only.
