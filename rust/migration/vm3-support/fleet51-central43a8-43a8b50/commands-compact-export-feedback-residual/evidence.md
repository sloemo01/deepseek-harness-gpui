# fleet51 commands/compact/export/feedback residual validation

Lane: `commands-compact-export-feedback-residual`  
Candidate: `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0`  
Oracle checkout: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` (`/Users/devin/repos/deepseek-harness`)  
Generated: 2026-11-29T09:43Z after the serialized fresh-runtime archive probe.

## Runtime freshness and serialization

- Manifest: `/Users/devin/dsh-fleet51-runtime/build-manifest.json`, copied small text to `build-manifest-copy.json`.
- Manifest candidate: `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0`; built at `2026-11-29T09:24:01.185045+00:00`.
- Verified before launch (`binary-verification.txt`): `dsh` sha256 `be62aee2580458e204500ab219d94e7d59dcc6fd544984ff34e035013b6ecea3`, size 58126752, mtime 2026-11-29T09:24:01 local; `dsh-gpui` sha256 `cf5f032354012adb096204fa55e91c0b5eb1c6f6888c5e52fa1d6a26abd49a67`, size 59335840, same mtime.
- Runtime worktree `/Users/devin/dsh-central-baea` HEAD exactly matches the candidate.
- `/tmp/dsh51-runtime-lock` was not stolen. Initial acquisition at 09:25:28Z found another lane's lock. The final archive-probe run acquired it by atomic `mkdir` at 2026-11-29T09:41:01Z as owner pid 1366, held it through launch/measurement/shutdown, and released it at 09:41:16Z (`lock.log`). An immediately preceding identical run at 09:34:51Z/09:35:04Z confirmed the same command and private-cookie statuses.
- Fresh runtime executed: binary launched at 2026-11-29T09:41:01.545720Z, ready at 09:41:14.092548Z, measurements at 09:41:14Z, shutdown returncode 0. No GUI screenshot was taken because this was HTTP/Remote backend validation with no pixel surface; `screenshot_time` is null.
- Runtime used a lane-private temporary `DSH_HOME` to avoid cross-lane payload-cache invalidation. Successful runs deleted their temp trees; `/tmp/dsh51-cef-residual-*` is absent after cleanup.
- Runtime evidence: `session/create` returned HTTP 200. Every `commands/execute` case (`/compact`, `/export`, `/export anywhere`, empty/text `/feedback`, and unmatched input) returned HTTP 404 `not found`; zero feedback, `command/run`, or `command/done` events existed. Export HEAD and GET with the private `dsh-desktop-session` cookie both returned 401 `unauthorized` and no ZIP bytes. See `runtime-summary.json`, `runtime-command-analysis.json`, per-case `cef51-*-response.json`, and `runtime-interpretation.json`.
- Independent archive-route probe: the child process printed a one-time browser launch token; the harness exchanged it locally for the ordinary signed web-owner cookie (token and cookie redacted/not persisted), receiving HTTP 303. With that valid signed owner credential, HEAD and GET `/api/session.export?...includeDescendants=true` both returned HTTP 500. GET body length was 48 bytes and text exactly `session log export failed to read the stored log`; there was no ZIP magic and no entries. This proves the legacy export route is active but nonfunctional before archive generation. It is independent evidence for CEF51-07, while the 401 private-desktop-cookie probe remains the CEF51-08 evidence (`authenticated-export-archive-observation.json`).
- Runtime host log confirms the production legacy export module was active (`plugin session-log-download ... running legacy module`) and that compact registration reached the boot-side mirror (`command "compact" is already registered` during duplicate preset activation). A separate exact-candidate catalog-lane runtime copied as `cross-lane-commands-list-response.json` shows `commands/list` HTTP 200 with an empty array, consistent with the backend/boot registry split; that cross-lane file is corroborating evidence only, not the basis for command execution conclusions.

## Method

Candidate facts use read-only `git show` / `git grep` at exact commit `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0`; exact commands are in `commands.log`. Small numbered excerpts are under `excerpts/` with hashes in `excerpts-sha256.txt`. Oracle facts use the TypeScript oracle checkout at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`. Mechanical fleet50-to-candidate comparisons are in `static-analysis.json`; the relevant backend command-registry, GPUI unmatched-command, and fixed-JSON download blocks are byte-identical even where surrounding files changed.

## Central finding

The candidate still has a split-brain command plane:

