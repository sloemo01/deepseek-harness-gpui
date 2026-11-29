# fleet45 `file-rwe-tools-residual` evidence

## Scope, commits, and verdict

- Lane: `file-rwe-tools-residual`
- Exact candidate: `94dca89161d346718661593dcac0d0b06be36273` (`devin/vm3-central6eebbc-ui-validation` / central028 integration)
- Rust clone inspected read-only with `git show 94dca89161d346718661593dcac0d0b06be36273:<path>`; no branch switch, edit, commit, push, or PR.
- TypeScript oracle: `/Users/devin/repos/deepseek-harness`, HEAD `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.
- Surface: integrated Rust/GPUI direct desktop backend `read`, `write`, and `edit` model wire, durable events, results, presentation metadata/cards, and filesystem effects.
- Verdict: **FAIL** — all eight fleet44 defects are still residual at the exact fleet45 candidate. No relevant defect was fixed; no new defect was needed to explain the evidence.

A mechanical source-identity check is decisive for the production file-tool implementation: `backend.rs`, `u107a/mod.rs`, `u107a/window.rs`, `u107a/text.rs`, `fs-local/local.rs`, `ui-tool/cards.rs`, and `composer.rs` are byte-identical between fleet44 candidate `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1` and fleet45 candidate `94dca89161d346718661593dcac0d0b06be36273` (`source-identity-fleet44-vs-candidate.txt`). The later central visual-parity merge did not change this surface. Runtime evidence below is therefore a confirmation, not a substitute for static comparison.

## Binary freshness and runtime serialization

`binary-verification.txt` records the manifest and actual hashes. `/Users/devin/dsh-fleet45-runtime/build-manifest.json` has `candidate_commit` and `validation_head` exactly `94dca89161d346718661593dcac0d0b06be36273`; both binary sha256 values matched at verification time.

- Manifest/binary build time: `2026-11-29T06:01:22.763363+00:00`
- Binary verification time: `2026-11-29T06:03:15Z`
- Runtime lock: `/tmp/dsh45-runtime-lock`, acquired only by atomic `mkdir`; owner `lane=file-rwe-tools-residual pid=36768`
- Lock acquired: `2026-11-29T06:12:19Z`; released after driver exit at `2026-11-29T06:12:59Z` (`lock-wait.log`)
- Host launch: `2026-11-29T06:12:19Z`, pid `37623`, binary `/Users/devin/dsh-fleet45-runtime/dsh`
- Host ready: `2026-11-29T06:12:45Z` at `http://127.0.0.1:52399`
- Prompt accepted: `2026-11-29T06:12:45Z`; turn settled observed: `2026-11-29T06:12:53Z`
- Screenshot time: none. This lane drove the serialized desktop-host unary RPC backend, not the GPUI window; presentation evidence is exact GPUI derivation source plus durable metadata. No `dsh-gpui` process was launched by this lane.
- Runtime temp roots matching `/tmp/dsh45-rwe-*` were removed; verified none remain.

The driver (`drive_desktop_host.py`) created bounded fixtures inside the temp workspace, including `big.txt` at 10 MiB + 1 byte and `capped.txt` with 2599 lines. It prompted the real NVIDIA NIM model to use only file tools in a fixed sequence. Runtime artifacts are `runtime-events.jsonl`, `runtime-rwe-durable-events.json`, and `runtime-analysis.json`.

## Runtime proof summary

The actual model request events prove:

- `request/header` exposes `read`, `write`, and `edit` in the direct backend tool list.
- `write` and `edit` schemas contain **no** `sandbox_permissions` or `justification` properties.
- `system/message` has `source: {"kind":"system-prompt","sections":[]}` and zero content blocks — no read/write/edit guidance reached the model.
- Seven `tool/call` and seven `tool/result` durable events occurred in order: write, read, edit, write, read, read, read.
- The final durable file effect was correct for the ordinary mutation sequence: `probe.py` contained exactly `omega\nbeta\ndelta\n`.

