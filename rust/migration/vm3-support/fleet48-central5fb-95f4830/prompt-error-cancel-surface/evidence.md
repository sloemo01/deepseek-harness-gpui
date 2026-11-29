# prompt-error-cancel-surface validation evidence

- Lane: `prompt-error-cancel-surface`
- Overall status: **fail**
- Exact candidate validated: `95f4830e7a686e3877023d3e25579d64674e42f2` (`git show`/`git grep`/`git diff` against the commit only; no checkout switch or product edit)
- Candidate commit timestamp: `2026-11-28 23:30:18 -0800`
- Fleet48 integration central: `5fbcc5e8b`; manifest validation head exactly matches the candidate
- TypeScript oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`
- Evidence generated: `2026-11-29T07:49:22.929473Z`
- Machine matrix: [`pass-fail-matrix.json`](pass-fail-matrix.json)
- Exact source excerpts: [`excerpts/rust-candidate.txt`](excerpts/rust-candidate.txt), [`excerpts/oracle.txt`](excerpts/oracle.txt), [`excerpts/oracle-tests.txt`](excerpts/oracle-tests.txt)

## Verdict

The fleet45/fleet47 defect is **residual** at the exact fleet48 candidate. `Session.cancel()` still records a failed stop as `prompt_error` with `PromptOperation::Stop`, matching the oracle object layer. The GPUI app still never consumes that field: exact-commit grep finds zero `prompt_error`/`PromptError`/`promptError` hits under `rust/apps`. Production `InputBarFacts` still hardcodes `toast: None`, so the oracle composer toast cannot appear. The same cancel completion branch writes the failure into `runtime.error`, and the transcript builder appends that state as permanent `Row::Error`.

This is mechanically verified rather than copied from prior lanes. The focused fleet45→candidate diff has no relevant changes. Stronger still, the fleet47→candidate comparison shows **byte-identical Git blob IDs** for all six relevant files, including the whole `rust/apps/dsh-gpui/src/main.rs`; see [`logs/blob-equality.txt`](logs/blob-equality.txt). Thus fleet47's runtime evidence is corroborating evidence of unchanged implementation, but the verdict rests on exact-candidate source.

## Oracle contract mechanically extracted

1. `packages/api/session-controller/src/client/sessions/session.ts:371-388`: `cancel()` routes through `subagents.interruptByUser` for a subagent address, otherwise `session.cancel`; on failure it stores `{ op: 'stop', error }` in `promptError` and marks dirty. Tests at `session.client.spec.ts:918-927`, `1151-1156`, and `1312-1319` pin failure and success behavior.
2. `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:71`: the composer subscribes to `s.promptError`.
3. `InputBar.tsx:123-141`: prompt/stop failures are transient composer failures; ordinary copy is exactly `` `${error.message} (${error.code})` ``. The comment states that the transient banner is the failure's only surface.
4. `InputBar.tsx:437-447` plus `packages/client/ui-primitives/src/Toast.tsx:7-20,46-60,75-100`: a keyed `Toast` is an alert that holds 3000 ms, fades 1000 ms, then calls `onDone`; `input-bar.client.spec.tsx:2123-2134` expects `boom (session/agent-busy)` and disappearance after 4000 ms.
5. `packages/client/ui-conversation/src/client/apply.ts:262-265`: stop rejection is deliberately swallowed because "Stop failure is published through Session promptError." No transcript row is the oracle surface.

## Exact-candidate Rust/GPUI findings

### Pass: object-layer cancel failure state exists

`rust/crates/api/session-controller/src/units/u003/session.rs:608-632` mirrors the oracle object-layer transition. On `Err(error)` it stores `PromptError { op: PromptOperation::Stop, error }` and marks dirty. `SessionSnapshot` exposes `prompt_error` at line 137 and populates it at line 401.

### Fail: the GPUI app never projects promptError into the composer

Exact-commit grep output is in [`logs/static-grep.log`](logs/static-grep.log): **zero hits** for `prompt_error`, `PromptError`, or `promptError` under `rust/apps` at `95f4830e7a686e3877023d3e25579d64674e42f2`.

Correct copy/helper code exists but is dead for production wiring:

- `rust/crates/client/ui-conversation/src/units/u119c/prompt_error.rs:57-75` formats ordinary failures as `message (code)`.
- `prompt_error.rs:92-125` implements object-identity publication.
- `rust/crates/client/ui-core/src/states.rs:436-456` has another correct copy helper.
- `input_bar.rs:86` accepts `facts.toast` and `input_bar.rs:874-891` renders it.

No production caller wires these pieces. The production projection at `rust/apps/dsh-gpui/src/main.rs:19204-19205` still says `notice: None, toast: None`.

### Latent toast-lifecycle mismatch

The native renderer's `facts.toast` branch is only a static row (`input_bar.rs:874-891`). Exact source contains no timer/fade/dismiss logic there, while the oracle `Toast` holds, fades, and unmounts through `onDone`. Because `facts.toast` is always `None`, this remains latent behind the primary unwiring rather than a separately counted user-visible defect.

### Fail: cancellation failure is routed to transcript instead

`rust/apps/dsh-gpui/src/main.rs:13773-13812` invokes `session.cancel()`. In the failure branch (`main.rs:13797-13805`) it writes `runtime.error = Some(failure)`. The transcript renderer consumes that state at `main.rs:20101-20106` and pushes `Row::Error`. That is permanent transcript content, the opposite routing from the oracle's transient composer-only publication.

Copy is also wrong on the routed path: `error.to_string()` uses `RemoteFailure` Display, which is `code: message` at `rust/crates/api/session-controller/src/units/u003/wire.rs:126-129`. Oracle copy is `message (code)`.

## Defect classification

### PE-CANCEL-1 — promptError composer surface is unwired and cancel failures are misrouted to transcript rows

- Severity: major
- fleet45 overlap: **residual**
- fleet47 overlap: **residual/unchanged implementation** (not blindly copied; relevant blobs are byte-identical)
- Reproduction:
  1. Open a GPUI session with an active/running turn.
  2. Force `session/cancel` (or `subagents/interruptByUser` for a continuable child) to return a business/transport failure.
  3. Click the composer Stop control.
  4. Oracle expectation: transient composer toast `<message> (<code>)`; no transcript error row.
  5. Candidate exact-source behavior: no composer toast can appear because the app never reads `prompt_error` and always passes `toast: None`; failure is appended through `runtime.error` as transcript `Row::Error` with `code: message` formatting.

## Runtime freshness, serialization, and prior-runtime transferability

Binary verification is in [`logs/binary-verification.json`](logs/binary-verification.json):

- Manifest path: `/Users/devin/dsh-fleet48-runtime/build-manifest.json`
- Manifest candidate/validation head: exact candidate match
- Manifest built at: `2026-11-29T07:45:08.856644+00:00`
- `dsh` sha256 matched: `8294dee292fa0578279caace3dfc3ca32d2c30cd87c34f406c63872b3214260d`
- `dsh-gpui` sha256 matched: `3badb930e7f08847752624f4c18cf145c6b66ebcb6b93257a557f3762c90c8f7`
- Sizes matched the manifest; mtime was the manifest build minute (`Nov 28 23:45:08 2026` local).

No dsh/dsh-gpui/app process was launched. The serialized lock remained occupied by other lanes throughout this short validation window: an initial observation saw `workspace-relaunch-autoselect` pid 53304, and the recorded final observation in [`logs/runtime-lock.log`](logs/runtime-lock.log) saw `memory-base-light` pid 53200 active in `acquire-and-run.sh`. This lane did not steal or remove the lock and did not create a runtime temp profile.

Fleet47's runtime did force a cancel transport failure and observed no composer toast, but that evidence is treated as stale partial evidence. Its relevance here is mechanical: `logs/blob-equality.txt` proves the fleet47 and fleet48 blobs are identical for all files implementing this path. No new screenshots were captured because this lane did not launch runtime.

## Artifact and cleanup discipline

Only small logs, JSON, commands, and source excerpts are in this artifact directory. No binaries, node_modules, target directories, payload caches, isolated-home payload caches, or extraction trees were copied. No product source was edited, committed, pushed, or branch-switched. No runtime process tree was launched, so no runtime cleanup was required.
