# fleet53 workspace-relaunch-autoselect evidence

Lane: `workspace-relaunch-autoselect`  
Exact central candidate: `6839679c8d6163bd9a392e397c242a1b385b661f`  
TypeScript oracle checkout: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Verdict: **fail**. Persisted workspace/session auto-selection is still absent in the shipped GPUI startup path, and visible transcript hydration remains broken even after manually selecting the correct persisted nonblank row.

## Runtime freshness and serialization

Runtime manifest: `/Users/devin/dsh-fleet53-runtime/build-manifest.json`

- manifest `candidate_commit`: `6839679c8d6163bd9a392e397c242a1b385b661f`
- manifest `built_at`: `2026-11-29T10:56:56.692688+00:00`
- `/Users/devin/dsh-fleet53-runtime/dsh`: sha256 `b06e368e04e2e64e4351f9ea6e896b88f313a2f6879094b38110c1dd4d0565f0`, size 59,119,360, exact manifest match
- `/Users/devin/dsh-fleet53-runtime/dsh-gpui`: sha256 `c3c075d364cab869c00136c19ef4ed458cbb342a5497bd5d2f155cbcc23c8bed`, size 59,335,328, exact manifest match

The final runtime probe acquired `/tmp/dsh53-runtime-lock` at `2026-11-29T11:07:58.308084Z`, wrote lane/pid ownership, killed its process trees, removed `/tmp/dsh53-workspace-relaunch-rpc-runtime`, and released the lock at `2026-11-29T11:08:51.702994Z`. No stale binary was used. Before that, one abandoned lock owned only by an orphaned `sleep 900` sentinel from another lane was inspected and cleaned after that lane's runtime probe had already ended; details are in `logs/stale-lock-cleanup.txt`. No active measurement was stolen.

Primary runtime artifact: `runtime-rpc-summary.json`  
Concise extracted event/state log: `logs/runtime-rpc-key-events.json`  
Driver source: `relaunch_runtime_rpc.py`

Final valid runtime timestamps:

- round1 launch / backend Ready: `2026-11-29T11:08:21.851598Z` / `2026-11-29T11:08:22.165033Z`
- round2 launch / backend Ready: `2026-11-29T11:08:29.918236Z` / `2026-11-29T11:08:31.613451Z`
- round2 seeded screenshots: `11:08:31.849667Z`, `11:08:33.316601Z`, `11:08:40.577152Z`
- round2 manual-row screenshot: `2026-11-29T11:08:48.606191Z` (7.86 s after the click at `11:08:40.749499Z`)
- finished / runtime state removed: `2026-11-29T11:08:51.702422Z` / `true`

## Deterministic runtime reproduction

The final probe uses the exact candidate source worktree `/Users/devin/dsh-central-baea` (HEAD `6839679c8d6163bd9a392e397c242a1b385b661f`) as the immutable install anchor so the candidate's legacy-plugin payload materializer can resolve admitted unmigrated plugins into the isolated temporary Harness home. An earlier first run used a fake empty install anchor, so `session/prompt` failed before writing the user event; that invalid setup is preserved only as `logs/runtime-rpc-summary.invalid-plugin-resolution.json` and is not evidence for the verdict.

`relaunch_runtime_rpc.py`:

1. starts the exact candidate `dsh desktop-host` in an isolated temp project/home;
2. creates a workspace through `workspace/create`;
3. creates one session through `session/create`;
4. renames it to `fleet53 relaunch probe row`;
5. submits the exact text `fleet53 relaunch hydration probe alpha` through `session/prompt` and requires `accepted: true`;
6. verifies the durable zstd session log before launching GPUI;
7. launches round1 without a selection file;
8. relaunches round2 after writing the exact oracle-shaped selection file.

Seeded target:

- workspace: `a93f4990-9f30-4cee-93e0-84aaeb57d53a`
- target session: `session-37c23d70-6887-46f2-b58c-2ac8810971da`
- target durable log before GPUI: 12 event lines, size 11,901, sha256 `f67547af07f6aca86097df6d307190bfb626adfb73a0cd6f29a05c15e52db686`
- `contains_probe`: `true`; `text_excerpt` in `runtime-rpc-summary.json` includes the durable `user/message` carrying `fleet53 relaunch hydration probe alpha`

### Round1: no saved selection

`screenshots/11-round1-unseeded-settled.png` shows existing rows and session chrome, but after startup state inspection shows:

- target session still present with 12 lines and the probe text;
- a new one-event blank session `session-f04d2006-c95f-4741-964c-6ba018167862` appeared;
- `$DSH_DESKTOP_INSTANCE_DIR/client-local-storage.json` did **not** exist even after interacting with the session row.

Evidence: `logs/round1-after-quit-rpc-state.json`.

This proves both sides of the startup mismatch:

1. existing history does not prevent creation of an unrequested durable blank on first startup; and
2. the candidate never writes the oracle's persisted main selection key.

### Round2: exact oracle-shaped saved selection seeded

Before round2 the probe wrote:

```json
{"dsh.sessions.current":"{\"sessionId\":\"session-37c23d70-6887-46f2-b58c-2ac8810971da\"}"}
```

to the isolated instance's `client-local-storage.json`. `logs/round2-before-click-rpc-state.json` confirms the file existed and parsed to the target session.

Screenshots `14-round2-seeded-early.png` and `15-round2-seeded-settled.png` are byte-identical:

- sha256 `fe59b85ef0209701340e5a96c2f589da3c12fab517799b9facda902bf522faa9`
- captured at backend Ready + about 1.7 s and +9.0 s
- both show the hero `New Session` composer with the saved nonblank row still below it