Focused runtime failures:

1. `read big.txt` with `offset=1,limit=1` failed with `FS_TOO_LARGE`: `10485761 bytes exceeds the 10485760-byte limit`.
2. `read capped.txt` stopped at line 1248 of 2599 because of the 50 KiB output cap, but the model-facing footer was `(Showing lines 1-1248 of 2599. Use offset=1249 to continue.)`, not the oracle's `(Output capped. ...)`.
3. Read metadata for `probe.py` contained only `path/offset/lines/totalLines`; no `lang`.
4. Write metadata contained only `path/operation`; edit metadata only `path`; neither contained computed `diffs` (not even the oracle's empty `diffs` array for create).

## Mechanical pass/fail matrix

| Check | Result | Evidence |
|---|---:|---|
| Binary manifest exact candidate and sha256/mtime | PASS | `binary-verification.txt` |
| Relevant Rust source changed since fleet44 | NO CHANGE | `source-identity-fleet44-vs-candidate.txt`: all seven production-relevant files byte-identical |
| Base `read` input wire schema | PASS | Candidate `backend.rs:1793-1800` and runtime schema match oracle `read.ts:78-85` |
| Base `write`/`edit` input wire schema, unconfined subset | PASS subset only | Candidate `backend.rs:1835-1874` matches oracle `write.ts:74-85`/`edit.ts:86-99` only after removing escalation fields; production oracle is confining |
| Sandbox policy/escalation wire and enforcement | **FAIL** | RWE-08; runtime schemas lack both escalation fields |
| File-tool system-prompt guidance | **FAIL** | RWE-04; runtime `sections:[]` |
| Native direct registration and cwd basis | PASS | `backend.rs:2053-2075`, `3116`; cwd `backend.rs:1708-1713` |
| Canonical structured output paths and before/after mutation values | PASS | `u107a/mod.rs:184,230`; oracle `mutation-result.ts:15-20` |
| Ordinary write/read/edit/overwrite sequence and durable file effect | PASS runtime | `runtime-analysis.json`; final file exactly `omega\nbeta\ndelta\n` |
| Normal successful result envelopes | PASS runtime/static | Created/updated/edit/read text matched oracle formatting shape |
| Read byte-cap footer | **FAIL** | RWE-02, runtime-confirmed |
| Read of file >=10 MiB | **FAIL** | RWE-01, runtime-confirmed |
| Long-line astral-boundary truncation | **FAIL** | RWE-07, static exact-source comparison |
| Durable `read` metadata | **FAIL** | RWE-03, runtime-confirmed missing `lang` |
| Durable `write`/`edit` metadata | **FAIL** | RWE-03, runtime-confirmed missing `diffs` |
| GPUI client-side card derivation shape | PASS static | `u127a/cards.rs:153-224` mirrors oracle `diff-card-model.ts:102-118`; `cards.rs:227-249` supports optional read `lang`. Producer metadata omission remains user-visible. |
| Mutation ordering / freshness serialization | **FAIL** | RWE-05, static exact-source comparison |
| Session-wide observation ownership | **FAIL** | RWE-06, static exact-source comparison |
| Runtime wire/events/results proof | COMPLETED | `runtime-analysis.json` |

## Defect revalidation

### RWE-08 — critical, residual: write/edit bypass the oracle sandbox policy/approval seam and omit escalation wire fields

Oracle production mounts `@deepseek-ai/dsh-fs-sandbox` (`packages/bundle/base/cordis.patch.yml:551-554`). `fs-sandbox/src/index.ts:1-24,47-67,80-88` is the confining filesystem service. Oracle write/edit therefore advertise `sandbox_permissions` and `justification` (`write.ts:45-55,77-85`; `edit.ts:26-38,86-99`), resolve policy before mutation (`write.ts:113-130`; `edit.ts:120-147`), and pass it to the provider. `tool-fs/src/sandbox.ts:60-72` owns the exact schema fields and `sandbox.ts:89-115` the approval/policy sequence.

Candidate `desktop_remote.rs:670-680` opens the direct `BrowserBackend`; the permission-presets composition only feeds the separate catalog endpoint (`desktop_remote.rs:699-706`). The backend constructs plain `LocalFileSystem` per call (`backend.rs:1766-1777`), its write/edit schemas omit both escalation fields (`backend.rs:1835-1874`), and execution invokes `FsTool` without sandbox resolution or approval (`backend.rs:1923-1931`). Runtime `request/header` confirms the missing wire fields.

Reproduction: in a `workspace-write` session rooted in a test workspace, ask write/edit to mutate a harmless probe in the user home outside that workspace. Oracle denies with the sandbox marker or requires the approved escalation flow; candidate accepts the base schema and mutates through the unfenced filesystem. This probe was not executed because it intentionally writes outside assigned artifact/temp scope.

### RWE-01 — major, residual: large-file read hard-fails instead of streaming

Oracle `read.ts:17-21` sets `STREAM_MIN_SIZE` to 10 MiB and `read.ts:144-148` uses `streamText` for large/size-unknown files. Candidate `u107a/mod.rs:156` calls `read_bytes(..., caps.max_file_bytes)`, and `fs-local/local.rs:358-389` returns `FS_TOO_LARGE` when file size exceeds the same cap.

Runtime reproduction at exact candidate: `big.txt` was 10,485,761 bytes; `read` with `offset=1,limit=1` returned `FS_TOO_LARGE` and `10485761 bytes exceeds the 10485760-byte limit`. Oracle returns a bounded one-line window.

### RWE-02 — major, residual: byte-cap continuation footer is dropped

Oracle `read.ts:108-120` infers `truncatedByBytes` and `read-render.ts:175-180` emits `(Output capped. ...)`. Candidate production `window.rs:15-20` has no `truncatedByBytes` in `ReadResult`; `window.rs:44-45,67-70` detects byte capping only in a local variable and drops it. The renderer can honor the bit (`text.rs:245-257`) but the producer never supplies it.

Runtime reproduction: `capped.txt` read stopped at 1248 lines of 2599 due to the 50 KiB output cap but emitted `(Showing lines 1-1248 of 2599. Use offset=1249 to continue.)` rather than `(Output capped. Showing lines 1-1248. Use offset=1249 to continue.)`.

### RWE-03 — major, residual: durable presentation metadata omits read `lang` and write/edit `diffs`

Oracle persists presentation metadata: read `path/offset/lines/totalLines/lang` (`read.ts:122-133`), write `operation/path/diffs` (`write.ts:104-110`), edit `path/diffs` (`edit.ts:114-118`). Candidate `backend.rs:1898-1915` copies only `path/operation/offset/lines/totalLines`.

Runtime confirmation:

- `read probe.py` meta keys: `lines,offset,path,totalLines`; no `lang` even for `.py`.
- create/update write meta keys: `operation,path`; no `diffs`.
- edit meta keys: `path`; no `diffs`.

The GPUI derivation itself closely mirrors the oracle: `u127a/cards.rs:153-224` requires settled applied diffs from `meta.diffs`, and `cards.rs:227-249` models optional read `lang`. Thus the missing producer metadata is decisive: settled edit cards disappear, update-write cards fall back to intended create-style diffs instead of actual hunks, and read cards lose syntax highlighting.

### RWE-04 — major, residual: no file-tool system-prompt guidance

Oracle registers three scope-aware sections: read (`read.ts:68-76`), write (`write.ts:62-72`), edit (`edit.ts:76-84`). Candidate production composition uses `TurnCompositionServices::nvidia_nim_with_api_key_resolver` (`backend.rs:3123-3133`); that constructor creates `Arc::new(SystemPrompt::new())` (`composer.rs:2075-2085`), while native registration (`backend.rs:2053-2075`) adds no sections. Exact grep finds no `TOOL_READ`/`TOOL_WRITE`/`TOOL_EDIT` or oracle guidance strings in the production backend/composer.

Runtime confirmation: the actual durable `system/message` event has `source.sections:[]` and zero content blocks.

### RWE-05 — major, residual: mutation serialization is per-call rather than shared

Oracle `fs-local/src/index.ts:108-146` owns a provider-level per-target promise lock map; `read.ts:136-137` documents fail-close guarded mutation semantics relying on in-lock version rechecks. Candidate `fs-local/local.rs:13-18,87-91,160-166,206-212` places the mutex inside each provider, but `backend.rs:1766-1777` constructs a fresh `LocalFileSystem` inside every execution and `backend.rs:1923-1931` uses it immediately. Separate calls/agents do not share mutation serialization.

Reproduction: overlapping writes/edits to one canonical target from concurrent agents after prior observation. Oracle mutually orders freshness validation and mutation; candidate can interleave independent provider instances.

### RWE-06 — moderate, residual: observation state keyed by agent id instead of shared session

Oracle `fs-observation-policy/src/index.ts:21-40` derives the owner as `actor.agent.session`. Candidate `backend.rs:1732-1745` keys state by `agent.id().as_str()`. Parent and subagent actors in one session therefore do not share observation state.

Reproduction: read in a parent agent, edit through a same-session subagent. Oracle treats them as one session owner; candidate produces spurious not-observed/stale behavior.

### RWE-07 — minor, residual: long-line truncation corrupts an astral boundary

Oracle `read-render.ts:69-70` uses JavaScript `length`/`substring` semantics. Candidate `window.rs:53-62` iterates UTF-16 code units but renders with `String::from_utf16_lossy`; when the 2000-unit cut lands inside an astral surrogate pair, candidate emits U+FFFD rather than the exact leading JavaScript units.

Reproduction: create a line whose 2000th UTF-16 code unit is the high surrogate of an astral character and invoke `read`.

## Fleet44 classification at exact fleet45 candidate

| Fleet44 item | fleet45 status | Evidence |
|---|---|---|
| RWE-08 sandbox bypass/escalation omission | **residual** | Static + runtime wire schema |
| RWE-01 large-file streaming | **residual** | Static + runtime `FS_TOO_LARGE` |
| RWE-02 byte-cap footer | **residual** | Static + runtime footer |
| RWE-03 metadata `lang`/`diffs` | **residual** | Static + runtime meta keys |
| RWE-04 prompt guidance | **residual** | Static + runtime empty system sections |
| RWE-05 per-call mutation serialization | **residual** | Static; source byte-identical |
| RWE-06 agent-id observation ownership | **residual** | Static; source byte-identical |
| RWE-07 astral truncation | **residual** | Static; source byte-identical |
| Fixed fleet44 items | none | No relevant fleet44 defect is fixed |
| New fleet45 defects | none reported | Runtime/static evidence is explained by the eight residuals |

## Artifact index

- `result.json` — machine-readable lane result
- `static-analysis.json` — pass/fail matrix, exact oracle/candidate references, defect records
- `runtime-analysis.json` — runtime wire/event/result extraction and focused findings
- `runtime-events.jsonl` — serialized host launch/control/session-page log
- `runtime-rwe-durable-events.json` — compact durable session event rows after turn end
- `oracle-file-tools-excerpts.txt`, `candidate-file-tools-excerpts.txt`, `candidate-desktop-remote-excerpt.txt` — exact source excerpts with line numbers
- `source-identity-fleet44-vs-candidate.txt` — byte identity proof for relevant files
- `binary-verification.txt` — manifest, sha256, mtime verification
- `commands.log` — command families used
- `run_locked.sh`, `drive_desktop_host.py`, `lock-wait.log`, `host-stderr.log`, `host-stdout.log`, `driver-stdout.txt`, `driver-stderr.txt` — runtime serialization/execution evidence

No binaries, node_modules, payload caches, target directories, or large runtime state were copied. The artifact tree is about 796 KiB.
