# fleet44 `file-rwe-tools-residual` evidence

## Scope and commits

- Lane: `file-rwe-tools-residual`
- Exact candidate commit: `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1`
- Rust clone inspected read-only with `git show 2675a9da7b56bebc9de1c7531ad02a036ac1b2b1:<path>`
- TypeScript oracle clone: `/Users/devin/repos/deepseek-harness`, observed HEAD `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`
- Surface: integrated Rust/GPUI direct desktop backend `read`, `write`, and `edit` wire, events, results, presentation, and durable filesystem effects.
- No product source was edited, committed, pushed, or checked out to another branch.

## Binary freshness

`/Users/devin/dsh-fleet44-runtime/build-manifest.json` matches the exact candidate. Verification is in `binary-verification.txt`:

- manifest `built_at`: `2026-11-29T05:19:43.209565+00:00`
- `dsh` sha256: `a37345d308c8de33e8280e50be7862c7449b991772f69f7cf17903777cf1ce53`
- `dsh-gpui` sha256: `da3cb785c40331299c8a8946dd4fb9fe34004e8a8d6d500fda4733c1130b88f8`

Runtime serialization was respected: the lane never removed another owner’s `/tmp/dsh44-runtime-lock`. The first acquired launch attempt at `2026-11-29T05:33:03Z` exposed a driver setup error (`RUNTIME_DIR/package.json` missing), was terminated immediately, and the lock was released at `2026-11-29T05:33:04Z`. The driver was corrected to write the minimal runtime installation manifest required by the exact candidate. Further attempts are serialized in `runtime-launch.txt`; if no runtime JSON is present, runtime proof remained blocked by fleet lock contention and must not be inferred.

## Mechanical pass/fail matrix

| Check | Result | Evidence |
|---|---:|---|
| Base `read` model wire schema | PASS (static; read has no mutation escalation fields) | Candidate `backend.rs:1793-1800` matches oracle `read.ts:78-85`: name, description, `file_path`, `offset`, `limit`. |
| Base `write` model wire schema | PASS only for the unconfined subset | The production oracle composition is sandboxed; see RWE-08 for the missing escalation fields/policy seam. |
| Base `edit` model wire schema | PASS only for the unconfined subset | The production oracle composition is sandboxed; see RWE-08 for the missing escalation fields/policy seam. |
| Sandbox policy/escalation wire and enforcement | **FAIL** | RWE-08. |
| File-tool system-prompt guidance | **FAIL** | RWE-04. |
| Native direct registration | PASS | Candidate `backend.rs:2053-2075` registers native read/write/edit and `backend.rs:3116` installs them in production composition. Fleet40 D1 is fixed for the integrated direct backend. |
| Relative-path cwd basis | PASS | Candidate `backend.rs:1708-1713` uses `agent.header().cwd`; `fs_context` uses it at `backend.rs:1760-1763`. Fleet40 D2 is fixed for ordinary direct-backend agents. |
| Canonical structured output paths | PASS | Candidate `mod.rs:184`, `mod.rs:230`, and `window.rs:88-92` use canonical target keys. Fleet40 D4 is fixed. |
| Normal successful read/write/edit result text | PASS (static) | Candidate formatting paths mirror oracle envelopes. |
| Read byte-cap footer | **FAIL** | RWE-02. |
| Read of a file >=10 MiB | **FAIL** | RWE-01. |
| Long-line astral-boundary truncation | **FAIL** | RWE-07. |
| Durable `read` metadata | **FAIL** | RWE-03: `lang` missing. |
| Durable `write`/`edit` metadata | **FAIL** | RWE-03: computed `diffs` missing. |
| GPUI client-side card derivation shape | PASS (static) | `u127a/cards.rs` derives read/diff cards from raw args/result/meta in the same shape as oracle client models; remaining user-visible divergence is producer metadata (RWE-03). |
| Mutation ordering / freshness serialization | **FAIL** | RWE-05. |
| Session-wide observation ownership | **FAIL** | RWE-06. |
| Runtime wire/events proof | BLOCKED/INCOMPLETE unless `runtime-rwe-durable-events.json` exists | Lock-contended direct-host runtime; do not infer runtime success from static evidence. |

## Defects

### RWE-08 — critical, new: write/edit bypass the oracle sandbox policy/approval seam

The oracle production base composition mounts `@deepseek-ai/dsh-fs-sandbox` (`packages/bundle/base/cordis.patch.yml:551-554`). That backend exposes a sandbox mode (`fs-sandbox/src/index.ts:55-67`) and fences mutations (`fs-sandbox/src/index.ts:1-24`). Consequently oracle write/edit schemas advertise `sandbox_permissions` and `justification` under the confining backend (`write.ts:45-55,77-85`; `edit.ts:27-38,89-99`), resolve per-call session/approval policy, and pass it into the provider (`write.ts:113-130`; `edit.ts:120-147`).

