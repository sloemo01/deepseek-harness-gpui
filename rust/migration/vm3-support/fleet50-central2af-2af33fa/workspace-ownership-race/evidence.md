# fleet50 workspace-ownership-race evidence

Lane: `workspace-ownership-race`  
Exact candidate validated: `2af33fae601a4cfcadca2582fa313f4737286564`  
TypeScript oracle checkout: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Verdict: **FAIL — 5 defects**. Four fleet45 ownership/write-handle defects remain residual; one pre-existing latent projection-identity defect was newly observed at runtime. Core no-fault duplicate prevention and abrupt-relaunch recovery passed at the exact candidate binary.

This is a fresh exact-candidate revalidation, not a copy of fleet45/48. Candidate source was read only through `git show 2af33fae601a4cfcadca2582fa313f4737286564:<path>`. Function-level hashes in `static-analysis.json` compare fleet45 `94dca89161d346718661593dcac0d0b06be36273`, stale fleet48 `95f4830e7a686e3877023d3e25579d64674e42f2`, and the exact candidate. Fleet48 runtime evidence was treated as stale and not copied.

## Artifact map

- Machine-readable final result: `result.json`
- Pass/fail matrix: `pass-fail-matrix.json`
- Runtime raw output: `runtime-result.json`
- Runtime concise summary: `runtime-summary.json`
- Runtime harness actually executed: `runtime_validate.py`
- Runtime wrapper logs/exit: `runtime-validate.stdout.log`, `runtime-validate.stderr.log`, `runtime-validate.exitcode` (exit `0`)
- Host stderr logs with local web auth tokens redacted: `host-a.stderr.log`, `host-b.stderr.log`, `host-c.stderr.log`
- Binary freshness: `binary-verification.json`, `build-manifest-copy.json`
- Static mechanical comparison: `static-analysis.json`
- Exact candidate excerpts: `candidate-excerpts.txt` (includes supplementary projection-identity excerpts)
- TypeScript oracle excerpts: `oracle-excerpts.txt` (includes supplementary projection-identity excerpts)
- Initial manifest-absence record: `runtime-blocked.json` (superseded once the fleet50 manifest was published)
- Central build tail: `central-build-tail.txt`
- Static-evidence generator: `generate_static_evidence.py`
- Exact command/timestamp record: `commands.txt`
- No screenshots: this lane exercises loopback endpoint/process ownership, not visual UI.

## Runtime freshness, serialization, and cleanup

The manifest was absent during initial static work (`runtime-blocked.json`: checks at 08:39:54Z, 08:43:41Z, 08:46:34Z, and 08:47:49Z). It was published before the 25-minute poll budget expired, so runtime validation proceeded with the exact fresh binary.

Binary freshness (`binary-verification.json`):

- Manifest: `/Users/devin/dsh-fleet50-runtime/build-manifest.json`
- Manifest candidate commit: exact `2af33fae601a4cfcadca2582fa313f4737286564`
- Binary measured: `/Users/devin/dsh-fleet50-runtime/dsh`
- Manifest `built_at`: `2026-11-29T08:51:23.639205+00:00`
- sha256 observed/manifest: `d2f7da81d0f264f50e8178990d841dba2b2f0a37f4696bedb2e5aa564042a370` / same
- size observed/manifest: `57361360` / same
- mtime epoch recorded: `1795942259.5577998`
- hash verification time: `2026-11-29T08:53:46Z`

Serialization and timing:

- Runtime lock: `/tmp/dsh50-runtime-lock`
- Lock acquired legitimately by owner `lane=workspace-ownership-race`, pid `28644`, at `2026-11-29T08:56:19Z` after `153.11420488357544s` waiting behind another lane; this lane never stole the lock.
- Host A launch/ready: `08:56:19Z` / `08:56:33Z`
- Host B launch/ready: `08:56:33Z` / `08:56:35Z`
- Host A SIGKILL measurement point: `08:56:35Z`
- Host C launch/ready: `08:56:35Z` / `08:56:38Z`
- Runtime finished/cleanup recorded: `08:56:38Z`; lock released before another lane acquired it.
- `/tmp/dsh50-workspace-ownership-race-runtime` is absent after cleanup.
- Runtime support path passed to `desktop-host` was `/Users/devin/repos/deepseek-harness` (the TypeScript oracle runtime repository); the measured native binary was the exact fleet50 manifest binary.
- Environment caveat: host logs contain legacy-plugin mount warnings and missing client-bundle noise. The measured `session/create`/`session/rename`/persistence endpoints are native direct backend paths and remained reachable; results are endpoint/persistence evidence, not full-profile agent execution evidence.

