# fleet50 `sync-session-multiclient-residual` evidence

Lane: `sync-session-multiclient-residual`  
Candidate: `2af33fae601a4cfcadca2582fa313f4737286564`  
Oracle checkout HEAD used for line references: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Verdict: **fail — 4 residual/changed defects**

This is a revalidation at the exact candidate. It does not copy fleet45 conclusions. Static facts were extracted with `git show 2af33fae601a4cfcadca2582fa313f4737286564:<path>` and blob comparisons are recorded in `static-results.json`; the mutable parent checkout HEAD at the time of validation was `57a22bc1c9747bb065bf72aa8a7435697f503641` and was not used as the candidate source.

## Runtime freshness and serialization

Final runtime manifest/binary facts are in `binary-verification.json` and `build-manifest.json`:

- manifest `candidate_commit`: `2af33fae601a4cfcadca2582fa313f4737286564`
- manifest `built_at`: `2026-11-29T08:54:13.563823+00:00`
- verification time: `2026-11-29T08:54:56.586485+00:00`
- `/Users/devin/dsh-fleet50-runtime/dsh`
  - sha256 `d2f7da81d0f264f50e8178990d841dba2b2f0a37f4696bedb2e5aa564042a370`
  - size `57361360`
  - mtime `2026-11-29T08:54:13.434853+00:00`
- `/Users/devin/dsh-fleet50-runtime/dsh-gpui`
  - sha256 `80f54590a62bf7b1de56a4bc7c7ec55eb0a0d49597e6c73cc76faaa569e3f08f`
  - size `59251584`
  - mtime `2026-11-29T08:54:13.474275+00:00`
- runtime checkout HEAD: exact candidate (`runtime-checkout-head.txt`)

Runtime serialization:

- lock path: `/tmp/dsh50-runtime-lock`
- acquired by this lane: `2026-11-29T08:55:34Z`, pid `51375`
- first host launch: `2026-11-29T08:55:34Z`; ready `2026-11-29T08:55:52Z`
- runtime probe finished: `2026-11-29T08:56:19Z`
- lock released: `2026-11-29T08:56:19Z`
- no GUI screenshot was taken because this lane is a Host API/websocket synchronization probe; screenshot time is not applicable
- temporary runtime root `/tmp/sync-session-multiclient-residual-f50-runtime` was removed after the probe

Manifest-history note: the fleet50 manifest was initially absent during static comparison. This lane briefly materialized hard links plus a manifest from the already completed exact-commit external cargo build, but did **not** launch any binary from that interim state. An official copier then replaced `/Users/devin/dsh-fleet50-runtime`; the final launch occurred only after the final manifest was reverified. The binary sha256 values were identical across the interim and final states. This is recorded transparently in `commands.txt`; no binary was copied into the artifact directory.

## Exact commands / scripts

The command transcript is in `commands.txt`. The substantive validation commands were:

```sh
git -C /Users/devin/repos/deepseek-harness-gpui show --no-patch 2af33fae601a4cfcadca2582fa313f4737286564
# exact-source extraction/comparison script; outputs static-results.json,
# candidate-static-excerpts.txt, oracle-excerpts.txt
python3 verify_binary.py
python3 run_runtime_locked.py   # mkdir lock owner; runs runtime_validate.py only while owned
python3 interpret_runtime.py
# artifact-only canonicalization correction for macOS /tmp -> /private/tmp path comparison
```

No product source was edited, no commit/push/PR was made, no cargo build/test/install was run by this lane, and no worktree/branch switch was performed.

## Runtime pass evidence

Machine-readable runtime output: `runtime-result.json`; derived summary: `runtime-interpretation.json`.

Runtime probe shape:

1. launched isolated `dsh desktop-host` against `/Users/devin/dsh-central-baea` under the lane lock;
2. created sessions `smc-a-1795942552`, `smc-b-1795942552`, `smc-c-1795942552`;
3. opened two websocket `session/control` clients and two websocket `session/follow` clients;
4. renamed A, concurrently submitted the same prompt request id twice, read durable `session/events`, tested malformed rename normalization on C;
5. restarted the Host on the same profile/persistence root and tested cold projection ownership.

Passing runtime facts:

- both control clients opened with `baseline`; both follow clients opened with `snapshot`;
- rename of A returned `{title:"sync probe title",seq:0}`;
- each follow client received exactly one `session/title` event and both had seq `[0]` (`rename_exactly_once_each=true`);
- after rename, control client 1 had `correct_session_frames=1`, `wrong_session_frames=0`;
- after prompt, control client 1 had `correct_session_frames=6`, `wrong_session_frames=0`;
- two concurrent prompt calls both returned accepted, but durable history had one distinct user-message id `1ef9441a-88b8-4813-8587-11662ad80ea4`; the request id appears once in `agent/inbox/spliced` and once in `user/message`, which is expected because those are two different durable event types for one logical admitted prompt;
- unary `session/events` returned 11 durable records;
- malformed rename input containing ANSI escape/control, whitespace, newline/tab, and invisible bidi text returned oracle-normalized `"evil title"`, not the raw input;
- websocket error lists for all four streams were empty.

## Runtime-confirmed defect: SMC-002 cold/live projection alias

Initial B projection before restart was empty and owned by B:

- `title: null`
- `sessionStats.turns: 0`
- `turnOutline: []`
- `workingDirectory: /private/tmp/sync-session-multiclient-residual-f50-runtime/work-b`

After Host restart, A was renamed to `"collision owner title"` and became the first live projection attachment. A subsequent `session/projections` read for non-activated B returned A state:

- `title: "collision owner title"`
- canonical working directory `/private/tmp/sync-session-multiclient-residual-f50-runtime/work-a`
- `sessionStats.turns: 1`
- `turnOutline[0].prompt: "sync duplicate probe"`
- A model/token/session-list metadata

`runtime-interpretation.json` includes `canonical_working_directory_inherits_live_a=true` and `canonical_working_directory_matches_b=false`. The raw script boolean for working directory initially used uncanonicalized `/tmp` text; macOS resolves `/tmp` to `/private/tmp`, so the canonical comparison is the correct interpretation. Title and turn/state inheritance are independent of path canonicalization.

Static exact-candidate mechanism:

- live allocator: `rust/crates/session/session-projection/src/integration.rs:181` initializes `next_token` at 1; `:260` fetch-adds it on attach;
- backend cold allocator: `rust/apps/web/src/backend.rs:2541` initializes `next_projection_token` at 1; `:2647` fetch-adds it;
- registry key: `rust/crates/session/session-projection/src/units/u038a/mod.rs:1302` uses only `session.token().to_string()` as the cell key;
- backend live preference: `rust/apps/web/src/backend.rs:2682-2685` uses a live facade only if one exists; otherwise cold backend facades are created.

Oracle projection publication/session ownership references:

- `packages/api/session-controller/src/control.ts:22-29`
- `packages/api/session-controller/src/control.ts:55-79`

Classification: **residual-changed**. Ordinary same-process live projection wrong-label behavior from fleet45 is fixed (runtime correct=6 wrong=0 after prompt), but the independent numeric token spaces still collide after restart and now produce a directly observed cold-session inheritance of live-session state.

## Static residual defects

### SMC-003 — native follow carrier-loss supervision

Exact candidate facts:

- `rust/apps/dsh-gpui/src/remote.rs:683-698` defines/stores `failed: StreamFailureListener`;
- `rust/apps/dsh-gpui/src/remote.rs:870-875` spawns one follow task;
- `rust/apps/dsh-gpui/src/remote.rs:857-859` returns `gateway/internal` when the carrier disconnects;
- exact-source extraction found no invocation of the stored `self.failed` listener;
- `rust/apps/dsh-gpui/src/remote.rs:900-916` `restart()` sends `true` to `self.stop`, creates a fresh channel, drops it, and then passes `self.stop.subscribe()`—a subscription to the already-true channel—to the replacement generation.

Oracle refs:

- `packages/api/gateway/src/client/remote-stream.ts:34-69` and `:98-151` reconnecting carrier supervision;
- `packages/api/gateway/src/client/journal-stream.ts:222-225` restart delegation;
- `packages/api/session-controller/src/client/sessions/session.ts:748-775` failure callback wiring.

Classification: **residual**. Native follow can stop receiving cross-client events after carrier loss rather than replacing its logical generation oracle-style.