The candidate direct backend constructs plain `LocalFileSystem` directly (`backend.rs:1766-1777`), its write/edit parameter schemas at `backend.rs:1835-1874` contain neither escalation field, and `backend.rs:1923-1931` executes `FsTool` with no policy resolution, approval, or sandbox hook. This is both a wire-schema divergence and a durable-effect policy bypass.

Reproduction: create a session in a test workspace, then invoke write/edit for a harmless probe file in the user home outside that workspace while standing mode is `workspace-write`. Oracle denies with the shared sandbox marker or requires the approved escalation flow; candidate accepts the base schema and mutates through the unfenced host filesystem. Do not execute this mutation as part of validation because it intentionally writes outside the assigned artifact/temp scope.

### RWE-01 — major, residual: large-file read hard-fails instead of streaming

Oracle `packages/fs/tool-fs/src/read.ts:17-21` sets the streaming threshold to 10 MiB and `read.ts:144-148` streams files whose size is unknown or at/above that threshold. Candidate `rust/crates/fs/tool-fs/src/units/u107a/mod.rs:156` instead reads the entire file through `read_bytes(..., caps.max_file_bytes)`, and `rust/crates/fs/fs-local/src/local.rs:370-388` returns `FS_TOO_LARGE` when the file/content exceeds the same 10 MiB limit.

Reproduction: create a UTF-8 text file of 10 MiB + 1 byte in the session cwd and invoke `read` with `offset=1`, `limit=1`. Oracle returns a bounded one-line window; candidate returns a tool error such as `... bytes exceeds the 10485760-byte limit`.

### RWE-02 — major, residual: byte-cap continuation footer is dropped before rendering

Oracle `read.ts:108-120` infers `truncatedByBytes` from the original arguments and structured result, then `read-render.ts:172-180` emits `(Output capped. Showing lines ...)`. Candidate production `window.rs:44-45,67-70` detects byte capping only in a local boolean, while the serialized `ReadResult` at `window.rs:15-20` has no `truncatedByBytes`. The direct backend reconstructs the renderer outcome with the flag defaulting false (`backend.rs:1813-1822`), and `text.rs:245-250` selects the capped footer only when that flag is true. Thus a byte-capped read is rendered as if the line count limit caused truncation.

Reproduction: create a UTF-8 file whose first selected lines exceed 50 KiB but whose total size is below 10 MiB; invoke `read` with `offset=1`, `limit=2000`. Oracle emits `(Output capped. Showing lines 1-N. Use offset=N+1 to continue.)`; candidate emits `(Showing lines 1-N of T. Use offset=N+1 to continue.)`.

### RWE-03 — major, residual/changed: durable presentation metadata omits `lang` and computed `diffs`

Oracle persists replay metadata beyond the model-facing text:

- `read.ts:122-133`: `path`, `offset`, `lines`, `totalLines`, optional `lang`
- `write.ts:104-110`: `operation`, `path`, computed `diffs` for updates
- `edit.ts:114-118`: `path`, computed `diffs`
- language hints come from `packages/util/code-language/src/index.ts:228-233`

Candidate `backend.rs:1898-1915` copies only `path`, `operation`, `offset`, `lines`, and `totalLines`; it never computes `lang` or `diffs`. The GPUI derivation (`u127a/cards.rs:153-224`) closely mirrors the oracle client, including the requirement that settled applied diffs come from `meta.diffs`; therefore the omission is decisive rather than compensated downstream. Settled edit cards disappear, update-write cards fall back to intended create-style diffs instead of actual hunks, and read cards lose syntax language.

Reproduction: update an existing file with `write` or perform a successful `edit`, then reload/replay the session. Oracle metadata contains actual hunk diffs; candidate metadata does not. Read `probe.py`; oracle metadata contains `lang: "python"`, candidate metadata does not.

### RWE-04 — major, residual: no file-tool system-prompt guidance in the direct backend

Oracle registers scope-aware guidance: `read.ts:68-76` (use `read`, not shell file-inspection commands), `write.ts:62-72` (read before overwrite/prefer edit), and `edit.ts:76-84` (read before edit). The candidate production composition passes `TurnCompositionServices::nvidia_nim_with_api_key_resolver` at `backend.rs:3123-3133`; that constructor creates `Arc::new(SystemPrompt::new())` at `composer.rs:2075-2085`, and native registration at `backend.rs:2053-2075` adds no corresponding sections. This is a model-visible wire divergence independent of schema parity.

