# fleet60 sync-session-multiclient-residual evidence

- Lane: `sync-session-multiclient-residual`
- Exact candidate: `d6e23593aa48c69ef4e823a842eaddb61d2ad200` (`git show` object reads only; no mutable parent-checkout source facts)
- Prior complete baseline: fleet58 candidate `725e33f29b3c3e336fa9aade145c7de68d95701b`, used only as prior evidence
- TypeScript oracle: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`
- Verdict: **fail — 3 residual defects** (`SMC-003`, `SMC-004`, owner-bypass part of `SMC-008`); no new lane defect found in post-fleet58 changes.

## Runtime freshness and serialization

Manifest `/Users/devin/dsh-fleet60-runtime/build-manifest.json` names candidate `d6e23593aa48c69ef4e823a842eaddb61d2ad200` and build time `2026-11-29T15:20:18.665153+00:00`. Final runtime used `/Users/devin/dsh-fleet60-runtime/dsh`:

- sha256 `39d7ac0d09629d5f2720aa41f64630f1223db53579f93c904d6fe260a940b35a` — exact manifest match
- size `62089168` — exact manifest match
- mtime `2026-11-29T15:20:18.515532Z` — exact manifest match
- prelaunch verification completed before the `15:50:08Z` attempt-preservation checkpoint and final `15:50:18Z` lock acquisition (`binary-prelaunch-verification.txt`); consolidated comparison is `binary-verification.json`

The cargo target artifact `/tmp/dshcentralrel-target/release/dsh` has the same sha256/size but its mtime is the original build-output time; it was used only in preserved attempt3. The final measurement used the runtime copy whose sha256, size, and mtime all match the manifest.

Runtime serialization used atomic `mkdir /tmp/dsh60-runtime-lock`; no other lane's lock was removed or stolen. Final measurement:

- lock acquired: `2026-11-29T15:50:18Z`, owner pid `60936`
- first Host launched: `2026-11-29T15:50:18Z`, ready `2026-11-29T15:50:20Z`
- second Host launched after restart: `2026-11-29T15:50:44Z`, ready/finished `2026-11-29T15:50:46Z`
- lock released: `2026-11-29T15:50:46Z`
- temporary root `/tmp/fleet60-sync-session-multiclient-residual-runtime` was removed; no lane process tree remained
- no screenshot exists because this was a headless desktop-host websocket/unary measurement, not GUI/browser driving

Runtime infrastructure note: attempt1 timed out behind a stale shared legacy-payload `.materialize.lock`; attempt2 exposed a poisoned shared `a924e80bb3dd1f462d2c45c3/.dsh-payload-complete.json` whose package paths pointed at deleted fleet58 `/tmp` state. Those failed/invalid attempts are preserved separately. The final probe kept the large payload cache shared by symlink but made the payload root lane-local and rewrote only the tiny completion-marker paths into that lane-local root. Product source and shared cache were not edited.

## Runtime measurements at exact candidate binary

`runtime-result.json` is the raw final measurement; `runtime-analysis.json` is the corrected interpretation.

Passing measurements:

1. Two `session/control` clients both received `baseline`.
2. Two `session/follow` clients both received `snapshot`.
3. `session/rename` to `sync probe title` committed at seq 3; each follow client received exactly one `session/title` event, both at seq 3.
4. Control projection frames after rename and prompt stayed on session `smc-a-1795967420`; zero wrong-session frames were observed.
5. Two concurrent duplicate `requestId` prompt calls both returned `{accepted:true}`. Durable inspection found one distinct logical user message id `b1a32281-6567-4dd9-866c-ffa6cfbe2be9`. The raw count of two request-id occurrences is a lifecycle artifact: the same message appears in `agent/inbox/spliced` at seq 4 and materializes as `user/message` at seq 9.
6. Malformed rename input containing terminal control, bidi, whitespace, and invisible characters returned the oracle-normalized title `evil title` at seq 3.
7. After Host restart, cold session B retained `title=null` and canonical `/private/tmp/.../work-b`; it did not inherit live session A's title or cwd. The raw probe's `/tmp` vs `/private/tmp` boolean is a macOS canonicalization artifact.

The model turn ended without assistant content because the copied profile had no API key and the known `INVALID_RETRY_POLICY` profile issue (`retryPolicy: unknown key "initialDelayMs"`). This did not affect the completed admission/event/title/projection measurements above and is outside the counted lane defects.

## Post-fleet58 exact-change review

Commits in `725e33f2..d6e23593` are listed in `fleet58-to-candidate-commits.txt`. Implicated changed paths and exact diff are in `fleet58-to-candidate-name-status.txt` and `implicated-files-fleet58-to-candidate.diff`.

Mechanical comparison (`function-body-comparison.json`) shows all lane-critical bodies are byte-identical to fleet58:

- `backend.rs`: `forward_live_session_events`, `observe_live_session`, `session_rename`, `session_projections`, `session_prompt`, `session_events`, `session_follow`, `session_control_stream`, `projection_facade`, `projection_hints_for_session`
- `main.rs`: `install_session_runtime`, `apply_window_update`
- `manager.rs`: `handle_connected`, `build_list_snapshot`
- `projections.rs`: `clear`
- `session-title`: `rename`

The post-fleet58 `backend.rs` diff is settings-test-only; `main.rs` changes are Browser storage/appearance/workspace test surface; `composer.rs` adds one `scope_key` field to `JsPreStepInvocation`. None repairs the three residual synchronization defects and no new lane defect was found.

## Residual defects

### SMC-003 — Native follow has no carrier-loss supervision/failure callback, and explicit restart is poisoned

Classification: **fleet45 residual**, confirmed static at exact candidate. Severity: major.

Oracle evidence:

- `packages/api/gateway/src/client/remote-stream.ts:34-69` reopens logical streams across physical carrier generations; restart aborts only the current generation.
- `packages/api/gateway/src/client/journal-stream.ts:222-225` exposes restart.
- `packages/api/session-controller/src/client/sessions/session.ts:755-763` wires the failure callback.

Exact candidate evidence:

- Production startup constructs native remotes, `ClientSessions`, and starts `NativeSessionControl` at `rust/apps/dsh-gpui/src/main.rs:21629-21634`.
- `rust/apps/dsh-gpui/src/remote.rs:687-698` stores `failed: StreamFailureListener`, and `remote.rs:948-956` passes it through the factory, but exact-candidate search finds zero `(self.failed)` invocations (`static-results.json`).
- `remote.rs:857-864` treats carrier disconnect as terminal.
- `remote.rs:870-888` spawns one follow task with no outer reconnecting generation.
- `remote.rs:900-927` restart sends true on the immutable shared stop channel at line 903, creates then discards a fresh channel at lines 904-909, and passes `self.stop.subscribe()` to the replacement at line 916; the replacement starts with stop=true.
- Restart is reachable from `rust/crates/api/session-controller/src/units/u003/session.rs:824` and `1313`.

Reproduction: open a native desktop session follow, drop/restart the Host websocket carrier, then commit events from web. No supervisor reopens the logical stream or invokes the failure callback. Trigger journal restart through older-page invalidation or assistant rebaseline; the replacement inherits the already-true stop token and discards its opening snapshot.

Impact: native desktop silently stops receiving durable/session events while web clients continue; explicit recovery cannot consume a fresh opening snapshot.

### SMC-004 — Control reconnect holds the non-reentrant manager mutex across synchronous projection-clear listeners

Classification: **fleet45 residual**, confirmed static at exact candidate. Severity: critical.

Oracle evidence: `packages/api/session-controller/src/client/sessions/manager.ts:737-751` clears/reloads state in JavaScript without a non-reentrant mutex held across callbacks.

Exact candidate evidence chain:

- `rust/apps/dsh-gpui/src/remote.rs:1689-1704` runs an outer control reconnect loop; `remote.rs:1733-1737` calls `sessions.handle_connected()` before consuming the opening baseline (the SMC-005 ordering fix).
- `rust/crates/api/session-controller/src/units/u003/manager.rs:880-910` `handle_connected` holds the `ManagerState` `MutexGuard` while calling `store.clear` at line 884.
- `u003/projections.rs:222-243` `clear` synchronously invokes listeners after rows are removed.
- `manager.rs:396-412` the projection-store listener calls `manager.mark_dirty`; `manager.rs:150-162` `mark_dirty` synchronously invokes manager listeners.
- `u003/service.rs:310-313` shipped `ClientSessions` subscribes `project_list`; `service.rs:768-770` `project_list` calls `manager.list_snapshot`.
- `manager.rs:717-731` `list_snapshot` rebuilds through `build_list_snapshot` after `mark_dirty` clears the cache; `manager.rs:909-910` reenters the same non-reentrant state mutex.

Reproduction: populate at least one projection key in native desktop, drop the control websocket, and let reconnect call `handle_connected`. The first `store.clear` publishes synchronously; the shipped listener chain reenters manager state before the guard is released and deadlocks the control task.

Impact: desktop session control/projection synchronization can freeze permanently on reconnect while web clients continue.

### SMC-008 — `session/rename` is normalized but still bypasses the composed session-title service owner

Classification: **fleet45 residual**, confirmed static at exact candidate. Severity: major. The normalization/invalid-title subcheck is fixed and passed runtime; the ownership/supersession bypass remains.

Oracle evidence:

- `packages/api/session-controller/src/commands.ts:197-221` delegates rename to `sessionTitle`.
- `packages/session/session-title/src/index.ts:398-429` verifies exact live-session ownership, normalizes, supersedes in-flight automatic generation, and appends through the owner.
- `packages/session/session-title/src/normalize.ts:21-31,53-61` defines normalization.

Exact candidate evidence:

- `rust/apps/web/src/backend.rs:5878-5885` binds the shipped Remote endpoint directly to `backend.session_rename`.
- `backend.rs:4570-4601` normalizes and directly `append_events` at lines 4592-4594; extracted body inspection finds no `ServiceTitleFacade`/`SessionTitleService`/`titles.rename` use.
- The owner is composed and active: `backend.rs:2665-2673` constructs `ServiceTitleFacade`; `backend.rs:2724-2738` passes `Some(titles)` into command-plane services; `title_plane.rs:498-557` registers title drivers.
- `rust/crates/api/session-controller/src/units/u002/commands.rs:397-413` delegates through `titles.rename`; `title_plane.rs:572-594` implements the facade using `SessionTitleService.rename`.
- `SessionTitleService.rename` at `rust/crates/session/session-title/src/units/u037c/mod.rs:432-458` checks live ownership and calls supersede; supersede aborts active provider work at `mod.rs:582-600`. The direct Host path performs neither.

Reproduction: start automatic provider title generation for a first prompt, then rename the session while generation is in flight through `session/rename`. Because the shipped endpoint appends directly instead of calling `SessionTitleService.rename`, the active provider revision is not aborted or made stale and may append its generated title after the user-pinned rename.

Impact: a user-pinned title can be overwritten by stale automatic generation; rename ownership semantics differ between web/desktop Host and the oracle command plane.

## Fixed/passing scope rechecked at d6e23593

- **SMC-001 fixed**: object-guarded live observer (`backend.rs:3146-3164`), no manual echo of provisional inputs (`3438-3442`), subscription/binding before opening read (`4794-4809`), lagged broadcast fails stream (`4947-4965`).
- **SMC-002 fixed**: shared `allocate_facade_token` (`integration.rs:193-195`), live attach line 265, backend cold facade line 3006, no independent backend counter; runtime cold/live projection restart passed.
- **SMC-005 fixed**: reconnecting control generation (`remote.rs:1689-1704`) calls `handle_connected` before baseline (`1733-1737`). The separate mutex reentry defect remains SMC-004.
- **SMC-006 fixed**: Host registers unary `session/events` (`backend.rs:5898`) and native pager consumes it (`remote.rs:100,735`); runtime durable page read succeeded.
- **SMC-007 fixed**: title and titleInput registration (`title_plane.rs:503-508`) and composed owner (`backend.rs:2665,2737`).
- **SMC-008 normalization subcheck fixed**: runtime malformed input returned `evil title`; invalid-empty shape remains in `backend.rs:4575-4581`.
- **Fleet45 overlap classification**: fixed items above remain fixed; SMC-003/SMC-004/SMC-008 owner bypass are residual; no stale or new lane defects.

## Artifact index

Key files:

- `result.json` — machine-readable verdict, defects, matrix, runtime state
- `static-results.json` — exact-candidate facts, blob comparisons, oracle anchors, verdicts
- `function-body-comparison.json` — byte-level fleet58-to-candidate lane-function comparison
- `candidate-static-excerpts.txt` and `supplementary-exact-excerpts.txt` — line-numbered exact-candidate excerpts
- `oracle-excerpts.txt` and `oracle-file-hashes.json` — oracle evidence at `4b399c39`
- `fleet58-to-candidate-name-status.txt`, `fleet58-to-candidate-commits.txt`, `implicated-files-fleet58-to-candidate.diff` — exact incremental-change review
- `binary-verification.json` — sha256/size/mtime evidence
- `runtime-result.json` and `runtime-analysis.json` — final valid runtime measurement
- `runtime-result-attempt1.json`, `runtime-result-attempt2-poisoned-cache.json`, `runtime-result-attempt3-valid-target-hash.json` — preserved attempts/corroboration
- `desktop-host-1.stderr.log`, `desktop-host-2.stderr.log` — final Host logs
- `runtime-lock-status.txt`, `runtime-lock-observations.json`, `runtime-launch-invocation.txt` — serialization evidence
- `commands.txt` — command record
