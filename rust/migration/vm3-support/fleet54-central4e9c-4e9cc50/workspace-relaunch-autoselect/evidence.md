# fleet54 workspace-relaunch-autoselect evidence

Lane: `workspace-relaunch-autoselect`  
Exact central candidate: `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057`  
TypeScript oracle checkout: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Verdict: **fail**. Fresh exact-binary runtime proves the oracle-shaped persisted selection is ignored on relaunch and a persisted nonblank transcript still does not visibly hydrate after manual row selection. Exact-source comparison also shows the production write path is absent and the fleet45/fleet53 restoration parity defects remain residual.

## Runtime freshness and serialization

Runtime manifest: `/Users/devin/dsh-fleet54-runtime/build-manifest.json`

- manifest `candidate_commit`: `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057`
- manifest `built_at`: `2026-11-29T11:33:17.537254+00:00`
- `/Users/devin/dsh-fleet54-runtime/dsh`: sha256 `694fafc98efc8008d6109e12cfacbee27c808d8d3ca8ed21ce19aa149c188c58`, size 59,126,688, exact manifest match
- `/Users/devin/dsh-fleet54-runtime/dsh-gpui`: sha256 `571c520073f6e8bc1aaa1321e83364e8793bad1cee06ce11ac979b7c0ac911c0`, size 59,442,784, exact manifest match
- local mtimes: `2026-11-29T03:33:17-0800`, corresponding to the manifest build time

Full verification: `binary-verification.txt`.

The valid probe acquired `/tmp/dsh54-runtime-lock` at `2026-11-29T11:51:51.552035Z`, wrote lane/pid ownership, killed its process trees, removed `/tmp/dsh54-workspace-relaunch-rpc-runtime`, and released the lock at `2026-11-29T11:52:44.457547Z`. Before that, `/tmp/dsh54-runtime-lock` was held by an orphaned `bash-jobs-lifecycle-residual` waiter whose own timestamps showed `gpui killed` at `11:49:07Z` and its final desktop admission probe exiting at `11:50:17Z`; no measurement process remained. The abandoned lock inspection and removal are recorded in `logs/stale-lock-cleanup.txt`. No active measurement was stolen.

Primary runtime artifacts:

- machine summary: `runtime-rpc-summary.json`
- concise derived observations: `runtime-observations.json`
- concise event log: `logs/runtime-rpc-key-events.json`
- driver source: `relaunch_runtime_rpc.py`
- full action stream: `logs/runtime-rpc-actions.jsonl`

Runtime timestamps:

- round1 launch / backend Ready: `2026-11-29T11:52:12.895166Z` / `2026-11-29T11:52:14.817933Z`
- round2 launch / backend Ready: `2026-11-29T11:52:21.631544Z` / `2026-11-29T11:52:23.611953Z`
- round2 seeded screenshots: `11:52:23.866582Z`, `11:52:25.345740Z`, `11:52:32.620434Z`
- round2 manual-row click / screenshot: `11:52:33.241611Z` / `11:52:41.118627Z` (7.877 s later)
- finished / runtime state removed: `2026-11-29T11:52:44.455974Z` / `true`

## Deterministic runtime reproduction

`relaunch_runtime_rpc.py` uses only the manifest-described binaries and the exact read-only candidate checkout `/Users/devin/dsh-central-baea` (HEAD `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057`) as the install anchor. It:

1. starts exact candidate `dsh desktop-host` in isolated temp project/home state;
2. creates workspace `dd7e2c15-0750-4fba-9a0b-49ba4310974a` through `workspace/create`;
3. creates session `session-3891d2c7-752d-4faa-a7ea-1a454fda8c97` through `session/create`;
4. renames it to `fleet54 relaunch probe row`;
5. submits `fleet54 relaunch hydration probe alpha` through `session/prompt` with `accepted/ok` success;
6. verifies the durable zstd session log before launching GPUI;
7. launches round1 without a selection file;
8. relaunches round2 after writing the exact oracle-shaped selection file.