## Runtime matrix

| Probe | Oracle expectation | Observed at exact candidate | Result |
|---|---|---|---|
| Same-process duplicate prevention | Ordered claims for one named blank session; concurrent creates do not duplicate | 8 concurrent `session/create` calls all returned `wo-held-1795942579`; no errors | **PASS** |
| Cross-process create while writer held | Existing written blank session stays unchanged; caller receives a minted replacement | Host B returned `session-dd8b897c-3331-4fe8-b5a2-f2f7a3b2bcee`, not the held id | **PASS limited** |
| Cross-process rename while writer held | Resolve owning Agent and fail `session/writer-held` with `sessionId` | Remote error `session/unavailable`, details `{}`, message “already owned by an active write handle” | **FAIL** |
| Owner rename | Owning process can append title | Host A rename returned `seq: 0`, `title: "owner rename"` | **PASS** |
| Foreign write durability | Foreign rename must not enter durable events | `owner rename` occurred once; foreign title occurred zero times | **PASS** |
| Abrupt owner death/relaunch | Kernel lock is released; blank prior session is reclaimed rather than duplicated | Host A process tree was SIGKILLed; Host C create returned `wo-held-1795942579` | **PASS** |
| Session-list duplication | Held id appears once | `held_occurrences: 1` | **PASS** |
| Minted replacement projection identity | Blank minted replacement has its own empty projection state | Minted replacement row had `asOfSeq: -1` but projection `title: "owner rename"` copied from the held session | **FAIL** |

## Mechanical oracle references

Create/duplicate/ownership contract:

- `packages/api/session-controller/src/agent.ts:213-233`: named blank reuse, per-identity arrival ordering, ownership checked before preset resolution, minted replacement when another owner writes the session.
- `packages/api/session-controller/src/agent.ts:333-380`: observe/claim flow; resume uses `reuseSetup`; `ApiSessionStartedSinceObserved` or unowned `SessionAlreadyOwnedError` falls back to a minted session.
- `packages/api/session-controller/src/agent.ts:404-412`: blankness is rechecked **pre-publication** under the acquired writer.
- `packages/api/session-controller/src/commands.ts:120-158`: command-controller create delegates to `agents.createSession`.

Rename/writer-held contract:

- `packages/api/session-controller/src/commands.ts:202-218`: rename first resolves the owning Agent.
- `packages/api/session-controller/src/agent.ts:200-202`: `SessionAlreadyOwnedError` maps to `RemoteError('session/writer-held', ..., { sessionId })`.

Write lease/lifecycle contract:

- `packages/session/session-persistence-jsonl/src/lease.ts:90-134`: nonblocking exclusive kernel lock plus inode/dev verification; release by closing descriptor/handle; lock file is not removed.
- `packages/core/agent/src/index.ts:182-195`: creation/resume is rollback-covered; failures reject after scope and acquired write-handle cleanup finish.
- `packages/session/session-persistence-jsonl/src/index.ts:514-557`: write-open failure releases lease and in-process claim before propagating failure.

Projection identity contract:

- `packages/session/session-projection/src/index.ts:238-253`: unit cells are keyed by `Session` object through a `WeakMap`.
- `packages/session/session-projection/src/index.ts:838-854`: lazy cells are read/advanced for that specific Session.
- `packages/api/session-controller/src/list.ts:111-159`: list summaries attach projections per visible attached/persisted Session without activating an Agent.

## Exact-candidate static findings

### Correct command plane exists but production create/rename do not use it

- `rust/apps/web/src/backend.rs:2508-2517` composes `NativeSessionComposition` and captures `composition.command_port`.
- `backend.rs:2561` installs `SessionCommandServing::new(command_port)`.
- `rust/crates/api/session-controller/src/units/u002/composition.rs:263-287` constructs the oracle-shaped agent controller, claiming resolver, and command controller.
- `rust/crates/api/session-controller/src/units/u002/commands.rs:313-337` correct create delegates to `agents.create_session`.
- `u002/commands.rs:395-404` correct rename first resolves an Agent.
- `u002/agent.rs:751-762` correct ownership failure maps to `session/writer-held` with `sessionId`.
- Nevertheless `backend.rs:5074-5081` registers unary `session/create` directly to `backend.session_create`, and `backend.rs:5100-5107` registers unary `session/rename` directly to `backend.session_rename`.
- Direct create calls `runtime.create_session` and `flush_session` at `backend.rs:4002-4010`; direct rename calls `append_events` at `backend.rs:4063-4065`.