Reproduction: inspect/log the composed system prompt for a desktop session exposing the three tools. Oracle contains the three file-tool guidance sections; candidate contains none.

### RWE-05 — major, residual: mutation serialization is per-call, not shared

Oracle `packages/fs/fs-local/src/index.ts:124-146` owns a provider-level lock map and serializes same-target mutations. `read.ts:136-137` documents that guarded mutations fail closed because the version is rechecked in-lock. Candidate `local.rs:13-18,87-91,160-166,206-212` places the mutation mutex inside each `LocalFileSystem`; `backend.rs:1766-1777` constructs a fresh `LocalFileSystem` in `native_fs_tool` for every execution, and `backend.rs:1923-1931` uses that fresh provider per call. Separate calls therefore do not share mutation serialization across executions/agents.

Reproduction: arrange overlapping writes/edits to one canonical target from concurrent agents/executions after prior observation. Oracle mutually orders freshness validation and mutation; candidate can interleave independent provider instances, weakening the fail-close stale-write guarantee even though each individual publication is atomic.

### RWE-06 — moderate, residual: observation state keyed by agent id instead of shared session

Oracle `packages/fs/fs-observation-policy/src/index.ts:21-40` keys observation state by `actor.agent.session`. Candidate `backend.rs:1732-1745` keys it by `agent.id().as_str()`. Delegated/subagent actors in one session therefore do not share observation state with the parent or each other.

Reproduction: read/observe a file in a parent agent and edit it through a subagent in the same session. Oracle recognizes the same session owner; candidate treats the actors as different owners and can produce spurious not-observed/stale behavior.

### RWE-07 — minor, residual/changed: long-line truncation corrupts an astral boundary

Oracle `read-render.ts:69-70` uses JavaScript `line.length`/`substring(0,maxLineLength)` semantics. Candidate production `window.rs:53-62` iterates UTF-16 code units but converts with `String::from_utf16_lossy`; when the 2000-unit cut lands inside an astral surrogate pair, the candidate emits U+FFFD rather than preserving the JavaScript string's exact leading units.

Reproduction: create a line whose 2000th UTF-16 code unit is the high surrogate of an astral character and invoke `read`. The truncated model-visible prefix differs.

## Fleet40 classification at exact fleet44 candidate

| Fleet40 item | Status at `2675a9d` | Note |
|---|---|---|
| D1 native file tools absent from integrated backend | **fixed** for direct desktop/GPUI backend | `backend.rs:2053-2075`, `3116`. |
| D2 wrong cwd basis | **fixed** for ordinary direct agents | `backend.rs:1708-1713`, `1760-1763`. |
| D3 missing read `lang` | **residual** | RWE-03. |
| D4 noncanonical output paths | **fixed** | `mod.rs:184,230`; `window.rs:88-92`. |
| D5 byte-cap footer/output signaling | **residual** | RWE-02. |
| D6 large-file streaming | **residual** | RWE-01. |
| D7 surrogate-boundary truncation | **residual/changed** | RWE-07. |
| D8 system-prompt guidance absent | **residual** | RWE-04. |
| R1 mutation diff metadata risk | **residual/confirmed** | RWE-03; diffs are never emitted. |
| R3 GPUI client derivation shape | **fixed in shape** | `u127a/cards.rs` mirrors raw-event derivation; missing producer metadata still causes user-visible failure. |

## Runtime limitation

Runtime proof is explicitly absent. The direct host was never driven through a model turn: the only acquired lock window ended before host readiness because the initial driver omitted the exact candidate's required immutable runtime manifest; after correction, persistent fleet lock contention prevented reacquisition. Consequently `binary_built_at` is intentionally empty in the structured result even though the manifest build timestamp was verified as `2026-11-29T05:19:43.209565+00:00`. No screenshot time exists.

## Commands and artifacts

Exact command evidence is recorded in:

- `binary-verification.txt` — manifest and sha256/mtime verification
- `runtime-launch.txt` — lock acquisition/release and launch timestamps
- `drive_desktop_host.py` — exact unary-RPC driver used for runtime attempt
- `host-stdout.log`, `host-stderr.log`, `driver-stderr.txt` — first failed host-bootstrap evidence
- `static-analysis.json` — machine-readable matrix, oracle/candidate references, defect records
- `candidate-rust_*.txt`, `oracle-*.txt` — small exact source excerpts used for comparison

Runtime temp roots matching `/tmp/dsh44-rwe-*` were removed by the driver cleanup path. No binaries, node_modules, target directories, payload caches, or large runtime state were copied into the artifact directory.