The target durable log had **12 event lines**, size **12,943**, sha256 `b8af09c6c00c8da426536677a13e65db7649478be65cf43f5b0406f4a3d8a188`, and `contains_probe=true`; `logs/round2-before-click-rpc-state.json` includes the durable `user/message` carrying `fleet54 relaunch hydration probe alpha`.

### Round1: no saved selection

`screenshots/11-round1-unseeded-settled.png` shows the fallback workspace blank hero while the saved nonblank row remains in the sidebar. After the round:

- target session still had 12 lines and the probe text;
- one additional one-event blank session `session-564fe15b-c4aa-4665-9a3d-8a8f0636c489` existed;
- `$DSH_DESKTOP_INSTANCE_DIR/client-local-storage.json` did **not** exist.

Evidence: `logs/round1-after-quit-rpc-state.json`.

Important correction to the fleet53 interpretation: this workspace-local blank creation is **not itself counted as the fleet45 creation defect**, because the TypeScript oracle intentionally falls back to connecting the recent workspace when a workspace target exists. The residual fleet45 creation defect is narrower: when history exists but there is no workspace target, the oracle creates nothing while the candidate still creates `workspace_id: None` (static row WRA54-D7). Likewise, the round1 click landed on the already-active workspace blank rather than proving a nonblank selection write; the absent write defect is proven by exact production-source absence and corroborated by the missing file, not overstated as a successful nonblank-write runtime test.

### Round2: exact oracle-shaped saved selection seeded

Before round2 the probe wrote exactly:

```json
{"dsh.sessions.current":"{\"sessionId\":\"session-3891d2c7-752d-4faa-a7ea-1a454fda8c97\"}"}
```

to the isolated instance's `client-local-storage.json`. `logs/round2-before-click-rpc-state.json` confirms the file existed and parsed to the target session.

Screenshots `14-round2-seeded-early.png` and `15-round2-seeded-settled.png` are byte-identical:

- sha256 `66c2167ca9969d02f05f9ef2a85acc00fba538c09c03b6d2a4038f4797e389f0`
- backend Ready +1.734 s and +9.008 s
- both show the hero `New Session` composer with the saved nonblank row still unselected

Thus the exact oracle selection payload is ignored; the saved nonblank session is not auto-selected or visibly hydrated. Round2 did not create another blank session: the one-event blank created in round1 was reused. That blank reuse is a partial improvement/unchanged fleet53 behavior, but it does not fix selection restoration.

### Manual nonblank-row selection and visible hydration

The correct target row was clicked at window-relative coordinate `(0.105, 0.458)`. `screenshots/16-round2-manual-nonblank-hydration.png` was captured 7.877 s later. It shows the correct session chrome (`fleet54 relaunch probe row`, `Standard mode`, Chat/Trajectory tabs, docked composer), but the transcript body is completely empty.

The target log already contained the probe text and 12 events before GPUI launched, so this is not a missing-backend-history fixture artifact. Within the measured runtime window, the candidate does not visibly hydrate the persisted transcript.

## Exact-source static comparison

Static inspection used exact `git show 4e9cc5011a648ce53bcf7f3de5bf58f6454b7057:path` and the clean read-only exact checkout `/Users/devin/dsh-central-baea`, not the mutable parent checkout (`/Users/devin/repos/deepseek-harness-gpui` is later `57a22bc1c...`). Machine-readable output: `static-analysis.json`; small excerpts: `candidate-main-excerpts.txt`, `candidate-navigation-excerpts.txt`, `candidate-grep-evidence.txt`, and oracle excerpts.

### Mechanical candidate/fleet53 identity

`static-analysis.json` records exact byte-identity between fleet53 `6839679c8d6163bd9a392e397c242a1b385b661f` and this candidate for these relevant functions/blocks:

- `install_session_runtime`: sha256 `1e2e960f51b5a66dbcb150ab1da619b2dca10dd412b84273b4fc536154eed810`
- `recent_workspace_id`: sha256 `76fbfd241e0892d3f2f15512d6f312624d58db9916acba4aff15eb918a64d66e`
- `connect_workspace_session`: sha256 `6005d089b93f940940c7920e54a9fb0f18d606c6e5e9fadf89c73ec477311c94`
- startup readiness/default/recent-selection block: sha256 `a15f016711a277ea37c66dba77c23056fd597ac6a39fb5b8b665d07c247d4c4f`
- `rust/crates/client/ui-core/src/workspace/navigation.rs`: `git diff --quiet` exit 0 (unchanged)

The post-fleet53 feature work elsewhere in central 4e9cc501 did not wire these seams into the shipped GPUI path.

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
- `rust/crates/client/ui-core/src/workspace/navigation.rs:19-26` defines a serde `MainSelection`, but only as an in-memory/data shape
- `navigation.rs:326-370` implements an oracle-like `restoration_plan`; references to `UiWorkspaceNavigator`/`restoration_plan` are confined to that ui-core file/tests, with no shipped GPUI caller
- `rust/apps/dsh-gpui/src/main.rs:21378-21435` waits for workspace/session readiness, initializes a default only if both lists are empty, picks a recent workspace, connects it, or creates a session with `workspace_id: None`; it never reads persisted selection
- `main.rs:21509-21525` unconditionally installs the startup result and stores errors terminally; there is no cancellation token, restoration retry, or oracle notification
- `main.rs:11987-12007` manual row selection only calls `install_session_runtime`; it writes no selection
- `main.rs:1826-1834` still forces `active_session_blank = Some(true)` whenever a workspace hint exists; `main.rs:989-1021` and `19290-19353` consume that in shell-phase decisions
- `main.rs:2286-2338` reuses a cached blank summary but performs no declined-blank projection refresh
- `main.rs:1853-1950` contains hydration plumbing (ready reference, initial `event_source.snapshot()`, `replace_window`, subscriptions), yet the fresh runtime still displays no persisted transcript rows
- fleet45 regression baseline excerpts are in `fleet45-selection-excerpts.txt`: fleet45 had production `dsh.sessions.current` storage at old `main.rs:1659-1681`, file-backed storage at `:21186-21189`, startup consumption at `:21351-21380`, and selection writes at `:2163`; those production paths are absent now

## Defect classification

`pass-fail-matrix.json` is the machine-readable matrix. Counted defects: **11**.

Highlights:

- **Residual regression relative to fleet45 / unchanged since fleet53:** no write of `dsh.sessions.current`
- **Residual regression relative to fleet45 / unchanged since fleet53:** no read/startup consumption of exact oracle-shaped `dsh.sessions.current`
- **Residual critical runtime defect:** visible hydration of a persisted nonblank session remains absent even after correct manual row selection
- **Residual static defects:** forced blankness during workspace-hint loading, cancellation, subagent restore, ungrouped-history creation, transient retry, blank affinity, declined-blank projection refresh, and default-failure recovery
- **Changed/partial non-defect:** blank reuse still occurs; round2 reused the round1 blank instead of creating another one
- **Correction, not blind fleet53 copy:** fleet53's broad workspace-local blank-creation row is narrowed. That particular fallback is oracle-conformant when a workspace target exists; the exact residual creation defect is the no-workspace-target/ungrouped-history path. The forced-blankness mechanism, which fleet53 treated as only changed/partial, is byte-identical and is counted as a latent residual oracle mismatch because it is currently masked by the missing restoration path.

## Artifact and process notes

- No product source was edited; no commits/pushes/PRs; no branch switches in the parent checkout.
- No cargo builds, dependency installs, broad suites, or extra worktrees were run.
- Runtime temp state `/tmp/dsh54-workspace-relaunch-rpc-runtime` is removed.
- No binaries, node_modules, payload caches, target dirs, or large runtime state were copied here. Artifact size is under 1 MB: screenshots, logs, JSON, small excerpts, and the validation driver only.