### SMC-004 — native control reconnect mutex reentry/deadlock

Exact candidate facts:

- `rust/crates/api/session-controller/src/units/u003/manager.rs:396-407` registers a projection-store listener that calls `manager.lock()`;
- `rust/crates/api/session-controller/src/units/u003/manager.rs:880-884` `handle_connected` holds the same non-reentrant manager mutex while iterating stores and calling `store.clear()`;
- `rust/crates/api/session-controller/src/units/u003/projections.rs:222-230` `clear()` synchronously invokes `changed` listeners for keys.

Oracle ref: `packages/api/session-controller/src/client/sessions/manager.ts:731-751` performs reconnect clear/reload without a non-reentrant manager mutex reentry cycle.

Classification: **residual**.

### SMC-008 — rename owner bypass despite fixed normalization

Runtime normalization now passes: malformed control/invisible/multiline input returns `"evil title"`.

Exact candidate ownership defect:

- `rust/apps/web/src/backend.rs:4041-4072` normalizes and then directly `append_events()` a `session/title` item;
- `rust/apps/web/src/backend.rs:5100-5106` registers that direct endpoint;
- the correct owner path exists at `rust/crates/api/session-controller/src/units/u002/commands.rs:396-403`, where command-plane rename delegates to `titles.rename(...)`;
- `rust/crates/session/session-title/src/units/u037c/mod.rs:444-454` service rename normalizes, calls `supersede()` for automatic generation, then appends the user title.

Oracle refs:

- `packages/api/session-controller/src/commands.ts:18-42`;
- `packages/session/session-title/src/index.ts:409-429`;
- `packages/session/session-title/src/normalize.ts:21-31`, `:53-61`.

Classification: **residual-changed**. Raw unnormalized titles are fixed, but service-owner supersession is still bypassed, so a racing automatic title generation can overwrite a user rename.

## Fleet45 overlap matrix

| ID / check | candidate result | classification | evidence |
|---|---:|---|---|
| SMC-001 duplicate live follow events / gap handling | pass | fixed | one `session/title` seq 0 on each follow client; observer-only append publication at `backend.rs:2918-2953`; subscribe-before-opening-read at `backend.rs:4265-4268` |
| duplicate prompt requestId | pass | pass | one distinct durable logical user-message id |
| multi-client control/follow open | pass | pass | two baselines, two snapshots |
| SMC-002 same-process projection labels | pass | fixed/changed | rename correct=1 wrong=0; prompt correct=6 wrong=0 |
| SMC-002 cold/live token ownership after restart | fail | residual-changed | B projection inherits A title/workdir/turn state |
| SMC-003 native follow supervision | fail | residual | static exact-source comparison |
| SMC-004 native control reconnect deadlock | fail | residual | static exact-source lock reentry chain |
| SMC-005 native event/control reconnect repair | pass | fixed | static generation-chain repair present; SMC-004 remains separate |
| SMC-006 unary `session/events` | pass | fixed | runtime endpoint returned 11 durable records |
| SMC-007 title projections registered/published | pass | fixed | rename produced one correct projection frame on each control client |
| SMC-008 rename normalization | pass | fixed portion | malformed input normalized to oracle text |
| SMC-008 rename owner/supersession | fail | residual-changed | direct endpoint bypasses `SessionTitleService.rename`/`supersede` |

No fleet45 overlap is classified merely stale, and no new independent defect is counted.

## Artifact inventory

- `result.json` — final machine-readable verdict and defect list
- `static-results.json` — exact blob comparison, extracted source facts, oracle refs
- `candidate-static-excerpts.txt` — exact candidate excerpts
- `oracle-excerpts.txt` — oracle excerpts
- `runtime-result.json` — raw runtime API/websocket evidence
- `runtime-interpretation.json` — derived runtime facts including canonical path correction
- `binary-verification.json`, `build-manifest.json`, `binary-sha256.txt`, `binary-stat.txt` — freshness evidence
- `runtime-lock-status.txt` — lock acquisition/release timestamps
- `desktop-host.stderr.log` — small Host log copied before temp cleanup
- `commands.txt`, `manifest-poll.jsonl` — command/poll evidence

No binaries, `node_modules`, payload caches, target directories, extraction trees, or large runtime state are in this artifact directory.