1. `rust/apps/web/src/backend.rs:2219-2223` declares a backend-owned command registry; `:2546` constructs it with `CommandRuntime::new()`, and `:5082-5090` serves `commands/list` from exactly that registry.
2. `rust/crates/boot/app-boot/src/units/u093a/factories.rs:982-1014` constructs a **different** boot-profile `CommandRuntime`, provides it as the Cordis `commands` service, and mirrors legacy JS command registrations into that separate registry.
3. `rust/apps/dsh/src/desktop_remote.rs:806-823` registers only endpoints present in dispatcher inventory. Exact grep found no production `commands/execute` implementation.
4. The exact candidate's own validation contract states this directly: `rust/migration/validation/gpui-desktop-backend-contract.md:35` says `commands/execute` is consumed but **not composed**, and `:65` records GPUI-BC-004 as the requirement to compose a real production `CommandAgent` adapter.

Oracle authority: `packages/interaction/commands/src/index.ts:314-320` exposes `@Remote list`; `:360-430` exposes `@Remote execute` with admission misses returning `undefined`, durable `command/run`/`command/done`, attachment admission, and handler settlement.

Therefore every slash-command execution surface in this lane fails before command-specific behavior is reached. Central43a8 did add substantial session command-plane/backend work elsewhere, but those additions are prompt/selectModel/fork plumbing (`SessionCommandServing`), not the oracle slash-command `commands/execute` seam.

## Defects

See `defects.json` for machine-readable reproduction steps, classifications, oracle references, and exact candidate references. Summary:

1. **CEF51-01 critical/residual** — `commands/execute` is not composed and the two command registries are disconnected.
2. **CEF51-02 major/residual-changed** — `/compact` cannot reach the live compaction seam through the hollow legacy mirror.
3. **CEF51-03 major/residual-changed** — `/feedback` cannot append `feedback/record` through the hollow mirrored Session.
4. **CEF51-04 major/residual** — detached/no-input unmatched admission remains silent in GPUI (`Ok(false)` discarded).
5. **CEF51-05 major/residual** — successful `/export` has no GPUI download/modal hook.
6. **CEF51-06 major/residual** — session-menu download writes fixed JSON instead of the oracle ZIP flow.
7. **CEF51-07 major/residual-changed** — the active hybrid export archive route fails before ZIP generation because native persistence/session stores are unprojected or methodless placeholders, and response streams are fully buffered, losing oracle bounded streaming/backpressure.
8. **CEF51-08 major/residual** — desktop-owner authentication remains uncomposed for the private `dsh-desktop-session` credential used by GPUI.

## Fleet45/fleet50 overlap classification

- Fleet45 direct `rust/apps/web/src/command_handlers.rs` defects are **stale as exact implementation evidence** because that direct implementation has been deleted. They are not fixed: the replacement command plane still fails execution (CEF51-01) and compact/feedback remain non-oracle through the hybrid mirror (CEF51-02/03).
- Fleet45 CEF-03/04/05 remain **residual** as CEF51-04/05/06; relevant GPUI blocks are byte-identical to fleet50 and semantically unchanged at candidate.
- Fleet45 CEF-06 (inactive Rust-native archive port) is **stale/superseded** as the primary production explanation. The production legacy export module is admitted and reaches the oracle handler, but fresh runtime returns 500 before ZIP generation; CEF51-07 owns the current hybrid service/streaming defect.
- Fleet45 CEF-07 export authentication remains **residual** as CEF51-08. Central43a8 has token authentication, but exact grep finds no desktop authentication composition and the private desktop cookie is not a token-auth cookie.
- Fleet50 CEF50-01 through CEF50-08 all remain relevant. Most supporting files are byte-identical to fleet50; `backend.rs`, `main.rs`, and `session.rs` changed elsewhere, but the extracted relevant blocks are byte-identical (`static-analysis.json`).

## Related observation, not counted as a lane defect

`rust/apps/dsh-gpui/src/main.rs:20384-20394` implements the session-header Feedback row by opening the GitHub issues URL externally rather than the composed oracle `feedbackUi` surface (`packages/session-query/session-log-export/src/client/index.ts:73-80`). This belongs to a broader session-menu/feedback-ui lane and is not included in `defect_count` here.

## Pass/fail matrix

Machine-readable matrix: `pass-fail-matrix.json`, finalized after the lock-serialized fresh-runtime run.

## Artifact discipline and cleanup

Only small text/JSON excerpts and logs are written in this lane directory. No binaries, `node_modules`, payload caches, `.tmp` extraction trees, target directories, or large runtime state are copied. No product source was edited; no commit, push, PR, branch switch, worktree, cargo build, dependency install, or broad test suite was performed. The runtime script uses a lane-private temporary Harness home to avoid cross-lane payload-cache invalidation and deletes that whole temporary tree in `finally`; only truncated stdout/stderr text logs are retained.