### Targeted block movement since fleet45/fleet48

From `static-analysis.json`:

- `backend resolve_session_create`: byte-identical to fleet45 and fleet48.
- `backend session_create`: byte-identical to fleet45 and fleet48.
- `backend session_rename`: changed after fleet48/fleet45.
- `backend append_events`: changed after fleet48/fleet45.
- `u002 agent claim`, `u002 live activate_session`, `u002 live resume_agent`, `runtime detach_without_close`, `runtime create_session_with_seed`, and `runtime resume_session`: byte-identical to fleet45/fleet48.

The rename/append edits improve authoritative sequence handling (`append_many` returns committed envelopes at `backend.rs:2918-2924`; rename returns the committed seq at `backend.rs:4063-4072`) and projection driving, but they do **not** add owning-Agent resolution or writer-held error mapping.

## Defects and reproduction at exact candidate

### D1 — production `session/create` bypasses the assembled Agent-ownership command plane

- Fleet45 overlap: **residual**.
- Severity: high.
- Exact evidence: direct registration/implementation refs above; `backend session_create` is byte-identical to fleet45.
- Static reproduction:
  1. Run `git show 2af33fae601a4cfcadca2582fa313f4737286564:rust/apps/web/src/backend.rs`.
  2. Inspect unary registration at lines 5074-5081 and implementation at 3898-4038.
  3. Observe completion through direct persistence (`runtime.create_session`/`flush_session`) rather than `composition.agents` / `SessionCommandController`.
- Why it matters: oracle duplicate prevention and ownership lifecycle are properties of the Agent controller/write acquisition transaction. The direct path duplicates parts of visible no-fault behavior but does not activate/publish ownership through the oracle plane and preserves integration/rollback mismatch.
- Runtime: no-fault duplicate behavior passed, but passing behavior does not clear the wiring defect.

### D2 — production `session/rename` bypasses owner resolution and returns the wrong writer-held error

- Fleet45 overlap: **residual, implementation changed but ownership defect unchanged**.
- Severity: high.
- Exact evidence: direct registration `backend.rs:5100-5107`; direct implementation `backend.rs:4041-4072`; cold-resume error mapping `backend.rs:2897-2905`.
- Runtime reproduction at exact candidate:
  1. Host A created/materialized `wo-held-1795942579` and held its writer.
  2. Host B, a separate process against the same session root, called `session/rename` with title `cross process rename attempt`.
  3. Observed: `session/unavailable`, details `{}`, message `session "wo-held-1795942579" is already owned by an active write handle`.
  4. Oracle expected: `session/writer-held` with `{ sessionId }`.
- Positive narrowing evidence: the foreign write was correctly rejected and occurred zero times in the durable events. This is an ownership-routing/error-contract defect, not a successful foreign write.

### D3 — write-handle rollback remains incomplete on creation/resume/activation failure

- Fleet45 overlap: **residual**.
- Severity: high.
- Exact evidence:
  - `rust/crates/session/session-persistence/src/runtime.rs` is byte-identical to fleet45.
  - `detach_without_close` at `runtime.rs:482-490` unobserves/removes attachment state but does not close the write handle.
  - Create registration failure uses it at `runtime.rs:536-539`; resume registration failure uses it at `runtime.rs:621-624`.
  - Direct create publishes/materializes through `runtime.create_session` before an explicit flush; a flush failure at `backend.rs:4007-4010` is returned without rollback close/detach of the already acquired writer.
  - Live activation failure removes host-side projection/session state at `u002/live.rs:890-898`, but does not complete persistence writer close/lease rollback before the failure becomes visible.
- Reproduction interleaving:
  1. Acquire/materialize a writer through create or cold resume.
  2. Force failure in explicit flush, live registration, preset binding, or activation before ownership transfer.
  3. Candidate removes/detaches local state or relies on asynchronous/dropped-worker cleanup; it does not complete `close()`/lease/in-process claim rollback before reporting failure.
  4. Oracle requires creation/resume failure to reject only after scope and acquired write-handle cleanup finish.