Thus the exact oracle selection payload is ignored; the saved nonblank session is neither auto-selected nor visibly hydrated. Round2 did not create another blank session: the one-event blank created in round1 was reused. That is a real blank-reuse improvement, but it does not fix selection restoration.

### Manual nonblank-row selection and visible hydration

The correct target row was clicked at window-relative coordinate `(0.105, 0.458)`. `screenshots/16-round2-manual-nonblank-hydration.png` was captured 7.86 s later. It shows session chrome (`fleet53 relaunch probe row`, Chat/Trajectory tabs, composer), but the transcript body is completely empty.

The target log already contained the probe text and 12 events before GPUI launched, so this is not a missing-backend-history fixture artifact. Within the measured runtime window, the candidate does not visibly hydrate the persisted transcript.

## Exact-source static comparison

Static inspection used exact `git show 6839679c8d6163bd9a392e397c242a1b385b661f:path` / exact-tree grep only, not the mutable parent checkout. Machine-readable output: `static-analysis.json` and `logs/static-grep-evidence.json`. Small excerpts are in `candidate-*.txt` and `oracle-*.txt`.

### Oracle contract

Key oracle references in `/Users/devin/repos/deepseek-harness`:

- `packages/client/ui-workspace/src/client/navigation.ts:175-176` — `MainSelection` persisted as `dsh.sessions.current`
- `navigation.ts:440-461` — startup watcher and transient-failure retry through `waiting`
- `navigation.ts:474-503` — `restoreSelection`: direct-parent subagent first, saved nonblank directly, saved blank only with workspace/cwd/non-archived affinity, then workspace fallback
- `navigation.ts:487-503` — restoration participates in `beginNavigation()` cancellation and checks `navigation.aborted` before `replaceMain`
- `navigation.ts:495` — default workspace initialization only when both workspaces and sessions are empty
- `navigation.ts:506-512` — default initialization failure produces `defaultWorkspaceFailed` and remains recoverable
- `navigation.ts:533-554` — `replaceMain` retains the target with conversation facet and writes selection
- `navigation.ts:261-279` — declined named blank projections are reloaded before reuse decisions
- `packages/client/ui-conversation/src/client/skeleton/ConversationContent.tsx:203-224` — selected conversation content is rendered in the chat region

### Candidate implementation gaps

Key exact-candidate references in `/Users/devin/repos/deepseek-harness-gpui`:

- exact-tree grep found **no production Rust match** for `dsh.sessions.current` or `client-local-storage`
- `rust/crates/client/ui-core/src/workspace/navigation.rs:19-26` defines a serde `MainSelection`, but only as an in-memory/data shape
- `rust/crates/client/ui-core/src/workspace/navigation.rs:326-370` implements an oracle-like `restoration_plan`, including subagent, nonblank, blank affinity, recent workspace, and default initialization decisions
- exact-tree references to `UiWorkspaceNavigator` and `restoration_plan` are confined to that ui-core file/tests; the shipped GPUI app does not call them
- `rust/apps/dsh-gpui/src/main.rs:21394-21425` waits for workspace/session readiness, initializes a default only if both lists are empty, picks a recent workspace, connects it, or creates a session with `workspace_id: None`; it never reads persisted selection
- `rust/apps/dsh-gpui/src/main.rs:21512-21525` unconditionally installs the startup result and stores errors terminally; there is no cancellation token, restoration retry, or oracle notification
- `rust/apps/dsh-gpui/src/main.rs:2388-2418` reuses a cached blank summary but performs no declined-blank projection refresh
- `rust/apps/dsh-gpui/src/main.rs:1914-1922` still forces `active_session_blank = Some(true)` whenever a workspace hint exists, although the startup path now often avoids that hint
- `rust/apps/dsh-gpui/src/main.rs:1941-2032` contains hydration plumbing: ready reference, initial `event_source.snapshot()`, `replace_window`, and subscription-driven updates; the shipped runtime nevertheless displays no persisted transcript rows
- `candidate-diff-context.txt` records that `rust/apps/dsh-gpui/src/main.rs` and `rust/crates/client/ui-core/src/workspace/navigation.rs` are unchanged between fleet52 `c9ff5b7565c004d124b2c523119c712b01256938` and this candidate

## Fleet45/fleet52 classification

Fail rows and reproduction details are in `pass-fail-matrix.json`. Counted defects: **10**.

Highlights:

- **New/critical regression relative to fleet45:** no write of `dsh.sessions.current`
- **New/critical regression relative to fleet45:** no read/startup consumption of exact oracle-shaped `dsh.sessions.current`
- **Residual/critical:** visible hydration of a persisted nonblank session remains absent
- **Residual/high:** first startup with existing history creates an unrequested durable blank
- **Residual/static:** cancellation, subagent restore, transient retry, blank affinity, declined-blank projection refresh, and default-failure recovery are still absent or unwired
- **Changed/partial:** blank reuse improved; round2 reused the round1 blank instead of creating another one

## Artifact notes

- No product source was edited; no commits/pushes/PRs; no cargo builds, dependency installs, broad suites, or extra worktrees were run.
- Runtime temp state under `/tmp/dsh53-workspace-relaunch-rpc-runtime` was removed (`runtime_state_removed=true`).
- The verbose final-run action stream is `logs/runtime-rpc-actions.jsonl`; concise machine-readable state is in `runtime-rpc-summary.json`, per-round state JSON files, driver stdout/stderr, screenshots, and `logs/runtime-rpc-key-events.json`.
- Artifact discipline: no binaries, node_modules, payload caches, target dirs, or large runtime state copied here.