- Runtime status: not forceable through public no-fault endpoints; exact-source fault-injection/race defect.

### D4 — blankness recheck occurs after Agent activation/publication in the assembled Rust controller

- Fleet45 overlap: **residual latent**.
- Severity: medium-high.
- Exact evidence:
  - `u002/agent.rs:582-603` resumes first and only then calls `host.is_blank`.
  - `u002/live.rs:1093-1139` cold-resumes persistence and calls `activate_session` before returning the facade.
  - `u002/live.rs:852-900` attaches/publishes session/projection/agent state inside activation.
  - These blocks are byte-identical to fleet45.
  - Oracle instead rechecks blankness in pre-publication `reuseSetup` at `agent.ts:404-412`.
- Reproduction interleaving: observe a blank cold session; before resume acquisition completes, another owner appends `turn/start` and closes. Oracle vetoes inside setup before publication and rolls back. Rust activates/publishes first and only then checks blankness/mints a replacement, permitting transient incorrect publication.
- Latency qualifier: production unary create still bypasses this assembled controller (D1), so this is latent for the direct endpoint; it remains present in production composition and any consumer of the assembled plane.
- Mitigating direct-path evidence: direct `resolve_session_create` rereads materialized events after `runtime.resume_session` at `backend.rs:3864-3886` and mints if `turn/start` appeared; because it never activates an Agent facade, it does not exhibit the same publication window.

### D5 — cold/live projection token namespaces alias across distinct sessions

- Fleet45 overlap: **newly observed pre-existing latent** (the same dual-counter implementation existed in fleet45/fleet48, but this lane had not previously observed the user-visible collision; classified “new” relative to fleet45 defect inventory).
- Severity: medium-high.
- Runtime reproduction at exact candidate:
  1. Host A held `wo-held-1795942579`; Host B minted replacement `session-dd8b897c-3331-4fe8-b5a2-f2f7a3b2bcee` while the first writer was held.
  2. Host A renamed the held session to `owner rename`; Host A was SIGKILLed; Host C reclaimed the held blank session.
  3. Host C `session/list` returned the minted replacement as blank with `projections.asOfSeq: -1` and outer `title: null`, but `projections.values.title: "owner rename"` — the other session's title.
- Exact evidence mechanism:
  - Browser backend cold facade tokens allocate from an independent counter starting at 1: `backend.rs:2216`, `2541`, `2642-2654`.
  - Live `SessionProjectionRuntime` tokens also allocate from 1: `session-projection/src/integration.rs:170`, `181`, `260-264`.
  - Registry cells are keyed only by the numeric token string through `ProjectionSessionView` at `u038a/mod.rs:1298-1341`; `cell_for` reuses existing cells at `u038a/mod.rs:1183-1205`.
  - Thus a cold facade for the minted session can alias the live facade cell for the held session. With an empty log, `asOfSeq` is correctly `-1`, but the aliased cell already contains the other session's title.
  - Oracle cells are keyed by `Session` object identity (`WeakMap`) and cannot alias in this way.
- Why in this lane: the defect is exposed exactly by duplicate prevention plus rename/relaunch; it misattributes ownership/title state across the original and minted replacement sessions.

## What is fixed/working at exact candidate

Runtime-confirmed:

- Same-process concurrent create duplication: pass.
- Cross-process blank-create contender receives a minted replacement rather than reusing the held id: pass.
- Foreign rename is not committed: pass.
- Owner rename persists exactly once: pass.
- Abrupt owner death releases the POSIX lock sufficiently for relaunch, and the prior blank session is reused rather than duplicated: pass.
- Held id appears once in `session/list`: pass.

Static/source-supported improvements:

- Kernel lease primitive mechanically matches the oracle closely: contention classification at `u020b/mod.rs:1076-1089`, inode/dev verification at acquisition, close/unlock-on-drop at `1105-1163`, and no later reverify/expiry before append at `1267-1289`.
- Rename sequence assignment is now authoritative under the session write lock (`append_many` committed envelopes) rather than a read-then-append provisional sequence.

## Artifact discipline

No product source was edited; no commits/pushes/PRs; no branch switches. Temporary runtime state was removed. No binaries, `node_modules`, payload caches, target dirs, or large runtime state were copied. Host logs are small text logs and local web auth tokens were redacted after copying. Artifacts are text/JSON/scripts only.
